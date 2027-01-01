//! Resolve the bundled speech host independently of PATH, shell configuration
//! and standalone Hex installations. CLI calls and HTTP discovery share a root.
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::flow_profile as profile;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(windows)]
const ENGINE: &str = "FlowVoice.exe";
#[cfg(unix)]
const ENGINE: &str = "FlowVoice";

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
            self.executable.file_name().is_some_and(|n| n == ENGINE),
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
    let sibling = dir.join(ENGINE);
    let packaged = dir.ends_with("Contents/MacOS")
        || (!cfg!(target_os = "macos")
            && (dev.is_none() || sibling.try_exists()? || !cfg!(debug_assertions)));
    let path = if packaged {
        // A bundled helper must never honor a development override, even when
        // the sibling is missing, damaged or a link outside the application.
        sibling
    } else {
        dev.context("Set FLOW_ENGINE_PATH to the absolute FlowVoice executable for development.")?
    };
    ensure!(path.is_absolute(), "Use an absolute Flow engine path.");
    let metadata = fs::symlink_metadata(&path).context("FlowVoice executable unavailable.")?;
    #[cfg(unix)]
    let executable = metadata.permissions().mode() & 0o111 != 0;
    #[cfg(windows)]
    let executable = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            == 0
            && path.extension().is_some_and(|n| n == "exe")
    };
    ensure!(
        metadata.is_file() && executable,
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

#[cfg(windows)]
fn running_executable(pid: u32) -> Option<PathBuf> {
    use std::{
        ffi::OsString,
        os::windows::{
            ffi::OsStringExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
    };
    use windows_sys::Win32::System::Threading::*;
    let mut buf = vec![0u16; 32768];
    let mut size = buf.len() as u32;
    // SAFETY: read-only process handle and writable buffer measured in UTF-16 units.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let h = OwnedHandle::from_raw_handle(h);
        if QueryFullProcessImageNameW(h.as_raw_handle(), 0, buf.as_mut_ptr(), &mut size) == 0 {
            return None;
        }
    }
    Some(OsString::from_wide(&buf[..size as usize]).into())
}

#[cfg(all(unix, not(target_os = "macos")))]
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
        let sibling = mac.join(ENGINE);
        let dev = env::current_exe()?;
        assert!(resolve(&helper, Some(dev.clone())).is_err());
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dev, &sibling)?;
        #[cfg(windows)]
        fs::create_dir(&sibling)?;
        assert!(resolve(&helper, Some(dev.clone())).is_err());
        #[cfg(unix)]
        fs::remove_file(&sibling)?;
        #[cfg(windows)]
        fs::remove_dir(&sibling)?;
        fs::write(&sibling, "fixture")?;
        #[cfg(unix)]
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
    #[cfg(unix)]
    let link = data.path().join("alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&stock, &link).unwrap();
    for path in [
        stock,
        #[cfg(unix)]
        link.join("missing"),
        data.path().join("hex-test"),
        "../here".into(),
    ] {
        assert!(profile::validate(data.path(), path).is_err());
    }
    profile::validate(data.path(), data.path().join("flow/engine")).unwrap();
}
