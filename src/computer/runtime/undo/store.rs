//! Never hold the file lock during a user decision. Consume before dispatch.
use super::{Entry, history, now};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::{
    fs::File,
    io::{ErrorKind, Write},
    path::PathBuf,
};
#[cfg(unix)]
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
}

pub(super) struct Locked {
    dir: PathBuf,
    _lock: File,
    data: Ledger,
}

impl Locked {
    fn open() -> Result<Self> {
        let dir = history::private_dir()?.join("undo");
        #[cfg(windows)]
        crate::private_fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            let meta = dir.symlink_metadata()?;
            ensure!(
                meta.is_dir() && history::private(&meta),
                "Unsafe undo directory."
            );
        }
        let lock = history::open_private(&dir.join("lock"), true)?;
        lock.lock()?;
        let opened = {
            #[cfg(windows)]
            {
                crate::private_fs::read(&dir.join("actions.json"))
            }
            #[cfg(unix)]
            {
                File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(dir.join("actions.json"))
            }
        };
        let mut data: Ledger = match opened {
            Err(e) if e.kind() == ErrorKind::NotFound => Ledger::default(),
            Err(e) => return Err(e.into()),
            Ok(file) => {
                let meta = file.metadata()?;
                #[cfg(windows)]
                ensure!(meta.len() < 4 * 1024 * 1024, "Unsafe undo file.");
                #[cfg(unix)]
                ensure!(
                    meta.is_file()
                        && meta.nlink() == 1
                        && history::private(&meta)
                        && meta.len() < 4 * 1024 * 1024,
                    "Unsafe undo file."
                );
                serde_json::from_reader(file)
                    .ok()
                    .context("Unreadable undo history.")?
            }
        };
        let ttl = u64::from(history::retention_days()?) * 86400;
        let fresh = |entry: &Entry| now().saturating_sub(entry.created) < ttl;
        data.undo.retain(fresh);
        data.redo.retain(fresh);
        Ok(Self {
            dir,
            _lock: lock,
            data,
        })
    }

    fn save(&self) -> Result<()> {
        #[cfg(windows)]
        let mut next =
            tempfile::Builder::new().make_in(&self.dir, crate::private_fs::create_new)?;
        #[cfg(unix)]
        let mut next = NamedTempFile::new_in(&self.dir)?;
        next.write_all(&serde_json::to_vec(&self.data)?)?;
        next.as_file().sync_all()?;
        next.persist(self.dir.join("actions.json"))?;
        Ok(())
    }

    fn source(&mut self, redo: bool) -> &mut Vec<Entry> {
        if redo {
            &mut self.data.redo
        } else {
            &mut self.data.undo
        }
    }
    pub(super) fn complete(mut self, entry: Entry, redo: bool) -> Result<()> {
        self.source(!redo).push(entry);
        self.save()
    }
}
pub(super) fn top(redo: bool) -> Result<Entry> {
    let mut store = Locked::open()?;
    store.source(redo).last().cloned().context(if redo {
        "Nothing to redo."
    } else {
        "No reversible Flow action yet."
    })
}

pub(super) fn reserve(entry: &Entry, redo: bool) -> Result<Locked> {
    let mut store = Locked::open()?;
    ensure!(
        history::remember_undo()?
            && store
                .source(redo)
                .pop()
                .is_some_and(|current| current.id == entry.id),
        "Undo history changed. Review the latest action."
    );
    store.save()?;
    Ok(store)
}

pub(super) fn push(entry: Entry) -> Result<()> {
    let mut store = Locked::open()?;
    ensure!(history::remember_undo()?, "Persistent undo is disabled.");
    store.data.redo.clear();
    store.data.undo.push(entry);
    let remove = store.data.undo.len().saturating_sub(25);
    store.data.undo.drain(..remove);
    store.save()
}

pub(super) fn clear_redo() -> Result<()> {
    let mut store = Locked::open()?;
    if !store.data.redo.is_empty() {
        store.data.redo.clear();
        store.save()?;
    }
    Ok(())
}

pub(super) fn forget(task: Option<&str>) -> Result<()> {
    if !history::private_dir()?.join("undo").try_exists()? {
        return Ok(());
    }
    let mut store = Locked::open()?;
    let keep = |e: &Entry| task.is_some() && e.task.as_deref() != task;
    store.data.undo.retain(keep);
    store.data.redo.retain(keep);
    store.save()
}
