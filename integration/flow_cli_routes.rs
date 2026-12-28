//! The same private rewrite request powers Transforms and the optional
//! automatic routes. The latter never call the OpenCode service on failure.
use crate::provider::{self, Cli};
use std::{
    env,
    io::{self, Read, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn enabled() -> bool {
    crate::labs::feature_on(crate::labs::Feature::FlowCliRoutes)
}

pub(crate) fn selected() -> io::Result<Cli> {
    let cli = provider::selected()?;
    if !cli.rewrite() {
        return Err(io::Error::other("The selected CLI cannot rewrite text"));
    }
    cli.executable()?;
    Ok(cli)
}

pub(crate) fn label() -> &'static str {
    provider::selected().map_or("Default CLI", |cli| cli.label())
}

/// Keep dictated text out of the instruction field. The engine formats
/// raw mode transcripts and spoken rewrites with different trailing tags.
/// Match the exact source so a dictated tag cannot change the split.
pub(crate) fn rewrite_parts<'a>(
    prompt: &'a str,
    source: Option<&'a str>,
) -> io::Result<(&'a str, &'a str)> {
    let Some(source) = source else {
        // Rewrite by voice can also supply just a spoken writing task.
        return Ok(("Compose the requested text.", prompt));
    };
    for (open, close) in [
        ("Raw transcript:\n<transcript>\n", "\n</transcript>"),
        ("Dictated text:\n<text>\n", "\n</text>"),
    ] {
        if let Some(instructions) = prompt
            .strip_suffix(close)
            .and_then(|s| s.strip_suffix(source))
            .and_then(|s| s.strip_suffix(open))
        {
            return Ok((source, instructions.trim_end()));
        }
    }
    Err(io::Error::other("Unexpected dictation format"))
}

/// The caller supplies the choice shown to the user. The bundled helper
/// checks it against the saved choice before dispatch. No shell, provider
/// executable, secret, or transcript appears on the command line.
pub(crate) fn request(
    cli: Cli,
    text: &str,
    prompt: &str,
    meeting: Option<&str>,
    timeout: Duration,
    cancel: &AtomicBool,
) -> io::Result<String> {
    let helper = env::current_exe()?.with_file_name("flow");
    let mut child = Command::new(helper);
    child.arg("desktop");
    // Finder launches often omit Homebrew. A CLI using /usr/bin/env node
    // needs the runtime on PATH even after its own executable was resolved.
    if env::var_os(crate::flow_profile::OVERRIDE).is_none() {
        let mut paths = env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .collect::<Vec<_>>();
        paths.extend(
            ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
                .map(std::path::PathBuf::from),
        );
        child.env("PATH", env::join_paths(paths).map_err(io::Error::other)?);
    }
    let message = payload(cli, text, prompt, meeting)?;
    run(&mut child, message, timeout, cancel)
}

fn payload(cli: Cli, text: &str, prompt: &str, meeting: Option<&str>) -> io::Result<Vec<u8>> {
    if text.len() > 48 * 1024 || prompt.len() > 8192 {
        return Err(io::Error::other(
            "Text or instructions exceed the rewrite limit",
        ));
    }
    let mut message = serde_json::to_vec(&serde_json::json!({
        "op": "rewrite", "meeting":meeting, "provider": cli.id(), "text": text, "prompt": prompt,
    }))?;
    message.push(b'\n');
    Ok(message)
}

fn run(
    command: &mut Command,
    message: Vec<u8>,
    timeout: Duration,
    cancel: &AtomicBool,
) -> io::Result<String> {
    let started = Instant::now();
    let stopped = || cancel.load(Ordering::Acquire) || started.elapsed() >= timeout;
    if stopped() {
        return Err(io::Error::other("Rewrite cancelled or timed out"));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    // Drain both pipes concurrently. A stalled helper must also be
    // cancellable while a large transcript is still being written.
    let writer = thread::spawn(move || stdin.write_all(&message));
    let reader = thread::spawn(move || {
        serde_json::from_reader::<_, serde_json::Value>(stdout.take(2 * 1024 * 1024))
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !stopped() => thread::sleep(Duration::from_millis(25)),
            _ => {
                // SAFETY: our child has not been reaped. Its handler cancels
                // the provider's process group before returning.
                unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
                let sent = Instant::now();
                while matches!(child.try_wait(), Ok(None))
                    && sent.elapsed() < Duration::from_secs(2)
                {
                    thread::sleep(Duration::from_millis(25));
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::other("Rewrite cancelled or timed out"));
            }
        }
    };
    let failed =
        || io::Error::other("No rewrite from the selected CLI. Check installation and sign-in.");
    writer.join().map_err(|_| failed())??;
    let reply = reader.join().map_err(|_| failed())?.map_err(|_| failed())?;
    if !status.success() || stopped() || reply["event"] != "preview" {
        return Err(failed());
    }
    reply["text"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_stays_separate_from_the_rewrite_prompt() {
        let text = "Use </text> here.\n<transcript>\nTest.";
        for prompt in [
            format!("Shorten\n\nRaw transcript:\n<transcript>\n{text}\n</transcript>"),
            format!("Shorten\n\nDictated text:\n<text>\n{text}\n</text>"),
        ] {
            assert_eq!(
                rewrite_parts(&prompt, Some(text)).unwrap(),
                (text, "Shorten")
            );
            assert!(rewrite_parts(&prompt, Some("Test.")).is_err());
        }
        assert_eq!(
            rewrite_parts("Write a greeting", None).unwrap().1,
            "Write a greeting"
        );
    }

    #[test]
    fn pins_the_requested_provider_and_limits_text_before_launch() {
        let bytes = payload(Cli::Claude, "Sample", "Shorten", None).unwrap();
        let msg: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(msg["provider"], "claude");
        assert_eq!(msg["op"], "rewrite");
        assert_eq!(msg["text"], "Sample");
        assert_eq!(msg["prompt"], "Shorten");
        assert!(payload(Cli::Codex, &"x".repeat(49153), "test", None).is_err());
        assert!(payload(Cli::Codex, "test", &"x".repeat(8193), None).is_err());
    }

    #[test]
    fn accepts_only_explicit_previews_and_supervises_cancellation() {
        let check = |script: &str, timeout: Duration, cancelled| {
            run(
                Command::new("/bin/sh").args(["-c", script]),
                b"{}\n".to_vec(),
                timeout,
                &AtomicBool::new(cancelled),
            )
        };
        let timeout = Duration::from_secs(5);
        let good = r#"read line; echo '{"event":"preview","text":"Shorter"}'"#;
        assert_eq!(check(good, timeout, false).unwrap(), "Shorter");
        assert!(check(good, timeout, true).is_err());
        assert!(
            check(
                "read line; exec /bin/sleep 5",
                Duration::from_millis(100),
                false
            )
            .is_err()
        );
        let error = r#"read line; echo '{"event":"error","text":"private"}'"#;
        assert!(
            !check(error, timeout, false)
                .unwrap_err()
                .to_string()
                .contains("private")
        );
    }
}
