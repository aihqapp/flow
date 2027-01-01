//! The catalog lock serializes changes to membership and retention. An open
//! journal owns its own lock until completion or process death. It never needs
//! the catalog lock to append. Readers can inspect the last complete line.
use super::{Entry, Summary, now};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader, ErrorKind, Write},
    path::{Path, PathBuf},
};
#[cfg(unix)]
use tempfile::NamedTempFile;

const LIMIT: usize = 1000;

pub(crate) fn private_dir() -> Result<PathBuf> {
    let root = match env::var_os("FLOW_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs::data_local_dir()
            .context("No local data directory")?
            .join("aihqapp/flow"),
    };
    ensure!(root.is_absolute(), "FLOW_DATA_DIR must be absolute");
    let tasks = root.join("tasks");
    for path in [&root, &tasks] {
        #[cfg(windows)]
        crate::private_fs::create_dir_all(path)?;
        #[cfg(unix)]
        {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path)?;
            let meta = path.symlink_metadata()?;
            ensure!(
                meta.is_dir() && private(&meta),
                "Use a private Flow data directory (0700)."
            );
        }
    }
    Ok(tasks)
}

#[cfg(unix)]
pub(crate) fn private(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid takes no arguments and has no preconditions.
    meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0
}

pub(crate) fn open(path: &Path, create: bool) -> Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        if create {
            return Ok(crate::private_fs::open_or_create(path)?);
        }
        let file = File::options()
            .read(true)
            .write(true)
            .custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        crate::private_fs::check(&file)?;
        Ok(file)
    }
    #[cfg(unix)]
    {
        let file = File::options()
            .read(true)
            .write(true)
            .create(create)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file() && meta.nlink() == 1 && private(&meta),
            "Unsafe task history file."
        );
        Ok(file)
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Settings {
    pub enabled: bool,
    #[serde(default)]
    pub remember_undo: bool,
    pub days: u32,
}

impl Settings {
    fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("settings.json");
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(Self {
                    enabled: false,
                    remember_undo: false,
                    days: 30,
                });
            }
            other => {
                other?;
            }
        }
        let settings: Self = serde_json::from_reader(open(&path, false)?)
            .ok()
            .context("Invalid task history settings.")?;
        settings.validate()?;
        Ok(settings)
    }

    fn validate(&self) -> Result<()> {
        ensure!(matches!(self.days, 7 | 30 | 90), "Choose 7, 30 or 90 days.");
        Ok(())
    }
}

pub(crate) fn remember_undo() -> Result<bool> {
    let s = Settings::load(&private_dir()?)?;
    Ok(s.enabled && s.remember_undo)
}
pub(crate) fn retention_days() -> Result<u32> {
    Ok(Settings::load(&private_dir()?)?.days)
}

pub(super) struct Catalog {
    dir: PathBuf,
    _lock: File,
    pub settings: Settings,
}

fn valid(id: &str) -> bool {
    id.len() == 48
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[cfg(windows)]
fn busy(file: &File) -> Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Foundation::ERROR_LOCK_VIOLATION,
        Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx},
        System::IO::OVERLAPPED,
    };
    // Windows locks are mandatory. Keep the lock beyond EOF so readers can
    // still inspect complete lines while an active writer holds the journal.
    let mut range = OVERLAPPED::default();
    range.Anonymous.Anonymous.OffsetHigh = 0x40000000;
    // SAFETY: synchronous file handle, valid offset, no pending operation.
    if unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut range,
        )
    } != 0
    {
        return Ok(false);
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32) {
        Ok(true)
    } else {
        Err(error.into())
    }
}

