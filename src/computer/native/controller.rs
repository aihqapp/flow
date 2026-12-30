//! One private JSONL session. AX references belong to the latest snapshot
//! in this process, so never reconnect or retry a command.
#[cfg(feature = "computer-plans")]
use super::interrupt::{Cleanup, Interrupt};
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
    #[cfg(feature = "computer-plans")]
    interrupt: Option<Interrupt>,
}

impl Controller {
    pub fn open(path: &Path) -> Result<Self> {
        Self::start(path, None)
    }

    #[cfg(feature = "computer-plans")]
    pub fn planned(
        path: &Path,
        interrupt: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self> {
        Self::start(path, Some(interrupt))
    }

    fn start(
        path: &Path,
        interrupt: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) -> Result<Self> {
        ensure!(path.is_absolute(), "Specify an absolute controller path.");
        ensure!(!crate::interrupted(), "Cancelled");
        let (socket, peer) = UnixStream::pair()?;
        socket.set_nonblocking(true)?;
        let mut command = crate::process::command(path, Path::new("/"));
        command
            .process_group(0)
            .stdin(OwnedFd::from(peer.try_clone()?))
            .stdout(OwnedFd::from(peer));
        #[cfg(feature = "computer-plans")]
        let (child, interrupt) = if let Some(cancel) = interrupt {
            let (child, channel) = Interrupt::spawn(&mut command, cancel)?;
            (child, Some(channel))
        } else {
            (
                command
                    .spawn()
                    .context("Cannot start the native controller.")?,
                None,
            )
        };
        #[cfg(not(feature = "computer-plans"))]
        let child = {
            ensure!(interrupt.is_none(), "Controller protocol unavailable.");
            command
                .spawn()
                .context("Cannot start the native controller.")?
        };
        drop(command);
        let mut controller = Self {
            child,
            socket,
            sequence: 0,
            #[cfg(feature = "computer-plans")]
            interrupt,
        };
        let health = controller.request(json!({"cmd":"health"}))?;
        ensure!(
            health["ax_trusted"] == true,
            "The controller needs macOS Accessibility access."
        );
        #[cfg(feature = "computer-plans")]
        if controller.interrupt.is_some() {
            ensure!(
                health["protocol"] == 2 && health["interrupt"] == true,
                "The controller cannot run interruptible plans."
            );
        }
        Ok(controller)
    }

    pub fn request(&mut self, request: Value) -> Result<Value> {
        self.request_until(request, Instant::now() + Duration::from_secs(4))
    }

    pub fn request_until(&mut self, mut request: Value, deadline: Instant) -> Result<Value> {
        let budget = Duration::from_secs(4);
        #[cfg(feature = "computer-plans")]
        let budget = if request["cmd"] == "prepare_visual" {
            crate::visual::PREPARATION
        } else {
            budget
        };
        let deadline = deadline.min(Instant::now() + budget);
        ensure!(Instant::now() < deadline, "Controller deadline expired.");
        self.sequence = self
            .sequence
            .checked_add(1)
            .context("Too many controller requests.")?;
        #[cfg(feature = "computer-plans")]
        if let Some(channel) = &self.interrupt {
            ensure!(!channel.revoked(), "Task cancelled.");
            request["protocol"] = json!(2);
            if request["cmd"] == "act" {
                ensure!(channel.arm(self.sequence.into()), "Task cancelled.");
                request["deadline_ns"] = json!(super::planned::monotonic_deadline(deadline)?);
            }
        }
        request["id"] = json!(self.sequence);
        let capture = request["cmd"] == "capture" || request["cmd"] == "planner_image";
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

        let mut line = Vec::new();
        let mut buffer = [0; 16384];
        loop {
            ensure!(!crate::interrupted(), "Cancelled");
            #[cfg(feature = "computer-plans")]
            if let Some(channel) = &mut self.interrupt
                && (channel.revoked() || Instant::now() >= deadline)
            {
                ensure!(
                    channel.close() != Cleanup::Unconfirmed,
                    "Action unconfirmed. Check for a held input or partial effect."
                );
                anyhow::bail!("Task interrupted. Check for a partial effect.");
            }
            ensure!(Instant::now() < deadline, "Controller timed out.");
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
                    #[cfg(feature = "computer-plans")]
                    if self.interrupt.is_some() {
                        use std::os::fd::AsRawFd;
                        let mut fd = libc::pollfd {
                            fd: self.socket.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        };
                        // SAFETY: fd points to a single live pollfd for this call.
                        let status = unsafe { libc::poll(&mut fd, 1, 5) };
                        if status < 0
                            && std::io::Error::last_os_error().kind() != ErrorKind::Interrupted
                        {
                            anyhow::bail!("Controller connection lost.");
                        }
                        continue;
                    }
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
            reply["code"] != "scope_changed",
            "The active app or window may have changed. Flow stopped sending input. Earlier actions may have taken effect. Check the result and reselect the window."
        );
        ensure!(
            !capture || reply["ok"] == true,
            "Window capture unavailable. Check Screen Recording access or turn off vision."
        );
        if reply["ok"] != true {
            return Err(anyhow!(controller_blocker(reply["code"].as_str())));
        }
        #[cfg(feature = "computer-plans")]
        if let Some(channel) = &self.interrupt {
            channel.completed();
            ensure!(
                !channel.revoked(),
                "Interrupted. Check for a partial effect."
            );
        }
        Ok(reply)
    }
}

// Never echo an untrusted helper response. Missing permissions have their
// own checks above and should not be suggested for unrelated AX failures.
fn controller_blocker(code: Option<&str>) -> &'static str {
    match code.unwrap_or_default() {
        "no_matching_ax_window" => {
            "I couldn't match the visible window to its Accessibility frame."
        }
        "no_window" | "window_unavailable" => "The requested window is no longer visible.",
        "ambiguous_window" => "I couldn't identify one unambiguous, unobstructed window.",
        "target_changed" | "element_changed" | "window_changed" | "focus_changed" => {
            "The window or control changed. Check the current app before continuing."
        }
        "observer_failed" | "observer_unavailable" | "observer_lost" => {
            "I couldn't track changes to this window reliably."
        }
        "window_not_resizable" => "This window doesn't expose a usable resize control.",
        "ambiguous_display" | "display_unavailable" => {
            "I couldn't determine which screen this window should fill."
        }
        "incomplete_outline" | "protected_or_incomplete" | "incomplete_editor" => {
            "The window contains protected or unreadable controls."
        }
        "ax_read_failed" | "invalid_attribute" | "unknown_description" | "unknown_subrole" => {
            "The app didn't provide a required Accessibility attribute."
        }
        "unknown_effect" | "unsupported_operation" => {
            "This control doesn't support that operation."
        }
        "obscured_surface" | "no_hit" | "no_system_hit" => {
            "I couldn't verify the control is visible and unobstructed."
        }
        _ => "I couldn't verify the requested operation in this window.",
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        // Give the input owner a bounded chance to release held events.
        #[cfg(feature = "computer-plans")]
        if let Some(mut channel) = self.interrupt.take() {
            channel.close();
        }
        crate::process::terminate_group(&mut self.child);
    }
}
