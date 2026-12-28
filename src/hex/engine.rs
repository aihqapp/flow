//! Resolve the bundled speech host independently of PATH, shell configuration
//! and standalone Hex installations. CLI calls and HTTP discovery share a root.
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::flow_profile as profile;

#[derive(Clone)]
pub(super) struct Engine {
    executable: PathBuf,
    directory: PathBuf,
}

impl Engine {
    #[cfg(test)]
    pub fn fixture() -> Result<Self> {
        Ok(Self {
            executable: env::current_exe()?.canonicalize()?,
            directory: PathBuf::new(),
        })
    }

    pub fn locate() -> Result<Self> {
        let helper = env::current_exe()?.canonicalize()?;
        let executable = resolve(&helper, env::var_os("FLOW_ENGINE_PATH").map(PathBuf::from))?;
        let directory = profile::directory()?;
        Ok(Self {
            executable,
            directory,
        })
    }

    pub fn command(&self) -> Result<Command> {
        ensure!(
            self.executable
                .file_name()
                .is_some_and(|n| n == "FlowVoice"),
            "Expected the FlowVoice speech executable."
        );
        // Preserve the distinction between the app default and an explicit
        // test profile. FlowVoice also uses the override to scope user config.
        Ok(crate::process::command(
            &self.executable,
            &env::current_dir()?,
        ))
    }

    pub fn discovery(&self) -> PathBuf {
        self.directory.join("local-api.json")
    }

    pub fn verify(&self, pid: u32) -> Result<()> {
        ensure!(
            pid > 0
                && pid <= i32::MAX as u32
                && running_executable(pid)
                    .and_then(|p| p.canonicalize().ok())
                    .is_some_and(|path| path == self.executable),
            "The speech service does not belong to this Flow installation. Restart Flow."
        );
        Ok(())
    }
}

fn resolve(helper: &Path, dev: Option<PathBuf>) -> Result<PathBuf> {
    let dir = helper
        .parent()
        .context("Missing Flow executable directory.")?;
    let path = if dir.ends_with("Contents/MacOS") {
        // A bundled helper must never honor a development override, even when
        // the sibling is missing, damaged or a link outside the application.
        dir.join("FlowVoice")
    } else {
        dev.context("Set FLOW_ENGINE_PATH to the absolute FlowVoice executable for development.")?
    };
    ensure!(path.is_absolute(), "Use an absolute Flow engine path.");
    let metadata = fs::symlink_metadata(&path).context("FlowVoice executable unavailable.")?;
    ensure!(
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        "FlowVoice must be an executable file, not a link."
    );
    Ok(path.canonicalize()?)
}

#[cfg(target_os = "macos")]
fn running_executable(pid: u32) -> Option<PathBuf> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let mut path = [0u8; 4096];
    // SAFETY: the buffer is live for the call, with its capacity passed in bytes.
    let count =
        unsafe { libc::proc_pidpath(pid as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    if count <= 0 {
        return None;
    }
    let end = path.iter().position(|&b| b == 0)?;
    Some(PathBuf::from(OsStr::from_bytes(&path[..end])))
}

#[cfg(not(target_os = "macos"))]
fn running_executable(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packaged_helper_never_falls_back_to_dev_or_path() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let mac = root.join("Example.app/Contents/MacOS");
        fs::create_dir_all(&mac)?;
        let helper = mac.join("flow");
        let sibling = mac.join("FlowVoice");
        let dev = env::current_exe()?;
        assert!(resolve(&helper, Some(dev.clone())).is_err());
        std::os::unix::fs::symlink(&dev, &sibling)?;
        assert!(resolve(&helper, Some(dev.clone())).is_err());
        fs::remove_file(&sibling)?;
        fs::write(&sibling, "fixture")?;
        fs::set_permissions(&sibling, fs::Permissions::from_mode(0o700))?;
        assert_eq!(resolve(&helper, Some(dev.clone()))?, sibling);
        assert!(resolve(&root.join("flow"), None).is_err());
        assert!(resolve(&root.join("flow"), Some("FlowVoice".into())).is_err());
        let engine = Engine {
            executable: sibling,
            directory: root,
        };
        assert!(engine.verify(std::process::id()).is_err());
        assert_eq!(
            running_executable(std::process::id())
                .unwrap()
                .canonicalize()?,
            dev.canonicalize()?
        );
        Ok(())
    }
}

#[test]
fn profiles_do_not_overlap() {
    let data = tempfile::tempdir().unwrap();
    let stock = data.path().join("hex");
    std::fs::create_dir(&stock).unwrap();
    let link = data.path().join("alias");
    std::os::unix::fs::symlink(&stock, &link).unwrap();
    for path in [
        stock,
        link.join("missing"),
        data.path().join("hex-test"),
        "../here".into(),
    ] {
        assert!(profile::validate(data.path(), path).is_err());
    }
    profile::validate(data.path(), data.path().join("flow/engine")).unwrap();
}
