//! Local duplex endpoints. Connect both ends before passing the client as stdio.
use std::{
    cell::Cell,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::Pipes::*};

pub struct Endpoint {
    file: File,
    timeout: Cell<Option<Duration>>,
}
impl Endpoint {
    pub fn pair() -> io::Result<(Self, Self)> {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| io::Error::other("Pipe entropy unavailable"))?;
        let name = format!(r"\\.\pipe\flow-{:032x}", u128::from_le_bytes(random));
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        // SAFETY: terminated name, synchronous byte stream with no inherited handles.
        let raw = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_REJECT_REMOTE_CLIENTS | PIPE_NOWAIT,
                1,
                131072,
                131072,
                0,
                ptr::null(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: newly created handle owned by this File.
        let server = unsafe { File::from_raw_handle(raw) };
        let client = OpenOptions::new().read(true).write(true).open(name)?;
        let mut pid = 0;
        // SAFETY: both handles still live. A competing connection must fail closed.
        if unsafe { GetNamedPipeClientProcessId(raw, &mut pid) } == 0 || pid != std::process::id() {
            return Err(io::Error::other("Unexpected pipe client"));
        }
        Ok((Self::new(server), Self::new(client)))
    }

    fn new(file: File) -> Self {
        Self {
            file,
            timeout: Cell::new(None),
        }
    }
    pub fn stderr() -> io::Result<Self> {
        let handle = std::io::stderr().as_handle().try_clone_to_owned()?;
        let file = File::from(handle);
        let mut flags = 0;
        // SAFETY: require a pipe, never a console or file.
        if unsafe {
            GetNamedPipeInfo(
                file.as_raw_handle(),
                &mut flags,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::other("Missing interrupt pipe"));
        }
        // DuplicateHandle shares a synchronous file object. Blocking inside
        // ReadFile would also block the teardown receipt on its duplicate.
        let endpoint = Self::new(file);
        endpoint.set_read_timeout(Some(Duration::MAX))?;
        Ok(endpoint)
    }
    pub fn set_read_timeout(&self, d: Option<Duration>) -> io::Result<()> {
        if d == Some(Duration::ZERO) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.timeout.set(d);
        Ok(())
    }
    pub fn nonblocking(&self) {
        self.timeout.set(Some(Duration::ZERO));
    }
    pub fn duplicate(&self) -> io::Result<OwnedHandle> {
        Ok(self.file.try_clone()?.into())
    }
}
impl From<Endpoint> for OwnedHandle {
    fn from(socket: Endpoint) -> Self {
        socket.file.into()
    }
}
impl Read for Endpoint {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = Instant::now();
        while let Some(limit) = self.timeout.get() {
            let mut count = 0;
            // SAFETY: sole reader, live handle and one writable byte count.
            if unsafe {
                PeekNamedPipe(
                    self.file.as_raw_handle(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut count,
                    ptr::null_mut(),
                )
            } == 0
            {
                let e = io::Error::last_os_error();
                if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                    return Ok(0);
                }
                return Err(e);
            }
            if count > 0 || buf.is_empty() {
                break;
            }
            if limit.is_zero() {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            if start.elapsed() >= limit {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(1))
        }
        self.file.read(buf)
    }
}
impl Write for Endpoint {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
