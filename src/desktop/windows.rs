use anyhow::{Result, ensure};
use std::{
    fs::OpenOptions,
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    sync::OnceLock,
};
use windows_sys::{
    Wdk::Storage::FileSystem::{
        FILE_PIPE_LOCAL_INFORMATION, FilePipeLocalInformation, NtQueryInformationFile,
    },
    Win32::{
        Foundation::{FILETIME, WAIT_TIMEOUT},
        Storage::FileSystem::*,
        System::{IO::IO_STATUS_BLOCK, Threading::*},
    },
};

static PARENT: OnceLock<OwnedHandle> = OnceLock::new();

pub(super) fn watch_parent() -> Result<()> {
    // Retain an actual process object, never poll a reusable numeric PID.
    // SAFETY: the parent handle transfers to OwnedHandle once.
    unsafe {
        let handle = OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            crate::process::parent_id()?,
        );
        ensure!(!handle.is_null(), "Cannot monitor desktop parent");
        let parent = OwnedHandle::from_raw_handle(handle);
        let created = |h| -> io::Result<u64> {
            let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
            if GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime))
        };
        ensure!(
            created(handle)? <= created(GetCurrentProcess())?,
            "Desktop parent changed"
        );
        let _ = PARENT.set(parent);
    }
    Ok(())
}

pub fn disconnected() -> bool {
    // SAFETY: OnceLock retains ownership throughout the wait.
    PARENT
        .get()
        .is_some_and(|p| unsafe { WaitForSingleObject(p.as_raw_handle(), 0) != WAIT_TIMEOUT })
}

pub(crate) fn progress_ready() -> bool {
    let stdout = io::stdout();
    let handle = stdout.as_raw_handle();
    // SAFETY: the query is synchronous on the desktop's stdout pipe. The
    // result is used only on completion, never on failure or STATUS_PENDING.
    unsafe {
        if GetFileType(handle) != FILE_TYPE_PIPE {
            return true;
        }
        let mut info = FILE_PIPE_LOCAL_INFORMATION::default();
        let mut status = IO_STATUS_BLOCK::default();
        NtQueryInformationFile(
            handle,
            &mut status,
            (&raw mut info).cast(),
            size_of_val(&info) as _,
            FilePipeLocalInformation,
        ) == 0
            && info.WriteQuotaAvailable >= 4096
    }
}

pub(crate) fn windows_identity(path: &Path) -> Result<(u64, u64, (i64, i64))> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let (volume, index) = crate::private_fs::identity(&file)?;
    let mut times = FILE_BASIC_INFO::default();
    // SAFETY: both structures are filled synchronously from the same open file.
    unsafe {
        if GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&raw mut times).cast(),
            size_of_val(&times) as _,
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
    }
    ensure!(index != 0, "No stable file identity");
    Ok((volume, index, (times.ChangeTime, times.LastWriteTime)))
}

#[test]
fn controller_path_tracks_unicode_and_replacement() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("Flow 測試 controller.exe");
    std::fs::write(&path, b"fixture")?;
    let (_, pin) = super::controller_identity(&path, None)?;
    super::controller_identity(&path, Some(&pin))?;
    std::fs::rename(&path, temp.path().join("old.exe"))?;
    std::fs::write(&path, b"fixture")?;
    assert!(super::controller_identity(&path, Some(&pin)).is_err());
    Ok(())
}
