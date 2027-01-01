//! The listener can only revoke. The worker owns all held inputs.
//! A matching release is issued only by that worker.
#[cfg(windows)]
use crate::local_pipe::Endpoint as UnixStream;
#[cfg(unix)]
use std::os::{fd::FromRawFd, unix::net::UnixStream};
use std::{
    io::{self, Read, Write},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

#[derive(Default)]
struct State {
    revoked: AtomicBool,
    // Held across one dispatch. The listener revokes *before* waiting
    // for the worker's release receipt.
    last: Mutex<(u64, u8)>,
}

pub struct Listener(Arc<State>);

impl Listener {
    #[cfg(unix)]
    pub fn inherited(fd: i32) -> io::Result<Self> {
        if fd <= 2 {
            return Err(io::Error::other("Invalid revocation descriptor"));
        }
        // SAFETY: duplicate first so we never assume ownership of an
        // arbitrary descriptor. Only an inherited Unix stream is accepted.
        let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fcntl returned a new owned descriptor.
        let stream = unsafe { UnixStream::from_raw_fd(copy) };
        stream.peer_addr()?;
        Self::open(stream)
    }

    pub fn open(mut socket: UnixStream) -> io::Result<Self> {
        let state = Arc::new(State::default());
        let reader = state.clone();
        thread::Builder::new()
            .name("interrupt-reader".into())
            .spawn(move || {
                let mut id = [0u8; 8];
                // Any byte, error or EOF revokes all pending work immediately.
                let first = socket.read_exact(&mut id[..1]).is_ok();
                reader.revoked.store(true, Ordering::Release);
                if !first || socket.read_exact(&mut id[1..]).is_err() {
                    return;
                }
                let request = u64::from_be_bytes(id);
                let Ok(last) = reader.last.lock() else { return };
                let mut response = [0u8; 9];
                response[..8].copy_from_slice(&id);
                response[8] = match last.0.cmp(&request) {
                    std::cmp::Ordering::Less => 0,
                    std::cmp::Ordering::Equal => last.1,
                    std::cmp::Ordering::Greater => 3,
                };
                let _ = socket.write_all(&response);
            })?;
        Ok(Self(state))
    }

    pub fn begin(&self, id: u64, deadline: Instant) -> Result<Dispatch<'_>, &'static str> {
        let mut last = self.0.last.lock().map_err(|_| "uncertain_dispatch")?;
        if id <= last.0 || self.0.revoked.load(Ordering::Acquire) || deadline <= Instant::now() {
            return Err("stale_permit");
        }
        *last = (id, 0);
        Ok(Dispatch {
            last,
            revoked: &self.0.revoked,
            deadline,
            start_by: deadline,
        })
    }
}

pub struct Dispatch<'a> {
    last: MutexGuard<'a, (u64, u8)>,
    revoked: &'a AtomicBool,
    deadline: Instant,
    start_by: Instant,
}

impl<'a> Dispatch<'a> {
    pub fn clip(&mut self, deadline: Instant) {
        // Evidence must be fresh when input starts. Once down, use the
        // original permit deadline and continue checking scope and Stop on
        // every segment, avoiding a predictable mid-gesture frame timeout.
        self.start_by = self.start_by.min(deadline);
    }
    pub fn revocation(&self) -> &'a AtomicBool {
        self.revoked
    }

    pub fn check(&self) -> Result<(), &'static str> {
        let limit = if self.last.1 == 0 {
            self.start_by
        } else {
            self.deadline
        };
        if self.revocation().load(Ordering::Acquire) || Instant::now() >= limit {
            Err("revoked")
        } else {
            Ok(())
        }
    }

    pub fn started(&mut self) {
        self.last.1 = 3;
    }

    pub fn released(&mut self, partial: bool) {
        self.last.1 = if partial { 2 } else { 1 };
    }
}

// A held gesture always has exactly one release through its original
// binding, including early return after an interruption. Each motion
// carries an index so a release never jumps to an unvisited endpoint.
pub fn gesture(
    permit: &mut Dispatch<'_>,
    segments: usize,
    mut validate: impl FnMut(usize) -> Result<(), &'static str>,
    mut post: impl FnMut(usize, bool) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    validate(0)?;
    permit.check()?;
    permit.started();
    post(0, false)?;
    let mut position = 0;
    let normal = (|| {
        for i in 1..=segments {
            permit.check()?;
            validate(i)?;
            permit.check()?;
            post(i, false)?;
            position = i;
        }
        validate(position)?;
        permit.check()
    })();
    post(position, true)?;
    permit.released(normal.is_err());
    normal
}
