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
    /// Direct text, without invoking Hex.
    #[arg(long)]
    text: Option<String>,
    /// Transcribe a local file using the installed Hex CLI.
    #[arg(long, value_name = "FILE")]
    audio: Option<PathBuf>,
    /// Record through the running Hex desktop app. Press Enter to finish.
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
            eprintln!("Hex heard {value:?}");
        }
        Ok(Some(value.to_owned()))
    }
}

// A blocked terminal read must not prevent lease renewal or Ctrl+C.
// Only one reader is active. Timeout or interruption ends the invocation.
pub fn next_line(limit: u64, mut tick: impl FnMut() -> Result<()>) -> Result<Option<String>> {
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
    loop {
        ensure!(!interrupted(), "Cancelled");
        match receiver.recv_timeout(Duration::from_millis(80)) {
            Ok(line) => return Ok(line?),
            Err(RecvTimeoutError::Timeout) => tick()?,
            Err(RecvTimeoutError::Disconnected) => anyhow::bail!("Input closed"),
        }
    }
}

pub fn recording_line(recording: &Recording, limit: u64) -> Result<Option<String>> {
    let started = Instant::now();
    let mut renewal = started;
    next_line(limit, || {
        ensure!(
            started.elapsed() < Duration::from_secs(90),
            "Recording timed out"
        );
        if renewal.elapsed() >= Duration::from_secs(3) {
            recording.heartbeat()?;
            renewal = Instant::now();
        }
        Ok(())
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
    eprintln!("Recording through Hex. Press Enter to finish or type cancel. Limit 90 seconds.");
    let line = recording_line(&recording, u64::MAX)?;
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
