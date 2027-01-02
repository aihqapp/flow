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
const PAUSE_ACK_LIMIT: Duration = Duration::from_secs(2);
const ECHO_TAIL: Duration = Duration::from_millis(200);
const LOUD_DURATION: Duration = Duration::from_millis(130);
const LOUD_SAMPLE_GAP: Duration = Duration::from_millis(90);
const QUIET_SAMPLE_GAP: Duration = Duration::from_millis(150);

struct Onset {
    floor: f32,
    recent: u8,
    sustained_since: Option<Instant>,
}

impl Default for Onset {
    fn default() -> Self {
        Self {
            floor: -54.0,
            recent: 0,
            sustained_since: None,
        }
    }
}

impl Onset {
    // A rejected pulse must not mask a longer interruption at the same volume.
    fn sustained(&mut self, now: Instant, previous: Instant, db: f32) -> bool {
        if !db.is_finite() || db < self.floor + 12.0 {
            self.sustained_since = None;
            return false;
        }
        if now.duration_since(previous) >= LOUD_SAMPLE_GAP {
            self.sustained_since = None;
        }
        now.duration_since(*self.sustained_since.get_or_insert(now)) >= Duration::from_millis(320)
    }

    fn observe(&mut self, db: f32, warming_up: bool, echo_threshold: f32) -> bool {
        if warming_up {
            // Sample the room before arming. Ignore digital silence and
            // limit the effect of opening transients.
            if db > -80.0 {
                self.floor += (db.clamp(-54.0, -38.0) - self.floor).clamp(-1.0, 1.0);
            }
            return false;
        }
        let loud = db >= (self.floor + 12.0).max(echo_threshold);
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

struct PlaybackTail {
    fresh_after: Instant,
    loud_since: Option<Instant>,
    confirmed: bool,
}

impl PlaybackTail {
    fn after_pause(now: Instant) -> Self {
        Self {
            fresh_after: now + ECHO_TAIL,
            loud_since: None,
            confirmed: false,
        }
    }

    fn observe(&mut self, now: Instant, previous: Instant, db: f32, floor: f32) -> bool {
        if self.confirmed || now < self.fresh_after {
            return false;
        }
        if !db.is_finite() || db < floor + 12.0 {
            self.loud_since = None;
            return false;
        }
        if now.duration_since(previous) >= LOUD_SAMPLE_GAP {
            self.loud_since = None;
        }
        self.confirmed = now.duration_since(*self.loud_since.get_or_insert(now)) >= LOUD_DURATION;
        self.confirmed
    }
}

fn is_pause_ack(line: &str) -> bool {
    line.ends_with('\n')
        && serde_json::from_str::<Value>(line).is_ok_and(|value| value == json!({"op":"paused"}))
}

pub(super) fn watch(playback: bool, echo_floor_db: Option<i32>) -> Result<Value> {
    let echo_threshold =
        echo_floor_db.map_or(f32::NEG_INFINITY, |db| db.clamp(-54, -24) as f32 + 4.0);
    let mut stop = input::read_line(MAX_LINE);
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
    let mut awaiting_pause: Option<Instant> = None;
    let mut playback_tail: Option<PlaybackTail> = None;
    let mut echo_peak = -54.0_f32;
    let mut renewal = Instant::now();
    let mut last_level = renewal;
    let mut first_level = None;
    let mut ready = false;
    let event = 'watch: loop {
        if interrupted() {
            break cancelled.clone();
        }
        match stop.recv_timeout(POLL) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Ok(Some(line))) if awaiting_pause.is_some() && is_pause_ack(&line) => {
                if awaiting_pause
                    .take()
                    .is_some_and(|onset| onset.elapsed() >= PAUSE_ACK_LIMIT)
                {
                    break json!({"event":"timeout"});
                }
                playback_tail = Some(PlaybackTail::after_pause(Instant::now()));
                quiet = Some(Quiet::default());
                stop = input::read_line(MAX_LINE);
            }
            _ => break cancelled.clone(),
        }
        if started.elapsed() >= WATCH_LIMIT
            || awaiting_pause.is_some_and(|onset| onset.elapsed() >= PAUSE_ACK_LIMIT)
        {
            break json!({"event":"timeout"});
        }
        let mut quiet_confirmed = false;
        for _ in 0..32 {
            let db = match levels.try_recv() {
                Ok(db) => db,
                Err(TryRecvError::Empty) if quiet_confirmed => {
                    let closed = if playback_tail.as_ref().is_some_and(|tail| !tail.confirmed) {
                        json!({"event":"closed", "echoFloorDb":echo_peak.ceil() as i32})
                    } else {
                        json!({"event":"closed"})
                    };
                    break 'watch closed;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => bail!("Microphone levels unavailable."),
            };
            let now = Instant::now();
            let previous = std::mem::replace(&mut last_level, now);
            if awaiting_pause.is_some() {
                echo_peak = echo_peak.max(db.clamp(-54.0, -24.0));
                continue;
            }
            if let Some(tail) = &mut playback_tail {
                if now < tail.fresh_after {
                    continue;
                }
                if tail.observe(now, previous, db, onset.floor) {
                    if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
                        break 'watch cancelled.clone();
                    }
                    send(json!({"event":"confirmed"}))?;
                }
            }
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
            if playback && now.duration_since(previous) >= LOUD_SAMPLE_GAP {
                onset.recent = 0;
            }
            if onset.observe(db, warming_up, echo_threshold)
                || (playback
                    && !warming_up
                    && echo_floor_db.is_some()
                    && onset.sustained(now, previous, db))
            {
                if interrupted() || !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
                    break 'watch cancelled.clone();
                }
                // Fence desktop input immediately and monitor only the tail.
                send(json!({"event":"speech"}))?;
                if playback {
                    awaiting_pause = Some(Instant::now());
                    echo_peak = db.clamp(-54.0, -24.0);
                } else {
                    quiet = Some(Quiet::default());
                }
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
    fn playback_pause_ack_requires_the_expected_line() {
        assert!(is_pause_ack("{\"op\":\"paused\"}\n"));
        assert!(!is_pause_ack("{\"op\":\"paused\"}"));
        assert!(!is_pause_ack("{\"op\":\"stop\"}\n"));
        assert!(!is_pause_ack("{\"op\":\"paused\",\"extra\":true}\n"));
    }

    #[test]
    fn playback_confirmation_discounts_echo_tail_and_meter_gaps() {
        let start = Instant::now();
        let mut tail = PlaybackTail::after_pause(start);
        let mut previous = start;
        for (millis, db, expected) in [
            (0, -25., false),
            (50, -25., false),
            (100, -25., false),
            (150, -25., false),
            (200, -25., false),
            (250, -25., false),
            (350, -25., false),
            (400, -25., false),
            (450, -55., false),
            (500, -25., false),
            (550, -25., false),
            (600, -25., false),
            (630, -25., true),
            (660, -25., false),
        ] {
            let now = start + Duration::from_millis(millis);
            assert_eq!(tail.observe(now, previous, db, -54.), expected);
            previous = now;
        }
    }

    #[test]
    fn playback_echo_can_close_without_confirmation() {
        let start = Instant::now();
        let mut tail = PlaybackTail::after_pause(start);
        let mut quiet = Quiet::default();
        let mut previous = start;
        for millis in (200..=850).step_by(50) {
            let now = start + Duration::from_millis(millis);
            let db = if millis == 200 { -25. } else { -60. };
            assert!(!tail.observe(now, previous, db, -54.));
            assert_eq!(quiet.observe(now, previous, db, -54.), millis == 850);
            previous = now;
        }
        assert!(!tail.confirmed);
    }

    #[test]
    fn sustained_speech_gets_a_second_probe_after_a_rejected_pulse() {
        let mut onset = Onset::default();
        let start = Instant::now();
        let mut previous = start;
        for ms in (0..=200).step_by(40).chain((400..=720).step_by(40)) {
            let now = start + Duration::from_millis(ms);
            assert!(!onset.observe(-25., false, -21.));
            assert_eq!(onset.sustained(now, previous, -25.), ms == 720);
            previous = now;
        }
        assert!(!onset.sustained(previous, previous, -60.));
        assert!(!onset.sustained(previous, previous, -25.));
    }

    #[test]
    fn playback_echo_threshold_only_raises_the_onset_gate() {
        let mut onset = Onset::default();
        for _ in 0..8 {
            assert!(!onset.observe(-28., false, -26.));
        }
        assert!((0..5).any(|_| onset.observe(-24., false, -26.)));
    }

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
            assert!(!onset.observe(db, true, f32::NEG_INFINITY));
        }
        for db in [-54., -20., -54., -54., -54., -20., -54.] {
            assert!(!onset.observe(db, false, f32::NEG_INFINITY));
        }
    }

    #[test]
    fn confirms_sustained_onset_in_five_observations() {
        let mut onset = Onset::default();
        for db in [-33., -38., -55., -35.] {
            assert!(!onset.observe(db, false, f32::NEG_INFINITY));
        }
        assert!(onset.observe(-30., false, f32::NEG_INFINITY));
    }

    #[test]
    fn steady_room_noise_sets_a_higher_floor() {
        let mut onset = Onset::default();
        for _ in 0..15 {
            assert!(!onset.observe(-40., true, f32::NEG_INFINITY));
        }
        for _ in 0..30 {
            assert!(!onset.observe(-40., false, f32::NEG_INFINITY));
        }
        assert!((0..5).any(|_| onset.observe(-25., false, f32::NEG_INFINITY)));
    }
}
