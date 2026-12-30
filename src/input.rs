use crate::{
    hex::{Hex, Recording, cli},
    interrupted,
};
use anyhow::{Result, ensure};
use clap::Args;
use std::{
    io::{self, BufRead, IsTerminal, Read},
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

#[derive(Args)]
#[group(required = true, multiple = false)]
pub struct Input {
    /// Direct text, without recording.
    #[arg(long)]
    text: Option<String>,
    /// Transcribe a local file using the built-in voice engine.
    #[arg(long, value_name = "FILE")]
    audio: Option<PathBuf>,
    /// Record through the Flow Voice. Press Enter to finish.
    #[arg(long)]
    voice: bool,
}

impl Input {
    pub fn requires_review(&self) -> bool {
        self.text.is_none()
    }

    pub fn read(&self) -> Result<Option<String>> {
        let value = if let Some(text) = &self.text {
            text.clone()
        } else if let Some(path) = &self.audio {
            cli::transcribe(path)?
        } else if self.voice {
            let Some(text) = capture()? else {
                return Ok(None);
            };
            text
        } else {
            unreachable!("Clap requires one input")
        };
        ensure!(!interrupted(), "Cancelled");
        let value = value.trim();
        ensure!(!value.is_empty(), "No words received");
        if self.requires_review() {
            // Escape control characters so speech cannot draw a terminal prompt.
            eprintln!("Flow heard {value:?}");
        }
        Ok(Some(value.to_owned()))
    }
}

// A blocked terminal read must not prevent lease renewal or Ctrl+C.
// Only one reader is active. Timeout or interruption ends the invocation.
pub fn next_line(limit: u64, mut tick: impl FnMut() -> Result<()>) -> Result<Option<String>> {
    match wait_input(&read_line(limit), || {
        tick()?;
        Ok(false)
    })? {
        RecordingEnd::Input(line) => Ok(line),
        RecordingEnd::Pause => unreachable!("no pause detection"),
    }
}

pub enum RecordingEnd {
    Input(Option<String>),
    Pause,
}

pub(crate) type PendingLine = mpsc::Receiver<io::Result<Option<String>>>;

pub(crate) fn read_line(limit: u64) -> PendingLine {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut line = String::new();
        let result = io::stdin()
            .lock()
            .take(limit)
            .read_line(&mut line)
            .map(|n| (n > 0).then_some(line));
        let _ = sender.send(result);
    });
    receiver
}

fn wait_input(
    receiver: &PendingLine,
    mut tick: impl FnMut() -> Result<bool>,
) -> Result<RecordingEnd> {
    loop {
        ensure!(!interrupted(), "Cancelled");
        match receiver.recv_timeout(Duration::from_millis(80)) {
            Ok(line) => return Ok(RecordingEnd::Input(line?)),
            Err(RecvTimeoutError::Timeout) => {
                if tick()? {
                    return Ok(RecordingEnd::Pause);
                }
            }
            Err(RecvTimeoutError::Disconnected) => anyhow::bail!("Input closed"),
        }
    }
}

// Hex emits levels at most once every 30 ms. Require several loud
// observations to reject taps, then wait for a natural break. A missing
// stream is an error, never interpreted as quiet speech.
#[derive(Default)]
pub(crate) struct Detector {
    loud: u8,
    pub(crate) last_voice: Option<Duration>,
}

impl Detector {
    pub(crate) fn observe(&mut self, now: Duration, db: f32) -> bool {
        if db >= -42.0 {
            self.loud = self.loud.saturating_add(1);
            if self.loud >= 3 || self.last_voice.is_some() {
                self.last_voice = Some(now);
            }
        } else {
            self.loud = self.loud.saturating_sub(1);
        }
        self.last_voice
            .is_some_and(|last| now - last >= Duration::from_millis(850))
    }
}

// Decide when to finish a Voice chat or single Computer Use turn. Filtering meter
// events here does not remove audio from the recording sent for recognition.
// Manual recordings and the Computer Use listener retain their own controls.
#[derive(Default)]
struct QuestionPause {
    floor_db: Option<f32>,
    recent: u8,
    recent_soft: u8,
    last_soft: Option<Duration>,
    last_voice: Option<Duration>,
}

