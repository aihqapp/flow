//! Compile an isolated native child once per test binary. No shell or live provider.
use std::{env, fs, path::Path, process::Command, sync::OnceLock};

pub fn install(path: &Path) {
    static CHILD: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = CHILD.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("fixture.exe");
        assert!(
            Command::new("rustc")
                .args(["--edition=2024", "tests/fixtures/history_child.rs", "-o"])
                .arg(&output)
                .status()
                .unwrap()
                .success()
        );
        fs::read(output).unwrap()
    });
    fs::write(path, bytes).unwrap();
}

pub fn environment(root: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    let git = env::split_paths(&env::var_os("PATH").unwrap())
        .find(|dir| dir.join("git.exe").is_file() && dir.is_absolute())
        .unwrap();
    fs::create_dir_all(root.join("AppData/Roaming")).unwrap();
    fs::create_dir_all(root.join("AppData/Local")).unwrap();
    vec![
        ("APPDATA", root.join("AppData/Roaming").into()),
        ("LOCALAPPDATA", root.join("AppData/Local").into()),
        ("SystemRoot", env::var_os("SystemRoot").unwrap()),
        ("USERPROFILE", root.into()),
        ("TEMP", root.into()),
        ("TMP", root.into()),
        ("FLOW_ENGINE_DIR", root.join("engine").into()),
        ("FLOW_TEST_GIT", git.join("git.exe").into()),
        ("PATH", env::join_paths([root, &git]).unwrap()),
    ]
}
