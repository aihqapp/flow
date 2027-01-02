//! Chromium on Windows accepts an explicit pair of inherited pipe handles.
//! The browser starts in a kill-on-close job with only these two handles.
use super::*;
use std::{
    io::{self, PipeReader, PipeWriter},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    System::{JobObjects::TerminateJobObject, Pipes::*, Threading::*},
};

pub(in crate::computer::browser) struct Stream {
    input: PipeReader,
    output: PipeWriter,
    stop: Arc<AtomicBool>,
    timeout: Duration,
}

impl Stream {
    pub(in crate::computer::browser) fn pair() -> io::Result<(Self, Self)> {
        let (a, b) = io::pipe()?;
        let (c, d) = io::pipe()?;
        let stop = Arc::new(AtomicBool::new(false));
        let make = |input, output| Self {
            input,
            output,
            stop: stop.clone(),
            timeout: Duration::from_secs(2),
        };
        Ok((make(a, d), make(c, b)))
    }
    pub(in crate::computer::browser) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            input: self.input.try_clone()?,
            output: self.output.try_clone()?,
            stop: self.stop.clone(),
            timeout: self.timeout,
        })
    }
    pub(in crate::computer::browser) fn shutdown(&self, how: std::net::Shutdown) -> io::Result<()> {
        if how == std::net::Shutdown::Both {
            self.stop.store(true, Ordering::Release);
        }
        Ok(())
    }
    pub(super) fn set_write_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        // SAFETY: mode is applied only to Flow's end. The browser expects
        // blocking I/O. A full pipe must not prevent cancellation indefinitely.
        if unsafe {
            SetNamedPipeHandleState(self.output.as_raw_handle(), &PIPE_NOWAIT, null(), null())
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        self.timeout = timeout.unwrap_or(Duration::from_secs(2));
        Ok(())
    }
}
impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while !self.stop.load(Ordering::Acquire) {
            let mut available = 0;
            // SAFETY: only the event worker consumes the pipe, so a reported
            // byte stays readable. No other thread must be joined to stop it.
            if unsafe {
                PeekNamedPipe(
                    self.input.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut available,
                    null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if available > 0 {
                return self.input.read(buf);
            }
            thread::sleep(Duration::from_millis(2));
        }
        Ok(0)
    }
}
impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let deadline = Instant::now() + self.timeout;
        loop {
            // A nonblocking WriteFile larger than the pipe quota can report
            // zero indefinitely even when the reader has drained it.
            match self.output.write(&buf[..buf.len().min(2048)]) {
                Ok(0) if !buf.is_empty() => {}
                Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => {}
                result => return result,
            }
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Child {
    process: OwnedHandle,
    job: OwnedHandle,
}

impl Child {
    fn wait_for(&self, timeout: u32) -> io::Result<Option<()>> {
        // SAFETY: process stays live through the wait.
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), timeout) } {
            WAIT_OBJECT_0 => Ok(Some(())),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(io::Error::last_os_error()),
        }
    }
    pub(super) fn try_wait(&self) -> io::Result<Option<()>> {
        self.wait_for(0)
    }
    pub(super) fn wait(&self) -> io::Result<Option<()>> {
        self.wait_for(1000)
    }
    pub(super) fn kill(&self) -> io::Result<()> {
        // SAFETY: the job only contains this browser tree.
        if unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

pub(super) fn open(headless: bool) -> Result<Pipe> {
    use windows_sys::Win32::UI::Shell::{
        CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86, SHGetFolderPathW,
    };
    let executable = [CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86]
        .into_iter()
        .filter_map(|folder| {
            let mut buf = [0u16; MAX_PATH as usize];
            // SAFETY: SHGetFolderPathW takes a writable MAX_PATH array.
            if unsafe { SHGetFolderPathW(null_mut(), folder as _, null_mut(), 0, buf.as_mut_ptr()) }
                != 0
            {
                return None;
            }
            let end = buf.iter().position(|x| *x == 0)?;
            Some(std::path::PathBuf::from(
                String::from_utf16(&buf[..end]).ok()?,
            ))
        })
        .filter(|p| p.is_absolute())
        .flat_map(|root| {
            [
                "Google/Chrome/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
                "BraveSoftware/Brave-Browser/Application/brave.exe",
            ]
            .map(|path| root.join(path))
        })
        .find(|p| p.is_file())
        .context("Install Chrome, Edge or Brave in Program Files to use browser tasks.")?;
    let profile = tempfile::Builder::new().prefix("flow-browser-").tempdir()?;
    crate::private_fs::protect(profile.path())?;
    let home = profile
        .path()
        .to_str()
        .context("Unsupported profile path.")?;
    let executable = executable.to_str().context("Unsupported browser path.")?;
    ensure!(
        !home.contains('"') && !executable.contains('"') && profile.path().is_absolute(),
        "Invalid browser or profile path"
    );
    let (client, browser) = Stream::pair()?;
    let mut pipe = Pipe::connect(client.try_clone()?, client)?;
    let job = crate::process::new_job()?;
    let handles = [
        browser.input.as_raw_handle(),
        browser.output.as_raw_handle(),
    ];
    let jobs = [job.as_raw_handle()];
    let mode = if headless { "--headless=new" } else { "" };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut cmd = wide(&format!(
        r#""{executable}" "--user-data-dir={home}\Profile" --remote-debugging-io-pipes={},{} {mode} {}"#,
        handles[0] as usize,
        handles[1] as usize,
        FLAGS.join(" ")
    ));
    let system = std::env::var("SystemRoot")?;
    let mut env = wide(&format!("SystemRoot={system}\0TEMP={home}\0TMP={home}\0"));
    // SAFETY: both attribute arrays, the aligned list backing storage,
    // executable, environment and mutable command line outlive CreateProcess.
    // The child endpoint is dropped immediately after spawn, even on failure.
    let process = unsafe {
        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
        ensure!(size != 0, "Cannot size browser process attributes");
        let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = storage.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 2, 0, &mut size) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        struct List(LPPROC_THREAD_ATTRIBUTE_LIST);
        impl Drop for List {
            fn drop(&mut self) {
                unsafe { DeleteProcThreadAttributeList(self.0) }
            }
        }
        let _guard = List(list);
        for (key, values) in [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs[..]),
        ] {
            if UpdateProcThreadAttribute(
                list,
                0,
                key as _,
                values.as_ptr().cast(),
                size_of_val(values),
                null_mut(),
                null(),
            ) == 0
            {
                return Err(io::Error::last_os_error().into());
            }
        }
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of_val(&startup) as _;
        startup.lpAttributeList = list;
        let mut info = PROCESS_INFORMATION::default();
        for h in handles {
            if SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(io::Error::last_os_error().into());
            }
        }
        if CreateProcessW(
            wide(executable).as_ptr(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            env.as_mut_ptr().cast(),
            wide(home).as_ptr(),
            &startup.StartupInfo,
            &mut info,
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        drop(browser);
        CloseHandle(info.hThread);
        OwnedHandle::from_raw_handle(info.hProcess)
    };
    pipe.child = Some((Child { process, job }, profile));
    startup(pipe)
}

