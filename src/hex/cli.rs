//! File transcription uses the CLI schema, independent of live capture.
use crate::process;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{path::Path, process::Command, time::Duration};

const SCHEMA: u32 = 6;

fn command() -> Result<Command> {
    super::Engine::locate()?.command()
}

fn matches_version(cli: &str, desktop_version: &str) -> bool {
    // A source build adds local-build and commit metadata to clap's long version.
    let version = cli.trim().split(" · ").next().unwrap_or_default();
    ["hex", "FlowVoice", "flow"]
        .iter()
        .any(|name| version == format!("{name} {desktop_version}"))
}

pub fn check(desktop_version: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Status {
        version: u32,
        app_version: String,
    }
    let mut version = command()?;
    version.arg("--version");
    let cli = process::capture(version, Duration::from_secs(5), "Flow engine version", 512)?;
    ensure!(
        matches_version(&cli, desktop_version),
        "The bundled engine and running Flow versions differ. Restart Flow."
    );
    let mut status = command()?;
    status.args(["status", "--json"]);
    let output = process::capture(
        status,
        Duration::from_secs(5),
        "Flow engine status",
        1024 * 1024,
    )?;
    let report: Status =
        serde_json::from_str(&output).map_err(|_| anyhow::anyhow!("Invalid Flow engine status"))?;
    ensure!(
        report.version == SCHEMA && report.app_version == desktop_version,
        "Unsupported Flow engine schema or mismatched host"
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
        "Flow transcription",
        1024 * 1024,
    )?;
    let reply: Transcript = serde_json::from_str(&output)
        .map_err(|_| anyhow::anyhow!("Unexpected Flow transcription response"))?;
    ensure!(
        reply.version == SCHEMA && reply.status == "transcript",
        "Unsupported Flow engine response"
    );
    Ok(reply.text)
}

#[test]
fn checks_the_engine_version_before_its_local_build_metadata() {
    assert!(matches_version(
        "hex 3.9.1 · Local build · updates off · commit\n",
        "3.9.1"
    ));
    assert!(matches_version("FlowVoice 3.9.1", "3.9.1"));
    assert!(!matches_version("hex 3.9.10", "3.9.1"));
    assert!(!matches_version(
        "hex 3.9.0 · Local build · updates off",
        "3.9.1"
    ));
}
