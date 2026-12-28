//! Count completed dictations once, independently of later retention,
//! edits and playback. The sync bridge accepts no dictation content.
use crate::history::{History, HistoryEntry, HistoryStore, stats::local_day, usage};
use std::collections::BTreeMap;

unsafe extern "C" {
    fn flow_metrics_revision() -> u64;
    fn flow_metrics_needs_seed() -> bool;
    fn flow_metrics_seed(day: i64, counts: *const u64) -> bool;
    fn flow_metrics_record(day: i64, words: u64, audio_ms: u64) -> bool;
    fn flow_metrics_snapshot(day: i64, counts: *mut u64) -> bool;
    fn flow_home_tip_hidden() -> bool;
    fn flow_home_dismiss();
    fn flow_home_name(bytes: *mut u8, capacity: usize) -> usize;
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Usage {
    pub words: u64,
    pub dictations: u64,
    pub audio_ms: u64,
}

impl Usage {
    fn add(&mut self, other: Self) {
        self.words = self.words.saturating_add(other.words);
        self.dictations = self.dictations.saturating_add(other.dictations);
        self.audio_ms = self.audio_ms.saturating_add(other.audio_ms);
    }

    fn entry(row: &HistoryEntry) -> Self {
        Self {
            words: row.final_text.split_whitespace().count() as u64,
            dictations: 1,
            audio_ms: row.audio_ms,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Snapshot {
    pub total: Usage,
    pub today: Usage,
    pub synced: bool,
}

pub(crate) fn retained_today(store: &History, day: i64) -> Usage {
    let mut today = Usage::default();
    store.flow_each_retained(|entry| {
        if local_day(entry.timestamp_ms) == day {
            today.add(Usage::entry(entry));
        }
    });
    today
}

fn seed_counts(
    day: i64,
    mut days: BTreeMap<i64, Usage>,
    cancelled: &BTreeMap<i64, Usage>,
    rollup: &[usage::UsageDay],
) -> [u64; 6] {
    // History and the Labs ledger overlap. Use the fuller observation of each
    // day, never their sum. The ledger can be empty or have gaps while off.
    for row in rollup {
        let observed = days.entry(row.day).or_default();
        // Keep cancelled words can add an entry to the older Labs ledger.
        // Discount cancellations that we can still identify in History.
        let skipped = cancelled.get(&row.day).copied().unwrap_or_default();
        let dictations = row.dictations.saturating_sub(skipped.dictations);
        if observed.dictations < dictations {
            *observed = Usage {
                words: row.words.saturating_sub(skipped.words),
                dictations,
                audio_ms: row.audio_ms.saturating_sub(skipped.audio_ms),
            };
        }
    }
    let mut total = Usage::default();
    for row in days.values() {
        total.add(*row);
    }
    let today = days.get(&day).copied().unwrap_or_default();
    [
        total.words,
        total.dictations,
        total.audio_ms,
        today.words,
        today.dictations,
        today.audio_ms,
    ]
}

// Called on the startup worker before the first record can enter the store.
pub(crate) fn seed(store: &HistoryStore, now: u64) {
    // SAFETY: the bridge serializes access and takes no pointers.
    if cfg!(test) || !unsafe { flow_metrics_needs_seed() } {
        return;
    }
    let day = local_day(now);
    let mut days = BTreeMap::<i64, Usage>::new();
    let mut cancelled = BTreeMap::<i64, Usage>::new();
    for entry in store.entries() {
        let bucket = if entry.cancelled {
            &mut cancelled
        } else {
            &mut days
        };
        bucket
            .entry(local_day(entry.timestamp_ms))
            .or_default()
            .add(Usage::entry(entry));
    }
    let rollup = if crate::labs::history_stats() {
        usage::Usage::load(store.usage_path(), day)
    } else {
        usage::Usage::default()
    };
    let counts = seed_counts(day, days, &cancelled, rollup.days());
    // SAFETY: Swift reads exactly these six numbers synchronously.
    if !unsafe { flow_metrics_seed(day, counts.as_ptr()) } {
        tracing::warn!("Could not initialize Home totals");
    }
}

pub(crate) fn record(now: u64, words: u64, audio_ms: u64) {
    // SAFETY: value arguments only. No lock on History while writing.
    if !cfg!(test) && !unsafe { flow_metrics_record(local_day(now), words, audio_ms) } {
        tracing::warn!("Could not update Home totals");
    }
}

pub(crate) fn revision() -> u64 {
    // SAFETY: a synchronized read of the in-process generation.
    unsafe { flow_metrics_revision() }
}

pub(crate) fn snapshot(day: i64) -> Option<Snapshot> {
    let mut data = [0_u64; 7];
    // SAFETY: Swift writes seven numbers synchronously, retaining no pointer.
    if !unsafe { flow_metrics_snapshot(day, data.as_mut_ptr()) } {
        return None;
    }
    let [
        words,
        dictations,
        audio_ms,
        today_words,
        today_count,
        today_ms,
        linked,
    ] = data;
    Some(Snapshot {
        total: Usage {
            words,
            dictations,
            audio_ms,
        },
        today: Usage {
            words: today_words,
            dictations: today_count,
            audio_ms: today_ms,
        },
        synced: linked != 0,
    })
}

pub(crate) fn first_name() -> String {
    let mut name = [0_u8; 128];
    // SAFETY: Swift copies at most capacity bytes synchronously.
    let n = unsafe { flow_home_name(name.as_mut_ptr(), name.len()) };
    String::from_utf8_lossy(&name[..n.min(name.len())]).into_owned()
}

pub(crate) fn hidden() -> bool {
    // SAFETY: synchronized, no pointers.
    unsafe { flow_home_tip_hidden() }
}

pub(crate) fn dismiss() {
    // SAFETY: synchronized, no pointers.
    unsafe { flow_home_dismiss() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_uses_the_fuller_day_without_recounting_overlaps_or_dropping_gaps() {
        let row = Usage {
            words: 12,
            dictations: 2,
            audio_ms: 400,
        };
        let retained = BTreeMap::from([(20, row), (21, row), (22, row)]);
        let ledger = |day, dictations| usage::UsageDay {
            day,
            words: dictations * 6,
            dictations,
            audio_ms: dictations * 200,
            ..Default::default()
        };
        assert_eq!(
            seed_counts(
                22,
                retained,
                &BTreeMap::new(),
                &[ledger(19, 3), ledger(20, 4), ledger(22, 1)]
            ),
            [66, 11, 2200, 12, 2, 400]
        );
        let cancelled = BTreeMap::from([(22, row)]);
        assert_eq!(
            seed_counts(22, BTreeMap::new(), &cancelled, &[ledger(22, 3)]),
            [6, 1, 200, 6, 1, 200]
        );
    }
}
