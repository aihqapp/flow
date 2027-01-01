//! One private, one-shot cancellation socket per controller. No messages
//! on this channel can authorize input. IDs are local to this child.
#[cfg(windows)]
use crate::local_pipe::Endpoint as UnixStream;
#[cfg(unix)]
use std::os::{
    fd::AsRawFd,
    unix::{net::UnixStream, process::CommandExt},
};
use std::{
    io::{self, Read, Write},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const GRACE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cleanup {
    NeverStarted,
    Released { partial: bool },
    Unconfirmed,
}

pub struct Interrupt {
    active: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    watcher: Option<JoinHandle<Cleanup>>,
}

impl Interrupt {
    pub fn spawn<C>(
        command: &mut Command,
        cancel: Arc<AtomicBool>,
        spawn: impl FnOnce(&mut Command) -> io::Result<C>,
    ) -> io::Result<(C, Self)> {
        let (socket, peer) = UnixStream::pair()?;
        let interrupt = Self::watch(socket, cancel)?;
        #[cfg(unix)]
        {
            let fd = peer.as_raw_fd();
            if fd <= 2 {
                return Err(io::Error::other("Missing standard streams"));
            }
            command.arg("--interrupt-fd").arg(fd.to_string());
            // SAFETY: peer lives through spawn. Only the new child clears its
            // copy's close-on-exec bit. fcntl is async-signal-safe.
            unsafe {
                command.pre_exec(move || {
                    if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        #[cfg(windows)]
        command.stderr(peer.duplicate()?);
        let child = spawn(command)?;
        drop(peer);
        Ok((child, interrupt))
    }

    pub fn watch(socket: UnixStream, cancel: Arc<AtomicBool>) -> io::Result<Self> {
        #[cfg(unix)]
        socket.set_write_timeout(Some(Duration::from_millis(1)))?;
        let active = Arc::new(AtomicU64::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (exit, revoked, request) = (shutdown.clone(), cancel.clone(), active.clone());
        let watcher = thread::Builder::new()
            .name("controller-stop".into())
            .spawn(move || {
                while !exit.load(Ordering::Acquire) && !revoked.load(Ordering::Acquire) {
                    if request.load(Ordering::Acquire) == 0 {
                        // No active dispatch while waiting for a human or planner.
                        thread::park();
                    } else {
                        thread::park_timeout(Duration::from_millis(1));
                    }
                }
                let id = request.load(Ordering::Acquire);
                if id == 0 {
                    return Cleanup::NeverStarted;
                }
                revoke(socket, id).unwrap_or(Cleanup::Unconfirmed)
            })?;
        Ok(Self {
            active,
            cancel,
            shutdown,
            watcher: Some(watcher),
        })
    }

    pub fn revoked(&self) -> bool {
        self.cancel.load(Ordering::Acquire) || self.shutdown.load(Ordering::Acquire)
    }

    pub fn arm(&self, request: u64) -> bool {
        self.active.store(request, Ordering::Release);
        if let Some(watcher) = &self.watcher {
            watcher.thread().unpark();
        }
        !self.revoked()
    }

    pub fn completed(&self) {
        self.active.store(0, Ordering::Release);
    }

    pub fn close(&mut self) -> Cleanup {
        self.shutdown.store(true, Ordering::Release);
        let Some(handle) = self.watcher.take() else {
            return Cleanup::Unconfirmed;
        };
        handle.thread().unpark();
        handle.join().unwrap_or(Cleanup::Unconfirmed)
    }
}

impl Drop for Interrupt {
    fn drop(&mut self) {
        if self.watcher.is_some() {
            self.close();
        }
    }
}

fn revoke(mut socket: UnixStream, request: u64) -> io::Result<Cleanup> {
    let deadline = Instant::now() + GRACE;
    socket.write_all(&request.to_be_bytes())?;
    let mut response = [0; 9];
    let mut received = 0;
    while received < response.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(Cleanup::Unconfirmed);
        }
        socket.set_read_timeout(Some(remaining))?;
        let count = socket.read(&mut response[received..])?;
        if count == 0 {
            return Ok(Cleanup::Unconfirmed);
        }
        received += count;
    }
    if response[..8] != request.to_be_bytes() {
        return Ok(Cleanup::Unconfirmed);
    }
    Ok(match response[8] {
        0 => Cleanup::NeverStarted,
        1 => Cleanup::Released { partial: false },
        2 => Cleanup::Released { partial: true },
        _ => Cleanup::Unconfirmed,
    })
}
