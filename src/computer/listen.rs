//! A separate desktop operation, independent of the task process. Speech
//! may interrupt work or produce a draft. It cannot approve or resume work.
use crate::{
    desktop::send,
    hex::{Hex, Recording},
    interrupted,
};
use anyhow::{Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read},
    sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Command {
    Pause,
    Resume,
    Finish,
    Discard,
    Cancel,
}

fn commands() -> Result<Receiver<Command>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new().spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = String::new();
            if input.by_ref().take(256).read_line(&mut line).is_err() || !line.ends_with('\n') {
                break;
            }
            let Ok(op) = serde_json::from_str(&line) else {
                break;
            };
            if tx.send(op).is_err() || op == Command::Cancel {
                break;
            }
        }
    })?;
    Ok(rx)
}

fn poll(rx: &Receiver<Command>) -> Option<Command> {
    if interrupted() {
        return Some(Command::Cancel);
    }
    match rx.try_recv() {
        Ok(op) => Some(op),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Command::Cancel),
    }
}

// Hex emits levels at most once every 30 ms. Require several loud
// observations to reject taps, then wait for a natural break. A missing
// stream is an error, never interpreted as quiet speech.
#[derive(Default)]
struct Detector {
    loud: u8,
    last_voice: Option<Duration>,
}

impl Detector {
    fn observe(&mut self, now: Duration, db: f32) -> bool {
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

fn record(recording: &Recording, rx: &Receiver<Command>) -> Result<Command> {
    // The start request can block while a pause or stop arrives.
    if let Some(op) = poll(rx) {
        return Ok(op);
    }
    let levels = recording.levels()?;
    send(json!({"event":"recording"}))?;
    let start = Instant::now();
    let mut last_level = start;
    let mut renewal = start;
    let mut detector = Detector::default();
    loop {
        if let Some(op) = poll(rx) {
            return Ok(op);
        }
        if start.elapsed() >= Duration::from_secs(90) {
            return Ok(if detector.last_voice.is_some() {
                Command::Finish
            } else {
                Command::Discard
            });
        }
        if renewal.elapsed() >= Duration::from_secs(3) {
            recording.heartbeat()?;
            renewal = Instant::now();
        }
        match levels.recv_timeout(Duration::from_millis(40)) {
            Ok(db) => {
                last_level = Instant::now();
                let quiet = detector.last_voice.is_none();
                if detector.observe(start.elapsed(), db) {
                    return Ok(Command::Finish);
                }
                if quiet && detector.last_voice.is_some() {
                    send(json!({"event":"progress","token":"speech"}))?;
                }
            }
            Err(RecvTimeoutError::Timeout) if last_level.elapsed() < Duration::from_secs(5) => {}
            Err(_) => bail!("Flow stopped reporting microphone levels. Check your input device."),
        }
    }
}

fn classify(text: &str) -> Result<Value> {
    let text = text.trim();
    ensure!(
        text.len() <= 8192
            && text
                .chars()
                .all(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t')),
        "Invalid or oversized voice draft"
    );
    let phrase = text
        .trim_end_matches(['.', '!', '?', ','])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    Ok(match phrase.as_str() {
        "stop" | "stop task" | "cancel" | "cancel task" => {
            json!({"event":"result","token":"stopTask"})
        }
        "stop listening" | "end voice" | "exit voice" | "quit voice" | "stop voice" => {
            json!({"event":"result"})
        }
        "pause listening" => json!({"event":"paused"}),
        "pause" | "pause task" | "hold on" | "wait" => {
            json!({"event":"progress","token":"pauseTask"})
        }
        _ => json!({"event":"progress","text":text}),
    })
}

// Pause releases the microphone. Check again after resume, including
// controls already buffered behind it on the desktop pipe.
fn ready(rx: &Receiver<Command>, mut paused: bool) -> Result<bool> {
    if paused {
        send(json!({"event":"paused"}))?;
    }
    while !interrupted() {
        // Allow the stdin reader to deliver adjacent lines (or EOF) before
        // opening a new lease. No audio is captured during this interval.
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Command::Pause) if !paused => {
                paused = true;
                send(json!({"event":"paused"}))?;
            }
            Ok(Command::Resume) if paused => paused = false,
            Err(RecvTimeoutError::Timeout) if paused => continue,
            Err(RecvTimeoutError::Timeout) => return Ok(!interrupted()),
            _ => return Ok(false),
        }
    }
    Ok(false)
}

pub(crate) fn run() -> Result<Value> {
    let rx = commands()?;
    let hex = Hex::discover()?;
    let cancelled = json!({"event":"cancelled"});
    let mut paused = false;
    while ready(&rx, paused)? {
        paused = false;
        let recording = hex.start()?;
        let mut op = record(&recording, &rx)?;
        if op == Command::Finish {
            send(json!({"event":"transcribing"}))?;
            let result = recording.finish_until(|| {
                if let Some(next) = poll(&rx) {
                    op = next;
                }
                op != Command::Finish
            });
            if op == Command::Finish {
                let event = classify(&result?)?;
                match event["event"].as_str() {
                    Some("result") => return Ok(event),
                    Some("paused") => op = Command::Pause,
                    _ => {
                        send(event)?;
                        continue;
                    }
                }
            }
        } else {
            recording.cancel()?;
        }
        match op {
            Command::Discard => continue,
            Command::Pause => paused = true,
            _ => return Ok(cancelled),
        }
    }
    Ok(cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_and_mid_sentence_pauses_do_not_end_turns() {
        let mut detector = Detector::default();
        for (ms, db) in [
            (0, -20.),
            (30, -80.),
            (1000, -80.),
            (1030, -20.),
            (1060, -20.),
            (1090, -20.),
            (1700, -80.),
            (1730, -30.),
            (2500, -80.),
        ] {
            assert!(!detector.observe(Duration::from_millis(ms), db));
        }
        assert!(detector.observe(Duration::from_millis(2600), -65.));
    }

    #[test]
    fn only_complete_safety_phrases_have_effect() {
        for draft in [
            "approve",
            "yes",
            "resume",
            "stop the video",
            "don't stop",
            "click Stop!",
            "pause and type",
        ] {
            assert_eq!(
                classify(draft).unwrap(),
                json!({"event":"progress","text":draft})
            );
        }
        assert_eq!(classify(" STOP task! ").unwrap()["token"], "stopTask");
        assert_eq!(classify("Pause task.").unwrap()["token"], "pauseTask");
        assert!(classify("x\0").is_err());
        assert!(classify(&"x".repeat(8193)).is_err());
    }
}
