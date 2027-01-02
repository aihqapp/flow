use anyhow::{Context, Result, ensure};
#[cfg(unix)]
use std::os::{
    fd::OwnedFd,
    unix::{net::UnixStream, process::CommandExt},
};
use std::{
    env,
    fs::File,
    io::{ErrorKind, Read},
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

fn git_environment(key: &std::ffi::OsStr) -> bool {
    let bytes = key.as_encoded_bytes();
    #[cfg(windows)]
    return bytes
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"GIT_"));
    #[cfg(unix)]
    bytes.starts_with(b"GIT_")
}

pub(crate) fn command(program: &Path, directory: &Path) -> Command {
    let mut cmd = Command::new(program);
    for (key, _) in env::vars_os() {
        if git_environment(&key) {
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
    #[cfg(windows)]
    let (mut reader, writer) = std::io::pipe()?;
    #[cfg(windows)]
    command.stdout(writer).stderr(Stdio::null());
    #[cfg(unix)]
    let (mut reader, writer) = UnixStream::pair()?;
    #[cfg(unix)]
    reader.set_nonblocking(true)?;
    #[cfg(unix)]
    command.stdout(OwnedFd::from(writer)).stderr(Stdio::null());
    let mut output = Vec::new();
    let mut buffer = [0; 16384];
    // Windows initially creates a suspended child for job assignment. Start
    // both idle and absolute clocks when the child can actually run.
    let mut progress = None;
    supervise(command, ceiling, name, || {
        let last_progress = progress.get_or_insert_with(Instant::now);
        check()?;
        // Drain queued progress before testing inactivity. Bound each batch
        // so a noisy writer cannot postpone cancellation or either deadline.
        let mut eof = false;
        for _ in 0..16 {
            #[cfg(windows)]
            let read = windows::poll_read(&mut reader, &mut buffer);
            #[cfg(unix)]
            let read = reader.read(&mut buffer);
            match read {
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
                        *last_progress = Instant::now();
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
    let mut child = spawn_group(&mut command).with_context(|| format!("Cannot start {name}"))?;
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

#[cfg(unix)]
pub(crate) type GroupChild = Child;

#[cfg(unix)]
pub(crate) fn spawn_group(command: &mut Command) -> std::io::Result<GroupChild> {
    command.process_group(0).spawn()
}

#[cfg(windows)]
pub(crate) use windows::{GroupChild, new_job, parent_id, spawn_group, terminate_group};

#[cfg(windows)]
pub(crate) mod windows {
    use super::*;
    use std::{
        io,
        os::windows::{
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::CommandExt,
        },
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_BROKEN_PIPE, INVALID_HANDLE_VALUE},
        System::{Diagnostics::ToolHelp::*, JobObjects::*, Pipes::PeekNamedPipe, Threading::*},
    };

    pub(crate) struct GroupChild {
        child: Child,
        job: OwnedHandle,
    }

    impl std::ops::Deref for GroupChild {
        type Target = Child;
        fn deref(&self) -> &Child {
            &self.child
        }
    }

    impl std::ops::DerefMut for GroupChild {
        fn deref_mut(&mut self) -> &mut Child {
            &mut self.child
        }
    }

    pub(crate) fn new_job() -> io::Result<OwnedHandle> {
        // SAFETY: unnamed, non-inheritable job, transferred once to OwnedHandle.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }

    fn snapshot(kind: u32) -> io::Result<OwnedHandle> {
        // SAFETY: snapshot returns a newly owned handle or INVALID_HANDLE_VALUE.
        unsafe {
            let h = CreateToolhelp32Snapshot(kind, 0);
            if h == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(OwnedHandle::from_raw_handle(h))
        }
    }

    pub(crate) fn parent_id() -> io::Result<u32> {
        let list = snapshot(TH32CS_SNAPPROCESS)?;
        let mut row = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: sized entry and live snapshot for the entire enumeration.
        unsafe {
            let mut found = Process32FirstW(list.as_raw_handle(), &mut row);
            while found != 0 {
                if row.th32ProcessID == std::process::id() {
                    return Ok(row.th32ParentProcessID);
                }
                found = Process32NextW(list.as_raw_handle(), &mut row);
            }
        }
        Err(io::Error::last_os_error())
    }

    // Stable std exposes a process handle but no primary thread handle.
    // Resolve the suspended thread and recheck ownership after opening it.
    fn resume(child: &Child) -> io::Result<()> {
        use windows_sys::Win32::System::Diagnostics::ProcessSnapshotting::*;
        let mut snap = std::ptr::null_mut();
        let mut marker = std::ptr::null_mut();
        let mut row = PSS_THREAD_ENTRY::default();
        // SAFETY: read only the suspended child's thread list. Both snapshot
        // and marker belong to the caller and are freed before any early return.
        unsafe {
            let code = PssCaptureSnapshot(child.as_raw_handle(), PSS_CAPTURE_THREADS, 0, &mut snap);
            if code != 0 {
                return Err(io::Error::from_raw_os_error(code as i32));
            }
            let mut code = PssWalkMarkerCreate(std::ptr::null(), &mut marker);
            if code == 0 {
                code = PssWalkSnapshot(
                    snap,
                    PSS_WALK_THREADS,
                    marker,
                    (&mut row as *mut PSS_THREAD_ENTRY).cast(),
                    size_of_val(&row) as u32,
                );
                PssWalkMarkerFree(marker);
            }
            PssFreeSnapshot(GetCurrentProcess(), snap);
            if code != 0 {
                return Err(io::Error::from_raw_os_error(code as i32));
            }
            let h = OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                0,
                row.ThreadId,
            );
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let h = OwnedHandle::from_raw_handle(h);
            if GetProcessIdOfThread(h.as_raw_handle()) != child.id()
                || ResumeThread(h.as_raw_handle()) != 1
            {
                return Err(io::Error::other("Cannot resume contained child"));
            }
        }
        Ok(())
    }

    pub(crate) fn spawn_group(command: &mut Command) -> io::Result<GroupChild> {
        let job = new_job()?;
        // Do not let the process create uncontained descendants before assignment.
        let mut child = command
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .spawn()?;
        // SAFETY: both handles are owned here until assignment completes.
        let result =
            if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0
            {
                Err(io::Error::last_os_error())
            } else {
                resume(&child)
            };
        if let Err(err) = result {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        Ok(GroupChild { child, job })
    }

    pub(crate) fn terminate_group(group: &mut GroupChild) {
        // SAFETY: this job is private to this child tree.
        unsafe { TerminateJobObject(group.job.as_raw_handle(), 1) };
        let _ = group.child.kill();
        let _ = group.child.wait();
    }

    pub(crate) fn poll_read(reader: &mut io::PipeReader, buf: &mut [u8]) -> io::Result<usize> {
        let mut available = 0;
        // SAFETY: sole reader, so bytes peeked cannot be consumed by another thread.
        if unsafe {
            PeekNamedPipe(
                reader.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        } == 0
        {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                return Ok(0);
            }
            return Err(err);
        }
        if available == 0 {
            return Err(ErrorKind::WouldBlock.into());
        }
        let n = buf.len().min(available as usize);
        reader.read(&mut buf[..n])
    }
}

/// Terminate a child started with process_group(0) and all of its helpers.
/// Call before reaping the group leader or closing its IPC handles.
#[cfg(unix)]
pub(crate) fn terminate_group(child: &mut Child) {
    // SAFETY: the child is still owned and unreaped, so its PID is
    // reserved. Its isolated group has the same ID as its PID.
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    let _ = child.kill();
    let _ = child.wait();
}

// Reserve the synthetic process workload for the subsecond pipe tests
// and the seven-controller scenario with a single shared deadline.
#[cfg(all(test, windows))]
static FIXTURE_TIMING: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(all(test, windows))]
pub(crate) fn exclusive_fixture_slot() -> impl Drop {
    FIXTURE_TIMING.write().unwrap_or_else(|e| e.into_inner())
}

// On high-core Windows hosts dozens of freshly written test executables
// competing for startup can exceed even the shortest pipe idle deadline.
// Bound only external fixture workloads before the test starts its clock.
// Keep launches, deadlines and concurrent interactions inside each case.
#[cfg(all(test, windows))]
pub(crate) fn fixture_slot() -> impl Drop {
    use std::sync::{Condvar, Mutex};
    static FREE: Mutex<usize> = Mutex::new(3);
    static READY: Condvar = Condvar::new();
    struct Slot {
        _timing: std::sync::RwLockReadGuard<'static, ()>,
    }
    impl Drop for Slot {
        fn drop(&mut self) {
            *FREE.lock().unwrap() += 1;
            READY.notify_one();
        }
    }
    let mut slots = READY
        .wait_while(FREE.lock().unwrap(), |count| *count == 0)
        .unwrap();
    *slots -= 1;
    drop(slots);
    Slot {
        _timing: FIXTURE_TIMING.read().unwrap_or_else(|e| e.into_inner()),
    }
}

#[cfg(test)]
pub(crate) fn test_shell() -> Command {
    #[cfg(unix)]
    let shell = Command::new("/bin/sh");
    #[cfg(windows)]
    let mut shell =
        Command::new(Path::new(&env::var_os("ProgramFiles").unwrap()).join("Git/usr/bin/bash.exe"));
    #[cfg(windows)]
    shell.env("PATH", "/usr/bin:/bin");
    shell
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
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
    fn checkout_overrides_follow_platform_environment_casing() {
        assert!(git_environment("GIT_WORK_TREE".as_ref()));
        assert_eq!(git_environment("Git_Dir".as_ref()), cfg!(windows));
        assert!(!git_environment("GITHUB_ACTIONS".as_ref()));
        assert!(!git_environment("GIT".as_ref()));
    }

    // External sleep commands add process creation to every measured
    // interval. Build and warm up a single native writer before starting
    // the clock on every platform, retaining real OS pipes and descendants.
    fn native_fixture(mode: &str) -> (tempfile::TempDir, Command) {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir
            .path()
            .join(format!("fixture{}", env::consts::EXE_SUFFIX));
        assert!(
            Command::new("rustc")
                .arg("--edition=2024")
                .arg("tests/fixtures/process_child.rs")
                .arg("-o")
                .arg(&bin)
                .status()
                .unwrap()
                .success()
        );
        // Keep first-run executable scanning outside the timing measurement.
        let mut probe = Command::new(&bin);
        probe.arg("probe");
        assert_eq!(
            capture(probe, Duration::from_secs(3), "probe", 5).unwrap(),
            ""
        );
        // A direct probe does not warm the descendant launch. Exercise
        // the exact inherited pipe path before measuring either deadline.
        #[cfg(windows)]
        if mode == "inherit" {
            let mut chain = Command::new(&bin);
            chain.arg(mode);
            assert_eq!(
                capture(chain, Duration::from_secs(3), "chain", 10).unwrap(),
                ".........."
            );
        }
        let mut cmd = Command::new(bin);
        cmd.arg(mode);
        (dir, cmd)
    }

    #[test]
    fn inherited_stdout_cannot_bypass_either_deadline() {
        #[cfg(windows)]
        let _timing = exclusive_fixture_slot();
        let (_dir, inherited) = native_fixture("inherit");
        for (progress, expected) in [
            (false, "test timed out due to inactivity"),
            (true, "test timed out"),
        ] {
            let mut writer = Command::new(inherited.get_program());
            writer.args(inherited.get_args());
            let mut received = 0;
            let error = capture_active(
                writer,
                Duration::from_millis(200),
                Duration::from_millis(400),
                "test",
                10,
                |bytes| {
                    received += bytes.len();
                    progress
                },
            )
            .unwrap_err();
            assert_eq!(error.to_string(), expected, "received {received} bytes");
            if progress {
                assert!(received > 1, "missing inherited writer output");
            }
        }
    }

    #[test]
    fn capture_limits_live_output_and_keeps_errors_private() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let mut noisy = test_shell();
        noisy.args(["-c", "while :; do printf private; done"]);
        let start = Instant::now();
        let err = capture(noisy, Duration::from_secs(5), "test", 32).unwrap_err();
        assert_eq!(format!("{err:#}"), "Command output too large");
        assert!(start.elapsed() < Duration::from_secs(3));
        Ok(())
    }

    #[test]
    fn capture_accepts_exact_limit_and_bounds_wait_for_inherited_stdout() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let mut exact = test_shell();
        exact.args(["-c", "printf test"]);
        assert_eq!(capture(exact, Duration::from_secs(5), "test", 4)?, "test");
        #[cfg(windows)]
        let (_dir, inherited) = native_fixture("wait");
        #[cfg(unix)]
        let mut inherited = test_shell();
        #[cfg(unix)]
        inherited.args(["-c", "sleep 15 & exit 0"]);
        let err = capture(inherited, Duration::from_millis(150), "test", 4).unwrap_err();
        assert!(err.to_string().contains("timed out"));
        Ok(())
    }

    #[test]
    fn native_progress_extends_capture_beyond_the_idle_window() -> Result<()> {
        #[cfg(windows)]
        let _timing = exclusive_fixture_slot();
        let (_dir, active) = native_fixture("letters");
        let mut observed = Vec::new();
        let started = Instant::now();
        let idle = Duration::from_millis(250);
        let output = capture_active(active, idle, Duration::from_secs(3), "test", 5, |bytes| {
            observed.extend_from_slice(bytes);
            true
        })
        .with_context(|| {
            format!(
                "received {} bytes in {:?}",
                observed.len(),
                started.elapsed()
            )
        })?;
        assert!(started.elapsed() > idle);
        assert_eq!(output, "abcde");
        assert_eq!(observed, b"abcde");
        Ok(())
    }
}