#[cfg(unix)]
fn busy(file: &File) -> Result<bool> {
    use std::fs::TryLockError;
    match file.try_lock() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

impl Catalog {
    pub fn open() -> Result<Self> {
        let dir = private_dir()?;
        let lock = open(&dir.join(".catalog"), true)?;
        lock.lock()?;
        let settings = Settings::load(&dir)?;
        Ok(Self {
            dir,
            _lock: lock,
            settings,
        })
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        ensure!(valid(id), "Invalid task ID.");
        Ok(self.dir.join(format!("{id}.jsonl")))
    }

    fn ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for file in self.dir.read_dir()? {
            let name = file?.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_suffix(".jsonl"))
                .filter(|s| valid(s))
            {
                ids.push(id.to_owned());
            }
        }
        ids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(ids)
    }

    pub fn prune(&self) -> Result<Vec<String>> {
        let cutoff = now().saturating_sub(u64::from(self.settings.days) * 86_400_000);
        let mut keep = Vec::new();
        for id in self.ids()? {
            if keep.len() >= LIMIT || u64::from_str_radix(&id[..16], 16)? < cutoff {
                let path = self.path(&id)?;
                if !busy(&open(&path, false)?)? {
                    super::super::undo::forget(Some(&id))?;
                    fs::remove_file(path)?;
                    continue;
                }
            }
            keep.push(id);
        }
        Ok(keep)
    }

    pub fn create(&self, head: &Summary) -> Result<File> {
        // Give the journal its final name before writing any private data.
        // If the process dies mid-header, clear/retention can still remove it.
        #[cfg(windows)]
        let mut file = crate::private_fs::create_new(&self.path(&head.id)?)?;
        #[cfg(unix)]
        let mut file = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(self.path(&head.id)?)?;
        #[cfg(windows)]
        ensure!(!busy(&file)?, "Task journal already locked.");
        #[cfg(unix)]
        file.lock()?;
        writeln!(file, "{}", serde_json::to_string(head)?)?;
        file.sync_all()?;
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        Ok(file)
    }

    pub fn read(&self, id: &str) -> Result<(Summary, Vec<Entry>)> {
        let file = open(&self.path(id)?, false).context("Task unavailable.")?;
        let active = busy(&file)?;
        let mut reader = BufReader::new(file);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut item: Summary = if !line.ends_with('\n') {
            let started = u64::from_str_radix(&id[..16], 16)?;
            Summary {
                id: id.to_owned(),
                started,
                updated: started,
                kind: "task".into(),
                goal: None,
                status: "running".into(),
            }
        } else {
            serde_json::from_str(&line)
                .ok()
                .context("Unreadable task history.")?
        };
        ensure!(item.id == id, "Mismatched task history.");
        let mut timeline = Vec::new();
        loop {
            line.clear();
            reader.read_line(&mut line)?;
            if !line.ends_with('\n') {
                break;
            }
            let entry: Entry = serde_json::from_str(&line)
                .ok()
                .context("Unreadable task event.")?;
            item.updated = entry.at;
            if let Some(state) = match entry.kind.as_str() {
                "result" => Some("completed"),
                "error" => Some("failed"),
                "cancelled" => Some("cancelled"),
                _ => None,
            } {
                item.status = state.to_owned();
            }
            timeline.push(entry);
        }
        if !active && item.status == "running" {
            item.status = "interrupted".into();
            timeline.push(Entry {
                at: item.updated,
                kind: "interrupted".into(),
                text: "Connection lost. Check the target before trying again.".into(),
            });
        }
        Ok((item, timeline))
    }

    fn ensure_idle(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            ensure!(
                !busy(&open(&self.path(id)?, false)?)?,
                "Stop active tasks first."
            );
        }
        Ok(())
    }

    pub fn configure(&mut self, settings: Settings) -> Result<()> {
        settings.validate()?;
        let forget = self.settings.remember_undo && !settings.remember_undo;
        if !settings.enabled || forget {
            self.ensure_idle(&self.ids()?)?;
        }
        if forget {
            super::super::undo::forget(None)?;
        }
        #[cfg(windows)]
        let mut file =
            tempfile::Builder::new().make_in(&self.dir, crate::private_fs::create_new)?;
        #[cfg(unix)]
        let mut file = NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(&mut file, &settings)?;
        file.as_file().sync_all()?;
        file.persist(self.dir.join("settings.json"))
            .map_err(|e| e.error)?;
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        self.settings = settings;
        Ok(())
    }

    pub fn delete(&self, id: Option<&str>) -> Result<()> {
        let ids = match id {
            Some(id) => vec![id.to_owned()],
            None => self.ids()?,
        };
        self.ensure_idle(&ids)?;
        super::super::undo::forget(id)?;
        for id in ids {
            fs::remove_file(self.path(&id)?)?;
        }
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
}

#[cfg(all(test, windows))]
#[test]
fn active_journal_is_readable_but_cannot_be_claimed_twice() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("data");
    crate::private_fs::create_dir_all(&dir)?;
    let path = dir.join("journal");
    let mut writer = open(&path, true)?;
    assert!(!busy(&writer)?);
    writer.write_all(b"one\n")?;
    let reader = open(&path, false)?;
    assert!(busy(&reader)?);
    assert_eq!(std::io::read_to_string(&reader)?, "one\n");
    drop(writer);
    assert!(!busy(&reader)?);
    Ok(())
}
