//! Shared by the desktop host and its client. Never inherit Hex's profile.
use std::{
    env, io,
    os::unix::fs::DirBuilderExt,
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
        if resolved_path.starts_with(resolved(&data.join(name))?) {
            return Err(io::Error::other("Choose a separate Flow engine directory."));
        }
    }
    Ok(path)
}

pub fn directory() -> io::Result<PathBuf> {
    let data =
        dirs::data_dir().ok_or_else(|| io::Error::other("Cannot locate application support."))?;
    if let Some(root) = env::var_os(OVERRIDE) {
        return validate(&data, root.into());
    }
    let root = data.join("aihqapp/flow");
    let path = validate(&data, root.join("engine"))?;
    // A first run through the voice host must keep the common data root
    // private too, as required by Ask, history and undo.
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&root)?;
    Ok(path)
}
