//! Private DevTools connection. Never attach to a listening port or existing profile.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::PermissionsExt, net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub(super) struct Pipe {
    child: Child,
    _profile: tempfile::TempDir,
    writer: UnixStream,
    reader: BufReader<UnixStream>,
    serial: u64,
}

fn endpoint(stream: UnixStream) -> Result<OwnedFd> {
    // SAFETY: stream is live. Duplicate above Chromium's descriptors 3 and 4.
    let fd = unsafe { libc::fcntl(stream.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 5) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

impl Pipe {
    pub(super) fn open() -> Result<Self> {
        let executable = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/usr/bin/chromium",
            "/usr/bin/google-chrome",
        ]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .context("Install Chrome, Chromium, Brave or Edge to use browser tasks.")?;
        let profile = tempfile::Builder::new()
            .prefix("flow-browser-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let home = profile.path().canonicalize()?;
        let data = home.join("Profile");
        std::fs::create_dir(&data)?;
        let (writer, input) = UnixStream::pair()?;
        let (reader, output) = UnixStream::pair()?;
        writer.set_write_timeout(Some(Duration::from_secs(2)))?;
        reader.set_read_timeout(Some(Duration::from_secs(4)))?;
        let input = endpoint(input)?;
        let output = endpoint(output)?;
        let mut launch = Command::new(executable);
        launch
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", &home)
            .env("CFFIXED_USER_HOME", &home)
            .env("TMPDIR", &home)
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .arg(format!(
                "--user-data-dir={}",
                data.to_str().context("Unsupported profile path.")?
            ))
            .args([
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-extensions",
                "--use-mock-keychain",
                "--disable-component-update",
                "--disable-default-apps",
                "--disable-search-engine-choice-screen",
                "about:blank",
            ]);
        // SAFETY: only async-signal-safe dup2 and errno reads between fork and exec.
        unsafe {
            launch.pre_exec(move || {
                if libc::dup2(input.as_raw_fd(), 3) < 0 || libc::dup2(output.as_raw_fd(), 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = launch
            .spawn()
            .context("Could not start an isolated browser.")?;
        let mut pipe = Self {
            child,
            _profile: profile,
            writer,
            reader: BufReader::new(reader),
            serial: 0,
        };
        pipe.call(
            None,
            "Browser.setDownloadBehavior",
            json!({"behavior":"deny"}),
        )?;
        Ok(pipe)
    }

    pub(super) fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        self.serial += 1;
        let mut message = json!({"id":self.serial, "method":method, "params":params});
        if let Some(id) = session {
            message["sessionId"] = json!(id);
        }
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(0);
        self.writer
            .write_all(&bytes)
            .context("Browser disconnected.")?;
        let started = Instant::now();
        loop {
            ensure!(
                started.elapsed() < Duration::from_secs(5) && !crate::interrupted(),
                "Browser stopped responding."
            );
            bytes.clear();
            self.reader
                .by_ref()
                .take(2 * 1024 * 1024)
                .read_until(0, &mut bytes)
                .context("Browser stopped responding.")?;
            ensure!(
                bytes.pop() == Some(0),
                "Lost the browser or received an oversized response."
            );
            let mut reply: Value = serde_json::from_slice(&bytes)?;
            if reply["id"] == self.serial {
                ensure!(
                    reply["result"].is_object() && reply["sessionId"].as_str() == session,
                    "Browser rejected {method}. Check the page before continuing."
                );
                return Ok(reply["result"].take());
            }
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self
            .writer
            .write_all(b"{\"id\":0,\"method\":\"Browser.close\"}\0");
        let _ = self.writer.shutdown(std::net::Shutdown::Write);
        for _ in 0..40 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                // Chrome's crash reporter can finish writing its support
                // directory just after the main process exits on macOS.
                std::thread::sleep(Duration::from_millis(200));
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
