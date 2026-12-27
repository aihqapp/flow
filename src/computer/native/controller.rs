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

pub(super) struct Controller {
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
                    ensure!(line.len() + n <= 1024 * 1024, "Controller reply too large.");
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
            reply["code"] != "accessibility_denied",
            "The controller needs macOS Accessibility access."
        );
        ensure!(reply["ok"] == true, "Controller request failed.");
        Ok(reply)
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        // This AX-only session never holds keys/buttons. The daemon's quit,
        // EOF and signal handlers would post global release events instead.
        crate::process::terminate_group(&mut self.child);
    }
}
