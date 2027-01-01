//! A separate Windows keyring identity for isolated Codex tasks only.
//! The keyring namespace follows CODEX_HOME. Never point login at the user's
//! normal CLI profile. HOME, TEMP and the working directory remain disposable.
use super::{check, codex_home, command, environment, supervise};
use crate::{private_fs, provider::Cli};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub(super) struct Session {
    pub(super) home: PathBuf,
    _lock: File,
}

fn root() -> Result<PathBuf> {
    let local = dirs::data_local_dir().context("Cannot locate local application data.")?;
    ensure!(local.is_absolute(), "Missing local profile");
    Ok(local.join("FlowIsolatedCodex"))
}

fn lock(root: &Path, exclusive: bool) -> Result<File> {
    private_fs::create_dir_all(root)?;
    let file = private_fs::open_or_create(&root.join("session.lock"))?;
    if exclusive {
        file.try_lock()
    } else {
        file.try_lock_shared()
    }
    .context("Wait for the other isolated Codex task to finish.")?;
    Ok(file)
}

fn profile(root: &Path) -> Result<PathBuf> {
    let home = root.join("account");
    private_fs::create_dir_all(&home)?;
    let normal = codex_home()?;
    if normal.try_exists()? {
        ensure!(
            private_fs::identity(&private_fs::directory(&home)?)?
                != private_fs::identity(
                    &File::options()
                        .read(true)
                        .custom_flags(
                            windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS
                        )
                        .open(normal)?
                )?,
            "The isolated profile cannot be your regular CLI profile."
        );
    }
    // Login loads configuration before dispatch. Never run from a
    // preconfigured account, including a dangling junction or symlink.
    for name in [
        "auth.json",
        "config.toml",
        "hooks.json",
        "plugins",
        "AGENTS.md",
        "AGENTS.override.md",
        "rules",
    ] {
        ensure!(
            matches!(fs::symlink_metadata(home.join(name)), Err(e) if e.kind() == std::io::ErrorKind::NotFound),
            "Unexpected file in isolated Codex profile."
        );
    }
    // The CLI may unpack its bundled skills even though they are
    // disabled. Never accept another skill root or a redirected cache.
    let skills = home.join("skills");
    match fs::symlink_metadata(&skills) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
        Ok(_) => {
            private_fs::create_dir_all(&skills)?;
            for item in fs::read_dir(&skills)? {
                let item = item?;
                ensure!(item.file_name() == ".system", "Unexpected isolated skill.");
                private_fs::create_dir_all(&item.path())?;
            }
        }
    }
    Ok(home)
}

pub(super) fn active() -> Result<Option<Session>> {
    let root = root()?;
    if !root.try_exists()? {
        return Ok(None);
    }
    let lock = lock(&root, false)?;
    let marker = root.join("enabled");
    if !marker.try_exists()? {
        return Ok(None);
    }
    private_fs::read(&marker)?;
    Ok(Some(Session {
        home: profile(&root)?,
        _lock: lock,
    }))
}

pub(crate) fn change(action: &str, confirm: bool) -> Result<Value> {
    ensure!(
        confirm && matches!(action, "login" | "logout"),
        "Confirm the account change first."
    );
    let executable = Cli::Codex.executable()?;
    let root = root()?;
    let _lock = lock(&root, true)?;
    let home = profile(&root)?;
    let marker = root.join("enabled");
    let scratch = tempfile::tempdir()?;
    private_fs::protect(scratch.path())?;
    let task = scratch.path().join("task");
    fs::create_dir(&task)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    std::thread::spawn(move || {
        let _ = crate::input::read_line(1024).recv();
        stop.store(true, Ordering::Release);
    });
    let run = |args: &[&str], timeout| -> Result<()> {
        let mut cmd = command(&executable, &task);
        environment(&mut cmd, scratch.path(), &task, Some(&home))?;
        cmd.args(args);
        supervise(&mut cmd, &cancelled, Duration::from_secs(timeout))
    };
    run(&[action], 300)?;
    if action == "login" {
        profile(&root)?;
        run(&["login", "status"], 15)?;
        profile(&root)?;
        check(&cancelled)?;
        private_fs::open_or_create(&marker)?;
    } else if marker.try_exists()? {
        private_fs::read(&marker)?;
        fs::remove_file(marker)?;
    }
    Ok(json!({"event":"isolatedlogin","action":action}))
}
