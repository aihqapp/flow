//! Engine API v2 level events. Only subscribe to our own capture. No audio,
//! ordinary dictation events, partial transcripts or meeting streams.
use super::{CONTROL, Recording, check};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader, Read},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

impl Recording {
    /// A closed receiver means the stream ended or was invalid. The caller
    /// still owns the lease and can cancel even when the stream is blocked.
    pub(crate) fn levels(&self) -> Result<Receiver<f32>> {
        let session = &self.session;
        session.hex.engine.verify(session.hex.pid)?;
        let response = session
            .hex
            .agent
            .get(format!(
                "{}/dictations/{}/levels",
                session.hex.base, session.capture.id
            ))
            .header("Authorization", &session.hex.bearer)
            .header("X-Hex-Dictation-Token", &session.capture.owner_token)
            .header("Accept", "text/event-stream")
            .config()
            .timeout_global(Some(Duration::from_secs(105)))
            .timeout_recv_response(Some(CONTROL))
            .timeout_per_read(Some(CONTROL))
            .build()
            .call();
        let mut stream = BufReader::new(check(response, 200)?.into_reader());
        let (tx, rx) = mpsc::sync_channel(32);
        thread::Builder::new().spawn(move || {
            while let Ok(level) = next_level(&mut stream) {
                if tx.send(level).is_err() {
                    break;
                }
            }
        })?;
        Ok(rx)
    }
}

fn next_level(reader: &mut impl BufRead) -> Result<f32> {
    #[derive(Deserialize)]
    struct Level {
        #[serde(rename = "rmsDb")]
        rms: f32,
    }

    let mut line = String::new();
    loop {
        line.clear();
        reader.take(1024).read_line(&mut line)?;
        ensure!(line.ends_with('\n'), "Missing or oversized level event");
        if let Some(value) = line.strip_prefix("data:") {
            let level = serde_json::from_str::<Level>(value)
                .ok()
                .context("Invalid level event")?;
            ensure!(level.rms.is_finite(), "Invalid level");
            return Ok(level.rms);
        }
    }
}