impl QuestionPause {
    fn observe(&mut self, now: Duration, db: f32) -> bool {
        // Match Hex's 12 dB speech margin to start. A softer syllable can
        // keep a turn alive. These are meter readings, not raw audio frames.
        let floor = *self.floor_db.get_or_insert(db.clamp(-54.0, -41.0));
        let ongoing = self.last_voice.is_some();
        let voiced = db >= floor + if ongoing { 9.0 } else { 12.0 };
        if db > -80.0 && !voiced {
            // A single low reading must not turn room noise into speech.
            let step = (db - floor).clamp(-1.0, 1.0);
            self.floor_db = Some((floor + step).clamp(-54.0, -41.0));
        }
        self.recent = (self.recent << 1) | u8::from(voiced);
        // Five of seven observations to start. Two of four to keep a turn
        // alive, so a lone click cannot reset the pause indefinitely.
        let sustained = |levels: u8| {
            if ongoing {
                (levels & 0b1111).count_ones() >= 2
            } else {
                (levels & 0b111_1111).count_ones() >= 5
            }
        };
        if voiced && sustained(self.recent) {
            self.last_voice = Some(now);
        }
        // Count a soft syllable only when sustained sound falls by at
        // least 9 dB into near silence. A lower gate alone would arm on
        // steady room noise and could keep a turn open indefinitely.
        if db <= -67.0 && sustained(self.recent_soft) {
            self.last_soft = Some(now);
        }
        self.recent_soft = (self.recent_soft << 1) | u8::from(!voiced && db >= -58.0);

        // A startup burst can look like a one-word reply. Wait through
        // two pause intervals from opening before accepting an early stop.
        // For faint audio alone leave room for a clearer reply to follow.
        let pause = Duration::from_millis(850);
        match (self.last_voice, self.last_soft) {
            (Some(last), soft) => now >= 2 * pause && now - last.max(soft.unwrap_or(last)) >= pause,
            (None, Some(last)) => now - last >= 4 * pause,
            (None, None) => false,
        }
    }
}

// A cold input can emit a click and then digital silence while it opens.
// Room noise is sufficient. Never require a word to show Listening and
// bound the wait for a quiet or noise-gated device that only sends zeros.
#[derive(Default)]
struct MicStartup {
    consecutive: u8,
}

impl MicStartup {
    fn ready(&mut self, since_first_frame: Duration, db: f32) -> bool {
        self.consecutive = if db > -80.0 { self.consecutive + 1 } else { 0 };
        self.consecutive >= 3 || since_first_frame >= Duration::from_secs(1)
    }
}

pub(crate) fn check_recording_time(started: Instant) -> Result<()> {
    ensure!(
        started.elapsed() < Duration::from_secs(90),
        "Recording timed out"
    );
    Ok(())
}

pub(crate) fn recording_line(
    recording: &Recording,
    stop: &PendingLine,
    turn_started: Instant,
    levels: Option<&mpsc::Receiver<f32>>,
    first: bool,
    ready: impl FnOnce() -> Result<()>,
) -> Result<RecordingEnd> {
    // Only an explicitly armed desktop voice turn can finish on a pause.
    let mut pending = if first && levels.is_some() {
        Some(ready)
    } else {
        ready()?;
        None
    };
    let mut startup = MicStartup::default();
    let mut detector = QuestionPause::default();
    let started = Instant::now();
    let mut renewal = started;
    let mut first_level = None;
    let mut last_level = started;
    wait_input(stop, || {
        check_recording_time(turn_started)?;
        if renewal.elapsed() >= Duration::from_secs(3) {
            recording.heartbeat()?;
            renewal = Instant::now();
        }
        if let Some(levels) = levels {
            for db in levels.try_iter().take(32) {
                last_level = Instant::now();
                // Start both clocks on real input, even if the device was slow to open.
                let now = last_level.duration_since(*first_level.get_or_insert(last_level));
                if pending.is_some()
                    && startup.ready(now, db)
                    && let Some(ready) = pending.take()
                {
                    ready()?;
                }
                if detector.observe(now, db) {
                    return Ok(true);
                }
            }
            ensure!(
                last_level.elapsed() < Duration::from_secs(5),
                "Microphone levels unavailable. Check your input device."
            );
            ensure!(
                detector.last_voice.is_some() || started.elapsed() < Duration::from_secs(15),
                "No speech detected. Try recording again."
            );
        }
        Ok(false)
    })
}

fn capture() -> Result<Option<String>> {
    ensure!(
        io::stdin().is_terminal(),
        "--voice needs an interactive terminal"
    );
    let hex = Hex::discover()?;
    ensure!(!interrupted(), "Cancelled");
    let recording = hex.start()?;
    let RecordingEnd::Input(line) = recording_line(
        &recording,
        &read_line(u64::MAX),
        Instant::now(),
        None,
        true,
        || {
            eprintln!(
                "Recording through Flow. Press Enter to finish or type cancel. Limit 90 seconds."
            );
            Ok(())
        },
    )?
    else {
        unreachable!("manual capture")
    };
    if interrupted() || line.as_deref().map(str::trim) != Some("") {
        recording.cancel()?;
        eprintln!("Recording cancelled.");
        return Ok(None);
    }
    eprintln!("Transcribing…");
    recording.finish().map(Some)
}

pub fn confirm(action: &str, word: &str) -> Result<bool> {
    // Bind the response to this exact preview. Previously buffered input
    // (including the words of a dictated command) must not be enough.
    let nonce = getrandom::u32()
        .map_err(|_| anyhow::anyhow!("Could not generate a review code"))?
        % 1_000_000;
    let expected = format!("{word} {nonce:06}");
    eprintln!("{action}\nType {expected} to continue. Anything else cancels.");
    let line = next_line(u64::MAX, || Ok(()))?;
    Ok(!interrupted() && line.as_deref().map(str::trim) == Some(expected.as_str()))
}

