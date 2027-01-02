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
    let mut renewal = Instant::now();
    let mut last_level = renewal;
    let mut first_level = None;
    let mut ready = false;
    let event = 'watch: loop {
        // Any input, including malformed commands, closes the one-shot watch.
        if interrupted() || !matches!(stop.recv_timeout(POLL), Err(RecvTimeoutError::Timeout)) {
            break cancelled;
        }
        if started.elapsed() >= WATCH_LIMIT {
            break json!({"event":"timeout"});
        }
        for _ in 0..32 {
            let db = match levels.try_recv() {
                Ok(db) => db,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => bail!("Microphone levels unavailable."),
            };
            last_level = Instant::now();
            let warming_up =
                last_level.duration_since(*first_level.get_or_insert(last_level)) < WARMUP;
            if !ready && !warming_up {
                send(json!({"event":"ready"}))?;
                ready = true;
            }
            if onset.observe(db, warming_up) {
                if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
                    break 'watch cancelled;
                }
                // Fence desktop input before waiting for engine teardown.
                send(json!({"event":"speech"}))?;
                break 'watch json!({"event":"closed"});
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
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::*;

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
