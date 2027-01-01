//! One independent provider request. Callers supply a fixed task and a strict response schema.

#[path = "cli_adapter.rs"]
pub(crate) mod cli_adapter;
#[cfg(windows)]
#[path = "isolated_login.rs"]
pub(crate) mod login;
use crate::process::{bounded_text, command, terminate_group};
use crate::provider::Cli;
use crate::providers::Options;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    env,
    fs::{self, File},
    io::{Seek, Write},
    path::{Path, PathBuf},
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

pub(crate) fn codex_home() -> Result<PathBuf> {
    let home = env::var_os("CODEX_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
        .context("Cannot locate Codex home")?;
    ensure!(home.is_absolute(), "Use an absolute CODEX_HOME");
    Ok(home)
}

// Import only model and reasoning preferences. Never import tools, startup
// hooks, trusted directories, custom endpoints or permissions into isolated jobs.
fn codex_config(home: &Path) -> Result<toml::Table> {
    #[cfg(unix)]
    let flags = libc::O_NONBLOCK;
    #[cfg(windows)]
    let flags = windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    let config = match File::options()
        .read(true)
        .custom_flags(flags)
        .open(home.join("config.toml"))
    {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(_) => anyhow::bail!("Cannot read the default Codex model"),
    };
    ensure!(config.metadata()?.is_file(), "Invalid Codex configuration");
    let raw = bounded_text(config, 2 * 1024 * 1024)?;
    toml::from_str::<toml::Table>(&raw)
        .ok()
        .context("Cannot read the default Codex model")
}

pub(crate) fn codex_model(cmd: &mut std::process::Command, home: &Path) -> Result<()> {
    apply_codex_options(cmd, home, &Options::load(Cli::Codex)?)
}

pub(crate) fn codex_defaults(home: &Path) -> Result<Options> {
    let table = codex_config(home)?;
    let profile = table
        .get("profile")
        .and_then(toml::Value::as_str)
        .and_then(|name| table.get("profiles")?.get(name));
    let option = |key: &str| profile.and_then(|p| p.get(key)).or_else(|| table.get(key));
    if let Some(provider) = option("model_provider") {
        ensure!(
            provider.as_str() == Some("openai"),
            "This Codex provider needs a custom connection. Select a supported CLI in Flow."
        );
    }
    let string = |key| -> Result<String> {
        match option(key) {
            Some(value) => Ok(value
                .as_str()
                .context("Invalid Codex configuration")?
                .to_owned()),
            None => Ok(String::new()),
        }
    };
    let model = string("model")?;
    ensure!(
        model.len() <= 256
            && !model.starts_with('-')
            && !model.chars().any(|c| c.is_control() || c.is_whitespace()),
        "Invalid Codex model"
    );
    let effort = string("model_reasoning_effort")?;
    ensure!(
        effort.len() <= 32 && effort.bytes().all(|b| b.is_ascii_lowercase()),
        "Invalid Codex effort"
    );
    Ok(Options { model, effort })
}

fn apply_codex_options(
    cmd: &mut std::process::Command,
    home: &Path,
    options: &Options,
) -> Result<()> {
    let mut effective = codex_defaults(home)?;
    if !options.model.is_empty() {
        effective.model.clone_from(&options.model);
    }
    if !options.effort.is_empty() {
        ensure!(
            crate::providers::codex_can_inherit(home, &effective.model, &options.effort),
            "The Codex model changed. Reset the reasoning effort in General → AI provider."
        );
        effective.effort.clone_from(&options.effort);
    } else if !effective.effort.is_empty()
        && !crate::providers::codex_can_inherit(home, &effective.model, &effective.effort)
    {
        // The chosen model does not support the profile's effort. Let
        // Codex use this model's own default instead.
        effective.effort.clear();
    }
    if !effective.model.is_empty() {
        cmd.arg("--model").arg(effective.model);
    }
    if !effective.effort.is_empty() {
        cmd.arg("-c")
            .arg(format!("model_reasoning_effort={}", effective.effort));
    }
    Ok(())
}

pub(crate) fn request_for(
    cli: Cli,
    instructions: &str,
    data: &str,
    schema: serde_json::Value,
    png: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<String> {
    let builder = &mut tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(fs::Permissions::from_mode(0o700));
    let scratch = builder.tempdir()?;
    #[cfg(windows)]
    crate::private_fs::protect(scratch.path())?;
    let dir = scratch.path();
    let work = dir.join("task");
    fs::create_dir(&work)?;
    check(cancelled)?;
    if cli != Cli::Codex {
        ensure!(png.is_none(), "Screen images require Codex.");
        return cli_adapter::structured(cli, &work, instructions, data, &schema, cancelled);
    }
    let home = codex_home()?;
    #[cfg(windows)]
    let session = login::active()?;
    #[cfg(windows)]
    let account = session.as_ref().map(|s| s.home.as_path());
    #[cfg(unix)]
    let account: Option<&Path> = None;
    // An explicit key needs no access to the account file. Never copy
    // a refresh token into temporary storage to work around Windows policy.
    #[cfg(unix)]
    if account.is_none()
        && home.join("auth.json").is_file()
        && env::var_os("CODEX_API_KEY").is_none_or(|key| key.is_empty())
    {
        symlink(home.join("auth.json"), dir.join("auth.json")).context(
            "Could not link Codex authentication. Check symlink permissions or use CODEX_API_KEY.",
        )?;
    }
    let executable = cli.executable()?;
    let mut input = tempfile::tempfile()?;
    writeln!(input, "{instructions}\n{data}")?;
    input.rewind()?;
    let response = dir.join("answer");
    let spec = dir.join("schema.json");
    fs::write(&spec, schema.to_string())?;
    let mut cmd = command(&executable, &work);
    environment(&mut cmd, dir, &work, account)?;
    if account.is_none()
        && let Some(key) = env::var_os("CODEX_API_KEY")
    {
        cmd.env("CODEX_API_KEY", key);
    }
    cmd.args([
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
    ])
    .arg("--output-schema")
    .arg(&spec)
    .arg("--output-last-message")
    .arg(&response);
    // Only exec receives this override. Login/logout always use Flow's account.
    #[cfg(windows)]
    if account.is_none() && env::var_os("CODEX_API_KEY").is_none_or(|key| key.is_empty()) {
        existing_session(&mut cmd, &home);
    }
    codex_model(&mut cmd, &home)?;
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
        anyhow::ensure!(
            !image.as_os_str().as_encoded_bytes().contains(&b','),
            "Unsupported temporary folder"
        );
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

#[cfg(windows)]
fn existing_session(cmd: &mut std::process::Command, home: &Path) {
    // Let exec resolve credentials without linking or copying tokens.
    // Paired with --ignore-user-config, --ignore-rules and --ephemeral.
    cmd.env("CODEX_HOME", home).args([
        "-c",
        "skills.bundled.enabled=false",
        "-c",
        "skills.include_instructions=false",
        "-c",
        "memories.use_memories=false",
        "-c",
        "memories.generate_memories=false",
        "--disable",
        "external_agent_memory_import",
        "--disable",
        "computer_use",
        "--disable",
        "memories",
    ]);
}

fn environment(
    cmd: &mut std::process::Command,
    dir: &Path,
    work: &Path,
    account: Option<&Path>,
) -> Result<()> {
    cmd.env_clear()
        .env("HOME", dir)
        .env("PATH", env::var_os("PATH").unwrap_or_default())
        .env("PWD", work)
        .env("CODEX_HOME", account.unwrap_or(dir));
    #[cfg(windows)]
    {
        for name in ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP"] {
            cmd.env(name, dir);
        }
        cmd.env(
            "SystemRoot",
            env::var_os("SystemRoot").context("Missing SystemRoot")?,
        );
        if account.is_some() {
            cmd.args([
                "-c",
                "cli_auth_credentials_store=\"keyring\"",
                "-c",
                "skills.bundled.enabled=false",
                "-c",
                "skills.include_instructions=false",
            ]);
        }
    }
    Ok(())
}

fn supervise(
    cmd: &mut std::process::Command,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<()> {
    check(cancelled)?;
    let mut child = crate::process::spawn_group(cmd).context("Cannot start Codex")?;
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
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        for stop in [false, true] {
            let mut cmd = crate::process::test_shell();
            cmd.args(["-c", "sleep 10"]);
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

#[test]
fn only_model_and_effort_are_carried_over_to_isolated_codex() -> Result<()> {
    let home = tempfile::tempdir()?;
    let mut cmd = std::process::Command::new("codex");
    apply_codex_options(&mut cmd, home.path(), &Options::default())?;
    assert_eq!(cmd.get_args().count(), 0);
    let config = home.path().join("config.toml");
    fs::write(
        &config,
        "model = 'default-choice'\nnotify = ['example-command']",
    )?;
    apply_codex_options(&mut cmd, home.path(), &Options::default())?;
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["--model", "default-choice"]
    );
    fs::write(
        &config,
        "profile = 'p'\nmodel = 'base'\n[profiles.p]\nmodel = 'profile-choice'",
    )?;
    let mut cmd = std::process::Command::new("codex");
    apply_codex_options(&mut cmd, home.path(), &Options::default())?;
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["--model", "profile-choice"]
    );
    fs::write(&config, "model_reasoning_effort = 'medium'")?;
    let mut cmd = std::process::Command::new("codex");
    apply_codex_options(&mut cmd, home.path(), &Options::default())?;
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["-c", "model_reasoning_effort=medium"]
    );
    for bad in [
        "model_reasoning_effort = 'low --unsafe'",
        "model = '--unsafe'",
        "malformed private trace",
        "model_provider = 'other'",
    ] {
        fs::write(&config, bad)?;
        let error = apply_codex_options(&mut cmd, home.path(), &Options::default()).unwrap_err();
        assert!(!format!("{error:#}").contains("private"));
    }
    Ok(())
}
