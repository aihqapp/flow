//! Shared by the desktop host and its client. Never inherit Hex's profile.
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::{
    env, io,
    path::{Component, Path, PathBuf},
};

pub const OVERRIDE: &str = "FLOW_ENGINE_DIR";

fn resolved(path: &Path) -> io::Result<PathBuf> {
    // Canonicalize even when the last components do not exist yet.
    for parent in path.ancestors() {
        match parent.canonicalize() {
            Ok(base) => return Ok(base.join(path.strip_prefix(parent).unwrap())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Cannot resolve the engine directory"))
}

pub(super) fn validate(data: &Path, path: PathBuf) -> io::Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(io::Error::other("Use an absolute Flow engine directory."));
    }
    let resolved_path = resolved(&path)?;
    for name in ["hex", "hex-test"] {
        let reserved = resolved(&data.join(name))?;
        #[cfg(unix)]
        let overlaps = resolved_path.starts_with(&reserved);
        #[cfg(windows)]
        let overlaps = {
            let mut actual = resolved_path.components();
            reserved.components().all(|component| {
                actual.next().is_some_and(|candidate| {
                    candidate
                        .as_os_str()
                        .to_string_lossy()
                        .trim_end_matches(['.', ' '])
                        .eq_ignore_ascii_case(&component.as_os_str().to_string_lossy())
                })
            })
        };
        if overlaps {
            return Err(io::Error::other("Choose a separate Flow engine directory."));
        }
    }
    Ok(path)
}

#[cfg(windows)]
fn validate_windows(data: &Path, local: &Path, path: PathBuf) -> io::Result<PathBuf> {
    validate(local, validate(data, path)?)
}

pub fn directory() -> io::Result<PathBuf> {
    let data =
        dirs::data_dir().ok_or_else(|| io::Error::other("Cannot locate application support."))?;
    if let Some(root) = env::var_os(OVERRIDE) {
        #[cfg(windows)]
        {
            let local = dirs::data_local_dir()
                .ok_or_else(|| io::Error::other("Cannot locate local application data."))?;
            return validate_windows(&data, &local, root.into());
        }
        #[cfg(unix)]
        return validate(&data, root.into());
    }
    let root = data.join("aihqapp/flow");
    let path = validate(&data, root.join("engine"))?;
    // A first run through the voice host must keep the common data root
    // private too, as required by Ask, history and undo.
    #[cfg(windows)]
    crate::private_fs::create_dir_all(&root)?;
    #[cfg(unix)]
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&root)?;
    Ok(path)
}

#[cfg(all(windows, test))]
#[test]
fn rejects_case_and_trailing_dot_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let local = temp.path().join("Local");
    let roaming = temp.path().join("Roaming");
    for data in [&local, &roaming] {
        assert!(validate_windows(&roaming, &local, data.join("Hex/models")).is_err());
        assert!(validate_windows(&roaming, &local, data.join("flow/engine")).is_ok());
    }
    for alias in ["HEX", "Hex-test/sub", "heX./new"] {
        assert!(validate(temp.path(), temp.path().join(alias)).is_err());
    }
}
