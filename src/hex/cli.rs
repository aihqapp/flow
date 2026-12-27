//! File transcription uses the CLI schema, independent of live capture.
use crate::process;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{path::Path, process::Command, time::Duration};

const SCHEMA: u32 = 6;

fn command() -> Result<Command> {
    Ok(process::command(
        Path::new("hex"),
        &std::env::current_dir()?,
    ))
}

pub fn check(desktop_version: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Status {
        version: u32,
        app_version: String,
    }
    let mut version = command()?;
    version.arg("--version");
    let cli = process::capture(version, Duration::from_secs(5), "Hex CLI version", 512)?;
    ensure!(
        cli.trim() == format!("hex {desktop_version}"),
        "Hex CLI and desktop versions differ. Check PATH."
    );
    let mut status = command()?;
    status.args(["status", "--json"]);
    let output = process::capture(
        status,
        Duration::from_secs(5),
        "Hex CLI status",
        1024 * 1024,
    )?;
    let report: Status =
        serde_json::from_str(&output).map_err(|_| anyhow::anyhow!("Invalid Hex CLI status"))?;
    ensure!(
        report.version == SCHEMA && report.app_version == desktop_version,
        "Unsupported Hex CLI schema or mismatched host"
    );
    Ok(())
}

pub fn transcribe(path: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Transcript {
        version: u32,
        status: String,
        text: String,
    }
    let file = path
        .canonicalize()
        .context("Cannot locate the audio file")?;
    ensure!(file.is_file(), "Select a regular audio file");
    let mut cmd = command()?;
    cmd.args(["transcribe", "--json"]).arg(file);
    let output = process::capture(
        cmd,
        Duration::from_secs(120),
        "Hex transcription",
        1024 * 1024,
    )?;
    let reply: Transcript = serde_json::from_str(&output)
        .map_err(|_| anyhow::anyhow!("Unexpected Hex transcription response"))?;
    ensure!(
        reply.version == SCHEMA && reply.status == "transcript",
        "Unsupported Hex CLI response"
    );
    Ok(reply.text)
}
