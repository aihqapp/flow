//! Private DevTools connection. Never attach to a listening port or existing profile.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[cfg(unix)]
pub(super) use std::os::unix::net::UnixStream as Stream;
#[cfg(unix)]
use std::{
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::PermissionsExt, net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Child;
#[cfg(windows)]
pub(super) use windows::Stream;

pub(super) struct Pipe {
    child: Option<(Child, tempfile::TempDir)>,
    writer: Stream,
    reader: Reader,
    pub(super) lifecycle: super::lifecycle::Monitor,
    cancelled_read: Option<(u64, Option<String>)>,
    serial: u64,
}

#[cfg(unix)]
fn endpoint(stream: UnixStream) -> Result<OwnedFd> {
    // SAFETY: stream is live. Duplicate above Chromium's descriptors 3 and 4.
    let fd = unsafe { libc::fcntl(stream.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 5) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

const FLAGS: &[&str] = &[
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
];

impl Pipe {
    #[cfg(unix)]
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
            .args(FLAGS);
        // SAFETY: only async-signal-safe dup2 and errno reads between fork and exec.
        unsafe {
            launch.pre_exec(move || {
                if libc::dup2(input.as_raw_fd(), 3) < 0 || libc::dup2(output.as_raw_fd(), 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut pipe = Self::connect(writer, reader)?;
        let child = launch
            .spawn()
            .context("Could not start an isolated browser.")?;
        // Drop the pre_exec closure's copies of the browser endpoints before
        // waiting for the handshake. Startup failure must produce EOF.
        drop(launch);
        pipe.child = Some((child, profile));
        pipe.handshake()
    }

    #[cfg(windows)]
    pub(super) fn open() -> Result<Self> {
        windows::open(false)
    }

    fn handshake(mut self) -> Result<Self> {
        self.call(
            None,
            "Browser.setDownloadBehavior",
            json!({"behavior":"deny"}),
        )?;
        Ok(self)
    }

    pub(super) fn connect(writer: Stream, input: Stream) -> Result<Self> {
        let lifecycle = super::lifecycle::Monitor::default();
        let reader = Reader::start(input, lifecycle.clone())?;
        Ok(Self {
            child: None,
            reader,
            writer,
            serial: 0,
            lifecycle,
            cancelled_read: None,
        })
    }

    pub(super) fn resume(
        &mut self,
        interrupt: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<()> {
        self.lifecycle.resume(interrupt)?;
        // Keep the single-reply slot reserved for the interrupted observation
        // until that precise ID and session arrive. Never use its stale data.
        // An interrupted input always disconnects in Planned::dispatch.
        if let Some((id, session)) = self.cancelled_read.take() {
            self.receive(
                id,
                session.as_deref(),
                "cancelled observation",
                Instant::now() + Duration::from_secs(5),
            )?;
        }
        Ok(())
    }

    pub(super) fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        self.checked_call(session, method, params, || Ok(()))
    }

    pub(super) fn checked_call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
        before_write: impl FnOnce() -> Result<()>,
    ) -> Result<Value> {
        self.exchange(
            session,
            method,
            params,
            before_write,
            Duration::from_secs(5),
        )
    }

    fn exchange(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
        before_write: impl FnOnce() -> Result<()>,
        budget: Duration,
    ) -> Result<Value> {
        self.serial += 1;
        let mut message = json!({"id":self.serial, "method":method, "params":params});
        if let Some(id) = session {
            message["sessionId"] = json!(id);
        }
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(0);
        let deadline = Instant::now() + budget;
        let deadline = self
            .lifecycle
            .check()?
            .map_or(deadline, |limit| limit.min(deadline));
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(!remaining.is_zero(), "Browser deadline exceeded.");
        self.writer
            .set_write_timeout(Some(remaining.min(Duration::from_secs(2))))?;
        before_write()?;
        self.writer
            .write_all(&bytes)
            .context("Browser disconnected.")?;
        self.receive(self.serial, session, method, deadline)
    }

    fn receive(
        &mut self,
        id: u64,
        session: Option<&str>,
        method: &str,
        deadline: Instant,
    ) -> Result<Value> {
        loop {
            if let Err(error) = self.lifecycle.check() {
                self.cancelled_read = Some((id, session.map(str::to_owned)));
                return Err(error);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || crate::interrupted() {
                self.lifecycle.disconnected();
                anyhow::bail!("Browser stopped responding.");
            }
            match self
                .reader
                .replies
                .recv_timeout(remaining.min(Duration::from_millis(20)))
            {
                Ok(mut reply) => {
                    // The pipe has one in-flight command. Any other reply
                    // indicates a broken request/session boundary.
                    if reply["id"] != id
                        || !reply["result"].is_object()
                        || reply["sessionId"].as_str() != session
                    {
                        self.lifecycle.disconnected();
                        anyhow::bail!(
                            "Browser rejected {method}. Check the page before continuing."
                        )
                    }
                    self.lifecycle.check()?;
                    return Ok(reply["result"].take());
                }
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => {
                    anyhow::bail!("Lost the browser connection.")
                }
            }
        }
    }
}

// Drain browser events even when approval, inference or verification is pending.
// Only replies cross the bounded channel. Losing any frame closes this path.
struct Reader {
    replies: Receiver<Value>,
    socket: Stream,
    worker: Option<JoinHandle<()>>,
}

impl Reader {
    fn start(socket: Stream, monitor: super::lifecycle::Monitor) -> Result<Self> {
        let (send, replies) = mpsc::sync_channel(1);
        let mut input = BufReader::new(socket.try_clone()?);
        let worker = thread::Builder::new()
            .name("browser-events".into())
            .spawn(move || {
                let mut bytes = Vec::new();
                loop {
                    bytes.clear();
                    if input
                        .by_ref()
                        .take(2 * 1024 * 1024)
                        .read_until(0, &mut bytes)
                        .is_err()
                        || bytes.pop() != Some(0)
                    {
                        break;
                    }
                    let Ok(frame) = serde_json::from_slice::<Value>(&bytes) else {
                        break;
                    };
                    if frame["id"].is_u64() {
                        if send.try_send(frame).is_err() {
                            break;
                        }
                    } else if frame["method"].is_string() {
                        monitor.event(&frame);
                    } else {
                        break;
                    }
                }
                monitor.disconnected();
            })?;
        Ok(Self {
            replies,
            socket,
            worker: Some(worker),
        })
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(std::net::Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let Some((child, _)) = &mut self.child else {
            return;
        };
        let _ = self
            .writer
            .set_write_timeout(Some(Duration::from_millis(100)));
        let _ = self
            .writer
            .write_all(b"{\"id\":0,\"method\":\"Browser.close\"}\0");
        let _ = self.writer.shutdown(std::net::Shutdown::Write);
        for _ in 0..40 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                // Chrome's crash reporter can finish writing its support
                // directory just after the main process exits on macOS.
                std::thread::sleep(Duration::from_millis(200));
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}