pub fn display_text(text: &str) -> String {
    text.chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_survives_a_startup_pop_and_does_not_wait_for_speech() {
        let mut mic = MicStartup::default();
        for (n, db) in [-30., -73., -103., -120., -120., -60., -55.]
            .into_iter()
            .enumerate()
        {
            assert!(!mic.ready(Duration::from_millis(n as u64 * 35), db));
        }
        assert!(mic.ready(Duration::from_millis(245), -56.));
        let mut quiet = MicStartup::default();
        assert!(!quiet.ready(Duration::ZERO, -120.));
        assert!(quiet.ready(Duration::from_secs(1), -120.));
    }

    // A level arrives roughly every 30 ms. Use the same entry point as
    // auto-finish, without taking a recording lease or using the microphone.
    fn question(levels: impl IntoIterator<Item = f32>) -> Option<u64> {
        let mut detector = QuestionPause::default();
        levels.into_iter().enumerate().find_map(|(n, db)| {
            let ms = n as u64 * 30;
            detector
                .observe(Duration::from_millis(ms), db)
                .then_some(ms)
        })
    }

    #[test]
    fn startup_burst_and_steady_room_noise_are_not_a_question() {
        let startup = [-120., -120., -41., -34., -31., -43.];
        assert_eq!(question(startup.into_iter().chain([-53.; 65])), None);
        let mut room = QuestionPause::default();
        for n in 0..90 {
            assert!(!room.observe(Duration::from_millis(n * 30), -39.));
        }
        assert!(room.last_voice.is_none());
        assert_eq!(question([-25.; 4].into_iter().chain([-56.; 40])), None);
    }

    #[test]
    fn a_startup_burst_cannot_finish_before_the_reply() {
        let startup = [-120.; 2].into_iter().chain([-24.; 7]);
        let late = startup
            .clone()
            .chain([-120.; 40])
            .chain([-25.; 60])
            .chain([-53.; 40]);
        assert!(matches!(question(late), Some(4050..=4200)));

        // A genuine, immediate one-word answer must still finish on its own.
        assert!(matches!(
            question(startup.chain([-120.; 65])),
            Some(1700..=1800)
        ));
    }

    #[test]
    fn soft_syllables_after_a_startup_burst_survive_until_the_pause() {
        let syllables = [-74., -55., -54., -59., -81., -120., -69., -56., -57., -74.];
        let reply = [-120., -25., -26., -24., -25., -26., -25.]
            .into_iter()
            .chain([-120.; 4])
            .chain(syllables.into_iter().cycle().take(60))
            .chain([-120.; 35]);
        assert!(matches!(question(reply), Some(2900..=3100)));
    }

    #[test]
    fn a_dip_in_room_noise_does_not_arm_the_pause_timer() {
        let room = [-120.; 8]
            .into_iter()
            .chain([-64., -49., -44., -40., -46., -49.])
            .chain([-50.; 20])
            .chain([-56., -54., -49., -50., -49.])
            .chain([-40., -39., -38., -39., -37., -40., -39.]);
        assert_eq!(question(room.clone().chain([-52.; 45])), None);
        let reply = room.chain([-52.; 45]).chain([-24.; 25]).chain([-50.; 36]);
        assert!(matches!(question(reply), Some(4200..=4400)));
    }

    #[test]
    fn soft_replies_can_start_without_a_loud_sound() {
        let soft = [-49., -50., -51., -50., -49., -51., -76., -91., -120.];
        let reply = [-120.; 10]
            .into_iter()
            .chain(soft.into_iter().cycle().take(54))
            .chain([-120.; 120]);
        assert!(matches!(question(reply), Some(5100..=5400)));
        assert_eq!(question([-120.; 10].into_iter().chain([-50.; 140])), None);
    }

    #[test]
    fn faint_background_speech_does_not_preempt_a_delayed_reply() {
        let levels = [-50.; 25]
            .into_iter()
            .chain([-120.; 90])
            .chain([-23.; 52])
            .chain([-50.; 32]);
        assert!(matches!(question(levels), Some(5800..=6000)));
    }

    #[test]
    fn immediate_soft_speech_does_not_require_a_quiet_lead_in() {
        let words = [-39., -35.].into_iter().cycle().take(30);
        let levels = [-120.; 4].into_iter().chain(words).chain([-56.; 36]);
        assert!(matches!(question(levels), Some(1830..=2000)));
    }

    #[test]
    fn intermittent_clicks_cannot_keep_the_follow_up_mic_open() {
        let quiet = [-52.; 12];
        let speech = [-23.; 22];
        let clicks = [-52., -52., -36., -52., -52., -52., -52., -52.];
        let levels = quiet
            .into_iter()
            .chain(speech)
            .chain(clicks.into_iter().cycle().take(60));
        assert!(matches!(question(levels), Some(1830..=2000)));
    }

    #[test]
    fn soft_words_and_thinking_pauses_stay_in_one_question() {
        let levels = [-56.; 10]
            .into_iter()
            .chain([-41.; 100])
            .chain([-55.; 24])
            .chain([-38.; 20])
            .chain([-55.; 36]);
        assert!(matches!(question(levels), Some(5430..=5610)));
    }
}