// Process creation returns before a cold Chromium has initialized DevTools.
// Establish readiness on the two private handles before issuing any policy,
// page or session commands. No reconnect or replay on a failed exchange.
fn startup(mut pipe: Pipe) -> Result<Pipe> {
    let version = pipe
        .exchange(
            None,
            "Browser.getVersion",
            json!({}),
            || Ok(()),
            Duration::from_secs(15),
        )
        .context("Temporary browser did not complete startup.")?;
    ensure!(
        version["protocolVersion"]
            .as_str()
            .is_some_and(|v| !v.is_empty()),
        "Missing browser protocol version."
    );
    pipe.handshake()
}

#[test]
fn startup_refuses_a_missing_protocol_without_continuing() -> Result<()> {
    let (client, mut peer) = Stream::pair()?;
    let pipe = Pipe::connect(client.try_clone()?, client)?;
    peer.write_all(b"{\"id\":1,\"result\":{}}\0")?;
    let error = startup(pipe).err().context("Accepted incomplete reply")?;
    assert_eq!(error.to_string(), "Missing browser protocol version.");
    Ok(())
}

#[test]
fn cold_start_is_separate_from_download_policy() -> Result<()> {
    let (client, mut peer) = Stream::pair()?;
    let pipe = Pipe::connect(client.try_clone()?, client)?;
    let worker = thread::spawn(move || -> Result<Stream> {
        let mut reader = BufReader::new(peer.try_clone()?);
        for (id, method) in [
            (1, "Browser.getVersion"),
            (2, "Browser.setDownloadBehavior"),
        ] {
            let mut frame = Vec::new();
            reader.read_until(0, &mut frame)?;
            ensure!(frame.pop() == Some(0));
            let message: Value = serde_json::from_slice(&frame)?;
            ensure!(message["method"] == method && message["id"] == id);
            let result = if id == 1 {
                thread::sleep(Duration::from_millis(5250));
                json!({"protocolVersion":"1.3"})
            } else {
                ensure!(message["params"]["behavior"] == "deny");
                json!({})
            };
            write!(peer, "{}\0", json!({"id":id,"result":result}))?;
        }
        // A real browser stays connected after acknowledging the policy.
        // Closing now races the reader's disconnect signal against the reply.
        Ok(peer)
    });
    let result = startup(pipe);
    let _peer = worker.join().unwrap()?;
    result?;
    Ok(())
}

#[test]
#[ignore = "opens a real installed Chromium browser with a disposable profile"]
fn isolated_browser_handshake() -> Result<()> {
    let mut pipe = open(true)?;
    let profile = pipe.child.as_ref().unwrap().1.path().to_owned();
    let result = pipe.call(None, "Browser.getVersion", json!({}))?;
    ensure!(result["protocolVersion"].is_string(), "Missing CDP version");
    drop(pipe);
    ensure!(!profile.exists(), "Browser profile was not removed");
    Ok(())
}

#[test]
fn stalled_browser_cannot_block_forever() -> Result<()> {
    let (mut writer, _idle_peer) = Stream::pair()?;
    writer.set_write_timeout(Some(Duration::from_millis(50)))?;
    let error = writer.write_all(&vec![0; 1024 * 1024]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    Ok(())
}
