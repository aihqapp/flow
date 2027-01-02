use anyhow::{Context, Result, ensure};
use std::{
    env,
    fs::File,
    io::{ErrorKind, Read},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn bounded_text(file: File, limit: u64) -> Result<String> {
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= limit, "Command output too large");
    Ok(text)
}

pub(crate) fn command(program: &Path, directory: &Path) -> Command {
    let mut cmd = Command::new(program);
    for (key, _) in env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(directory)
        .env("PWD", directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

pub(crate) fn run(command: Command, timeout: Duration, name: &str) -> Result<()> {
    supervise(command, timeout, name, || Ok(true))
}

pub(crate) fn capture(
    command: Command,
    timeout: Duration,
    name: &str,
    limit: u64,
) -> Result<String> {
    capture_cancellable(command, timeout, name, limit, || Ok(()))
}

pub(crate) fn capture_cancellable(
    command: Command,
    timeout: Duration,
    name: &str,
    limit: u64,
    check: impl Fn() -> Result<()>,
) -> Result<String> {
    capture_with(command, None, timeout, name, limit, check, |_| false)
}

/// Inspect stdout chunks synchronously. Keep the callback nonblocking and
/// return true only for meaningful progress. The ceiling never moves.
pub(crate) fn capture_active(
    command: Command,
    idle: Duration,
    ceiling: Duration,
    name: &str,
    limit: u64,
    on_bytes: impl FnMut(&[u8]) -> bool,
) -> Result<String> {
    capture_with(
        command,
        Some(idle),
        ceiling,
        name,
        limit,
        || Ok(()),
        on_bytes,
    )
}

fn capture_with(
    mut command: Command,
    idle: Option<Duration>,
    ceiling: Duration,
    name: &str,
    limit: u64,
    check: impl Fn() -> Result<()>,
    mut on_bytes: impl FnMut(&[u8]) -> bool,
) -> Result<String> {
    check()?;
    let (mut reader, writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    command.stdout(OwnedFd::from(writer)).stderr(Stdio::null());
    let mut output = Vec::new();
    let mut buffer = [0; 16384];
    let mut last_progress = Instant::now();
    supervise(command, ceiling, name, || {
        check()?;
        // Drain queued progress before testing inactivity. Bound each batch
        // so a noisy writer cannot postpone cancellation or either deadline.
        let mut eof = false;
        for _ in 0..16 {
            match reader.read(&mut buffer) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(n) => {
                    ensure!(
                        output.len() as u64 + n as u64 <= limit,
                        "Command output too large"
                    );
                    output.extend_from_slice(&buffer[..n]);
                    if on_bytes(&buffer[..n]) {
                        last_progress = Instant::now();
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(idle) = idle {
            ensure!(
                last_progress.elapsed() < idle,
                "{name} timed out due to inactivity"
            );
        }
        Ok(eof)
    })?;
    String::from_utf8(output).map_err(|_| anyhow::anyhow!("Invalid {name} output"))
}

fn supervise(
    mut command: Command,
    timeout: Duration,
    name: &str,
    mut drained: impl FnMut() -> Result<bool>,
) -> Result<()> {
    ensure!(!crate::interrupted(), "Cancelled");
    let mut child = command
        .process_group(0)
        .spawn()
        .with_context(|| format!("Cannot start {name}"))?;
    drop(command); // Close the parent's copy of stdout so the reader gets EOF.
    let start = Instant::now();
    let status = (|| -> Result<_> {
        loop {
            ensure!(!crate::interrupted(), "Cancelled");
            ensure!(start.elapsed() < timeout, "{name} timed out");
            // Retain the group leader until all writers close, including
            // descendants that outlive the direct child.
            if drained()?
                && let Some(status) = child.try_wait()?
            {
                return Ok(status);
            }
            thread::sleep(Duration::from_millis(10));
        }
    })();
    if status.is_err() {
        terminate_group(&mut child);
    }
    let status = status?;
    ensure!(status.success(), "{name} failed ({status})");
    Ok(())
}

/// Terminate a child started with process_group(0) and all of its helpers.
/// Call before reaping the group leader or closing its IPC handles.
pub(crate) fn terminate_group(child: &mut Child) {
    // SAFETY: the child is still owned and unreaped, so its PID is
    // reserved. Its isolated group has the same ID as its PID.
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_extends_capture_beyond_the_idle_window() -> Result<()> {
        use std::io::Write;
        use std::sync::mpsc;

        // Start the timed sequence only after capture sees the first byte.
        // Spawning a separate sleep process for each write can itself exceed
        // the idle window on a contended macOS runner.
        let idle = Duration::from_secs(2);
        let (input, mut writer) = UnixStream::pair()?;
        let mut active = Command::new("/bin/cat");
        active.stdin(OwnedFd::from(input));
        let (started, ready) = mpsc::channel();
        let expected = b"abcdefghijklmnopqrstuvwxy";
        let producer = thread::spawn(move || -> Result<()> {
            writer.write_all(&expected[..1])?;
            ready.recv_timeout(Duration::from_secs(10))?;
            for byte in &expected[1..] {
                thread::sleep(Duration::from_millis(100));
                writer.write_all(&[*byte])?;
            }
            Ok(())
        });
        let mut observed = Vec::new();
        let start = Instant::now();
        let output = capture_active(
            active,
            idle,
            Duration::from_secs(15),
            "test",
            expected.len() as u64,
            |bytes| {
                if observed.is_empty() {
                    let _ = started.send(());
                }
                observed.extend_from_slice(bytes);
                true
            },
        );
        let written = producer.join().unwrap();
        let output = output?;
        written?;
        assert!(start.elapsed() > idle);
        assert_eq!(output.as_bytes(), expected);
        assert_eq!(observed, expected);
        Ok(())
    }

    #[test]
    fn inherited_stdout_cannot_bypass_either_deadline() {
        for (progress, expected) in [
            (false, "test timed out due to inactivity"),
            (true, "test timed out"),
        ] {
            let mut inherited = Command::new("/bin/sh");
            // The group leader exits while a helper keeps writing.
            inherited.args([
                "-c",
                "(for i in 1 2 3 4 5 6 7 8 9 10; do printf .; sleep 0.05; done) & exit 0",
            ]);
            let error = capture_active(
                inherited,
                Duration::from_millis(200),
                Duration::from_millis(400),
                "test",
                10,
                |_| progress,
            )
            .unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
    }

    #[test]
    fn capture_limits_live_output_and_keeps_errors_private() -> Result<()> {
        let mut noisy = Command::new("/bin/sh");
        noisy.args(["-c", "while :; do printf private; done"]);
        let start = Instant::now();
        let err = capture(noisy, Duration::from_secs(5), "test", 32).unwrap_err();
        assert_eq!(format!("{err:#}"), "Command output too large");
        assert!(start.elapsed() < Duration::from_secs(3));
        Ok(())
    }

    #[test]
    fn capture_accepts_exact_limit_and_bounds_wait_for_inherited_stdout() -> Result<()> {
        let mut exact = Command::new("/bin/sh");
        exact.args(["-c", "printf test"]);
        assert_eq!(capture(exact, Duration::from_secs(5), "test", 4)?, "test");
        let mut inherited = Command::new("/bin/sh");
        inherited.args(["-c", "sleep 15 & exit 0"]);
        let err = capture(inherited, Duration::from_millis(150), "test", 4).unwrap_err();
        assert!(err.to_string().contains("timed out"));
        Ok(())
    }
}
