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
use windows_sys::Win32::{
    Foundation::{FILETIME, WAIT_TIMEOUT},
    Storage::FileSystem::*,
    System::Threading::*,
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

// Windows anonymous pipes can report zero write quota even when a .NET
// reader is draining stdout. Keep intermediate events off the provider
// supervision thread. Each desktop process serves one request and the
// foreground writer joins this bounded queue before any terminal event.
struct Preview {
    tx: std::sync::mpsc::SyncSender<serde_json::Value>,
    writer: std::thread::JoinHandle<()>,
    latest: Option<serde_json::Value>,
}

// Keep one cumulative snapshot under backpressure. Speech is incremental
// and must never overtake that snapshot or resume after a dropped chunk.
fn enqueue(
    tx: &std::sync::mpsc::SyncSender<serde_json::Value>,
    latest: &mut Option<serde_json::Value>,
    event: serde_json::Value,
) -> bool {
    use std::sync::mpsc::TrySendError::Full;
    if let Some(previous) = latest.take() {
        match tx.try_send(previous) {
            Ok(()) => {}
            Err(Full(old)) => *latest = Some(old),
            Err(_) => return false,
        }
    }
    if latest.is_some() {
        if event["event"] != "progress" {
            return false;
        }
        *latest = Some(event);
        return true;
    }
    match tx.try_send(event) {
        Ok(()) => true,
        Err(Full(frame)) if frame["event"] == "progress" => {
            *latest = Some(frame);
            true
        }
        Err(_) => false,
    }
}

thread_local! {
    static PREVIEW: std::cell::RefCell<Option<Preview>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn try_progress(event: serde_json::Value) -> bool {
    PREVIEW.with_borrow_mut(|slot| {
        let preview = slot.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel(32);
            let writer = std::thread::spawn(move || {
                for frame in rx {
                    if super::write_event(frame).is_err() {
                        break;
                    }
                }
            });
            Preview {
                tx,
                writer,
                latest: None,
            }
        });
        enqueue(&preview.tx, &mut preview.latest, event)
    })
}

pub(super) fn flush_progress() -> Result<()> {
    if let Some(Preview { tx, writer, latest }) = PREVIEW.take() {
        drop(tx);
        ensure!(writer.join().is_ok(), "Desktop preview writer stopped");
        if let Some(frame) = latest {
            super::write_event(frame)?;
        }
    }
    Ok(())
}

#[test]
fn saturated_preview_keeps_the_last_stage_and_rejects_out_of_order_speech() {
    use serde_json::json;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let mut latest = None;
    let stage = |name| json!({"event":"progress","stage":name});
    for name in ["starting", "reviewing", "command"] {
        assert!(enqueue(&tx, &mut latest, stage(name)));
    }
    assert!(!enqueue(&tx, &mut latest, json!({"event":"speech"})));
    assert_eq!(rx.try_recv().unwrap(), stage("starting"));
    assert_eq!(latest, Some(stage("command")));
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
