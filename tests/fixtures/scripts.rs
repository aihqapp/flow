use std::{fs, path::Path};

pub fn install(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(windows)]
    {
        static SHIM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = SHIM.get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("shim.exe");
            assert!(
                std::process::Command::new("rustc")
                    .args(["--edition=2024", "tests/fixtures/shim.rs", "-o"])
                    .arg(&out)
                    .status()
                    .unwrap()
                    .success()
            );
            fs::read(out).unwrap()
        });
        fs::rename(path, path.with_extension("sh")).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

pub fn environment(root: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    #[cfg(windows)]
    {
        for sub in ["AppData/Roaming", "AppData/Local"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        vec![
            ("APPDATA", root.join("AppData/Roaming").into()),
            ("LOCALAPPDATA", root.join("AppData/Local").into()),
            ("USERPROFILE", root.into()),
            ("TEMP", root.into()),
            ("TMP", root.into()),
            ("SystemRoot", std::env::var_os("SystemRoot").unwrap()),
            ("PATH", root.join(".local/bin").into()),
            ("FLOW_DATA_DIR", root.join("links").into()),
        ]
    }
    #[cfg(unix)]
    {
        let _ = root;
        vec![]
    }
}
