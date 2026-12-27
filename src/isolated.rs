//! One ephemeral provider request. Callers supply a fixed task and a strict response schema.

use crate::process::{bounded_text, command, terminate_group};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    env,
    fs::{self, File},
    io::{Seek, Write},
    os::unix::{
        fs::{PermissionsExt, symlink},
        process::CommandExt,
    },
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn check(cancelled: &AtomicBool) -> Result<()> {
    ensure!(
        !cancelled.load(Ordering::Acquire) && !crate::interrupted(),
        "Cancelled"
    );
    Ok(())
}

pub(crate) fn request(
    instructions: &str,
    data: &str,
    schema: serde_json::Value,
    png: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<String> {
    let scratch = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()?;
    let dir = scratch.path();
    let work = dir.join("task");
    fs::create_dir(&work)?;
    let home = env::var_os("CODEX_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
        .context("Cannot locate Codex home")?;
    ensure!(home.is_absolute(), "Use an absolute CODEX_HOME");
    let auth = home.join("auth.json");
    if auth.is_file() {
        symlink(auth, dir.join("auth.json"))?;
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let executable = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("codex"))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .context("Cannot find Codex on PATH")?;
    let mut input = tempfile::tempfile()?;
    writeln!(input, "{instructions}\n{data}")?;
    input.rewind()?;
    let response = dir.join("answer");
    let spec = dir.join("schema.json");
    fs::write(&spec, schema.to_string())?;
    let mut cmd = command(&executable, &work);
    // Isolate HOME too: Codex can otherwise discover skills outside CODEX_HOME.
    // Permit account auth via the link above or the CLI's API key environment.
    cmd.env_clear()
        .env("HOME", dir)
        .env("PATH", path)
        .env("PWD", &work);
    if let Some(key) = env::var_os("CODEX_API_KEY") {
        cmd.env("CODEX_API_KEY", key);
    }
    cmd.env("CODEX_HOME", dir)
        .args([
            "exec",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "-c",
            "approval_policy=\"never\"",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "history.persistence=\"none\"",
            "-c",
            "project_doc_max_bytes=0",
            "-c",
            "model_reasoning_effort=\"low\"",
        ])
        .arg("--output-schema")
        .arg(&spec)
        .arg("--output-last-message")
        .arg(&response);
    for feature in [
        "shell_tool",
        "unified_exec",
        "apps",
        "plugins",
        "hooks",
        "multi_agent",
        "goals",
        "in_app_browser",
        "in_app_local_automation",
        "browser_use",
        "image_generation",
        "view_image",
    ] {
        cmd.args(["--disable", feature]);
    }
    if let Some(encoded) = png {
        let image = dir.join("window.png");
        fs::write(
            &image,
            STANDARD.decode(encoded).context("Invalid window image")?,
        )?;
        cmd.arg("--image").arg(image);
    }
    check(cancelled)?;
    cmd.arg("-").stdin(input);
    supervise(&mut cmd, cancelled, Duration::from_secs(90))?;
    bounded_text(
        File::open(response).context("Missing Codex reply")?,
        64 * 1024,
    )
}

fn supervise(
    cmd: &mut std::process::Command,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<()> {
    check(cancelled)?;
    let mut child = cmd.process_group(0).spawn().context("Cannot start Codex")?;
    let start = Instant::now();
    let result = loop {
        if let Err(error) = check(cancelled) {
            break Err(error);
        }
        if start.elapsed() >= timeout {
            break Err(anyhow::anyhow!("Codex request timed out"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => break Err(error.into()),
        }
    };
    if result.is_err() {
        terminate_group(&mut child)
    }
    ensure!(
        result?.success(),
        "Codex request failed. Check Codex installation and sign-in."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupts_and_reaps_planner() {
        for stop in [false, true] {
            let mut cmd = std::process::Command::new("/bin/sleep");
            cmd.arg("10");
            let start = Instant::now();
            let error =
                supervise(&mut cmd, &AtomicBool::new(stop), Duration::from_millis(50)).unwrap_err();
            assert!(start.elapsed() < Duration::from_secs(3));
            assert!(
                error
                    .to_string()
                    .contains(if stop { "Cancelled" } else { "timed out" })
            );
        }
    }
}
