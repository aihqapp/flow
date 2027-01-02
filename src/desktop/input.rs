//! Offer speech-onset interruption for a quiet, explicitly armed workflow.
use super::{MAX_LINE, send};
use crate::{hex::Hex, input, interrupted};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::{
    sync::mpsc::{RecvTimeoutError, TryRecvError},
    time::{Duration, Instant},
};

const WATCH_LIMIT: Duration = Duration::from_secs(90);
const LEVEL_LIMIT: Duration = Duration::from_secs(5);
const WARMUP: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(20);
const QUIET_DURATION: Duration = Duration::from_millis(600);
const QUIET_SAMPLE_GAP: Duration = Duration::from_millis(150);

struct Onset {
    floor: f32,
    recent: u8,
}

impl Default for Onset {
    fn default() -> Self {
        Self {
            floor: -54.0,
            recent: 0,
        }
    }
}

impl Onset {
    fn observe(&mut self, db: f32, warming_up: bool) -> bool {
        if warming_up {
            // Sample the room before arming. Ignore digital silence and
            // limit the effect of opening transients.
            if db > -80.0 {
                self.floor += (db.clamp(-54.0, -38.0) - self.floor).clamp(-1.0, 1.0);
            }
            return false;
        }
        let loud = db >= self.floor + 12.0;
        self.recent = (self.recent << 1) | u8::from(loud);
        loud && (self.recent & 0b1_1111).count_ones() >= 4
    }
}

#[derive(Default)]
struct Quiet {
    start: Option<Instant>,
}

impl Quiet {
    fn observe(&mut self, now: Instant, previous: Instant, db: f32, floor: f32) -> bool {
        if db >= floor + 6.0 {
            self.start = None;
            return false;
        }
        if now.duration_since(previous) >= QUIET_SAMPLE_GAP {
            self.start = None;
        }
        now.duration_since(*self.start.get_or_insert(now)) >= QUIET_DURATION
    }
}

pub(super) fn watch() -> Result<Value> {
    let stop = input::read_line(MAX_LINE);
    let started = Instant::now();
    let cancelled = json!({"event":"cancelled"});
    let engine = Hex::discover()?;
    let Some(recording) = engine.start_watch_if(|| {
        Ok(!interrupted() && matches!(stop.try_recv(), Err(TryRecvError::Empty)))
    })?
    else {
        return Ok(cancelled);
    };

    // This operation only subscribes to the meter. Dropping the owned
    // capture on any error discards the take through the engine's cancel API.
    if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
        recording.cancel()?;
        return Ok(cancelled);
    }
    let levels = recording.levels()?;
    let mut onset = Onset::default();
    let mut quiet = None;
    let mut renewal = Instant::now();
    let mut last_level = renewal;
    let mut first_level = None;
    let mut ready = false;
    let event = 'watch: loop {
        // Any input, including malformed commands, closes the one-shot watch.
        if interrupted() || !matches!(stop.recv_timeout(POLL), Err(RecvTimeoutError::Timeout)) {
            break cancelled.clone();
        }
        if started.elapsed() >= WATCH_LIMIT {
            break json!({"event":"timeout"});
        }
        let mut quiet_confirmed = false;
        for _ in 0..32 {
            let db = match levels.try_recv() {
                Ok(db) => db,
                Err(TryRecvError::Empty) if quiet_confirmed => {
                    break 'watch json!({"event":"closed"});
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => bail!("Microphone levels unavailable."),
            };
            let now = Instant::now();
            let previous = std::mem::replace(&mut last_level, now);
            if let Some(quiet) = &mut quiet {
                quiet_confirmed = Quiet::observe(quiet, now, previous, db, onset.floor);
                continue;
            }
            let warming_up =
                last_level.duration_since(*first_level.get_or_insert(last_level)) < WARMUP;
            if !ready && !warming_up {
                send(json!({"event":"ready"}))?;
                ready = true;
            }
            if onset.observe(db, warming_up) {
                if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
                    break 'watch cancelled.clone();
                }
                // Fence desktop input immediately and monitor only the tail.
                send(json!({"event":"speech"}))?;
                quiet = Some(Quiet::default());
            }
        }
        if last_level.elapsed() >= LEVEL_LIMIT {
            bail!("Microphone levels unavailable.");
        }
        if renewal.elapsed() >= Duration::from_secs(3) {
            recording.heartbeat()?;
            renewal = Instant::now();
        }
    };
    recording.cancel()?;
    if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
        return Ok(cancelled);
    }
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_fresh_sustained_quiet_after_the_last_loud_sample() {
        let start = Instant::now();
        let mut previous = start;
        let mut quiet = Quiet::default();
        for (millis, db, expected) in [
            (0, -60., false),
            (100, -60., false),
            (200, -46., false),
            (300, -60., false),
            (400, -60., false),
            (500, -60., false),
            (600, -60., false),
            (700, -60., false),
            (800, -60., false),
            (900, -60., true),
        ] {
            let now = start + Duration::from_millis(millis);
            assert_eq!(quiet.observe(now, previous, db, -54.), expected);
            previous = now;
        }
    }

    #[test]
    fn a_meter_gap_does_not_count_as_quiet() {
        let mut quiet = Quiet::default();
        let start = Instant::now();
        assert!(!quiet.observe(start, start, -60., -54.));
        assert!(!quiet.observe(start + QUIET_DURATION, start, -60., -54.));
    }

    #[test]
    fn opening_pop_and_lone_click_do_not_trigger_onset() {
        let mut onset = Onset::default();
        for db in [-25., -20., -25., -26., -32., -120.] {
            assert!(!onset.observe(db, true));
        }
        for db in [-54., -20., -54., -54., -54., -20., -54.] {
            assert!(!onset.observe(db, false));
        }
    }

    #[test]
    fn confirms_sustained_onset_in_five_observations() {
        let mut onset = Onset::default();
        for db in [-33., -38., -55., -35.] {
            assert!(!onset.observe(db, false));
        }
        assert!(onset.observe(-30., false));
    }

    #[test]
    fn steady_room_noise_sets_a_higher_floor() {
        let mut onset = Onset::default();
        for _ in 0..15 {
            assert!(!onset.observe(-40., true));
        }
        for _ in 0..30 {
            assert!(!onset.observe(-40., false));
        }
        assert!((0..5).any(|_| onset.observe(-25., false)));
    }
}
