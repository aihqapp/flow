//! One private JSONL session. AX references belong to the latest snapshot
//! in this process, so never reconnect or retry a command.
use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use std::{
    io::{ErrorKind, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::Child,
    thread,
    time::{Duration, Instant},
};

pub(crate) struct Controller {
    child: Child,
    socket: UnixStream,
    sequence: u32,
}

impl Controller {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "Specify an absolute controller path.");
        ensure!(!crate::interrupted(), "Cancelled");
        let (socket, peer) = UnixStream::pair()?;
        socket.set_nonblocking(true)?;
        let child = crate::process::command(path, Path::new("/"))
            .process_group(0)
            .stdin(OwnedFd::from(peer.try_clone()?))
            .stdout(OwnedFd::from(peer))
            .spawn()
            .context("Cannot start the native controller.")?;
        let mut controller = Self {
            child,
            socket,
            sequence: 0,
        };
        let health = controller.request(json!({"cmd":"health"}))?;
        ensure!(
            health["ax_trusted"] == true,
            "The controller needs macOS Accessibility access."
        );
        Ok(controller)
    }

    pub fn request(&mut self, mut request: Value) -> Result<Value> {
        self.sequence += 1;
        request["id"] = json!(self.sequence);
        let capture = request["cmd"] == "capture";
        let max_bytes = if capture {
            16 * 1024 * 1024
        } else {
            1024 * 1024
        };
        let mut data = serde_json::to_vec(&request)?;
        data.push(b'\n');
        // Requests are small and fixed in size. A blocked write fails closed.
        ensure!(!crate::interrupted(), "Cancelled");
        self.socket
            .write_all(&data)
            .context("Cannot contact the controller.")?;
        let start = Instant::now();
        let mut line = Vec::new();
        let mut buffer = [0; 16384];
        loop {
            ensure!(!crate::interrupted(), "Cancelled");
            ensure!(
                start.elapsed() < Duration::from_secs(4),
                "Controller timed out."
            );
            match self.socket.read(&mut buffer) {
                Ok(0) => anyhow::bail!("Controller disconnected."),
                Ok(n) => {
                    ensure!(line.len() + n <= max_bytes, "Controller reply too large.");
                    line.extend_from_slice(&buffer[..n]);
                    if buffer[..n].contains(&b'\n') {
                        break;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
        ensure!(line.last() == Some(&b'\n'), "Invalid controller framing.");
        let reply: Value =
            serde_json::from_slice(&line).map_err(|_| anyhow!("Invalid controller reply."))?;
        ensure!(!crate::interrupted(), "Cancelled");
        ensure!(reply["id"] == self.sequence, "Unexpected controller reply.");
        ensure!(
            reply["code"] != "session_unavailable",
            "Unlock your Mac and choose a visible window."
        );
        ensure!(
            reply["code"] != "accessibility_denied",
            "The controller needs macOS Accessibility access."
        );
        ensure!(
            reply["code"] != "blocked_window",
            "Privacy Shield blocked this window. Take over manually."
        );
        ensure!(
            !capture || reply["ok"] == true,
            "Window capture unavailable. Check Screen Recording access or turn off vision."
        );
        ensure!(
            reply["ok"] == true,
            "Controller request failed. Check the target and permissions."
        );
        Ok(reply)
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        // The controller never owns input across requests. Close its private
        // process group without sending global key or mouse releases.
        crate::process::terminate_group(&mut self.child);
    }
}
