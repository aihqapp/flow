//! Resolve an offline Open command before review. Never pass names to Launch Services.
use anyhow::{Context, Result, bail, ensure};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::computer) struct Launch(Target);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    App(PathBuf, Vec<FileIdentity>),
    Folder(PathBuf, u64, u64),
    Web(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileIdentity {
    path: PathBuf,
    device: u64,
    inode: u64,
    changed: (i64, i64),
}

fn identity(path: &Path) -> Result<(u64, u64, (i64, i64))> {
    #[cfg(windows)]
    {
        crate::desktop::windows_identity(path)
    }
    #[cfg(unix)]
    {
        let m = path.symlink_metadata()?;
        ensure!(!m.is_symlink(), "Unexpected link in application.");
        Ok((m.dev(), m.ino(), (m.ctime(), m.ctime_nsec())))
    }
}

impl FileIdentity {
    fn read(path: PathBuf) -> Result<Self> {
        let (device, inode, changed) = identity(&path)?;
        Ok(Self {
            path,
            device,
            inode,
            changed,
        })
    }
}

fn bundle(path: PathBuf) -> Result<Launch> {
    let contents = path.join("Contents");
    let info = contents.join("Info.plist");
    let binaries = contents.join("MacOS");
    ensure!(info.is_file(), "Missing application information.");
    let mut files = vec![
        FileIdentity::read(path.clone())?,
        FileIdentity::read(contents)?,
        FileIdentity::read(info)?,
        FileIdentity::read(binaries.clone())?,
    ];
    for entry in fs::read_dir(binaries)? {
        let entry = entry?;
        #[cfg(unix)]
        let executable = entry.metadata()?.mode() & 0o111 != 0;
        #[cfg(windows)]
        let executable = entry
            .path()
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"));
        if entry.file_type()?.is_file() && executable {
            files.push(FileIdentity::read(entry.path())?);
        }
    }
    ensure!(files.len() > 4, "No executable in application.");
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Launch(Target::App(path, files)))
}

fn installed(name: &str, roots: &[PathBuf]) -> Result<Launch> {
    ensure!(
        !name.is_empty() && !name.starts_with(['-', '.']) && !name.contains(['/', '\\', ':']),
        "Use an installed application name."
    );
    let filename = if name.to_ascii_lowercase().ends_with(".app") {
        name.to_owned()
    } else {
        format!("{name}.app")
    };
    let mut found = None;
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            if !entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(&filename)
            {
                continue;
            }
            let path = entry.path().canonicalize()?;
            ensure!(
                path.parent() == Some(root) && path.extension().is_some_and(|ext| ext == "app"),
                "Application link points outside its installation directory."
            );
            ensure!(found.is_none(), "Multiple installations match this name.");
            found = Some(path);
        }
    }
    bundle(found.context("Application not found in Applications or Utilities.")?)
}

fn home_dir() -> Result<PathBuf> {
    #[cfg(windows)]
    let path = std::env::home_dir();
    #[cfg(unix)]
    let path = dirs::home_dir();
    path.filter(|dir| dir.is_absolute())
        .context("Cannot locate home directory.")
}

fn folder(home: &Path, name: &str) -> Result<Launch> {
    let home = home.canonicalize()?;
    let path = match name.to_ascii_lowercase().as_str() {
        "home" => home,
        "downloads" => home.join("Downloads"),
        "desktop" => home.join("Desktop"),
        "documents" => home.join("Documents"),
        _ => bail!("Choose Home, Downloads, Desktop or Documents."),
    };
    let m = path.symlink_metadata()?;
    ensure!(m.is_dir(), "Expected a folder, not a link.");
    let (device, inode, _) = identity(&path)?;
    Ok(Launch(Target::Folder(path, device, inode)))
}

fn web(url: &str) -> Result<Launch> {
    let fail = "Use an HTTP or HTTPS URL without credentials or spaces.";
    ensure!(url.is_ascii() && !url.contains(['\\', ' ']), "{fail}");
    let uri = url
        .parse::<ureq::http::Uri>()
        .map_err(|_| anyhow::anyhow!(fail))?;
    let authority = uri.authority().context(fail)?.as_str();
    ensure!(
        matches!(uri.scheme_str(), Some("http" | "https"))
            && !authority.contains(['@', '%'])
            && uri.host().is_some_and(|h| !h.is_empty())
            && (!authority.contains(':') || authority.ends_with(']') || uri.port_u16().is_some()),
        "{fail}"
    );
    Ok(Launch(Target::Web(url.to_owned())))
}

impl Launch {
    pub(super) fn parse(text: &str) -> Result<Option<Self>> {
        let Some((verb, arg)) = text.trim().split_once(' ') else {
            return Ok(None);
        };
        if !verb.eq_ignore_ascii_case("open") {
            return Ok(None);
        }
        let arg = arg.trim();
        ensure!(
            arg.len() <= 4096
                && !arg.chars().any(|c| c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')),
            "Invalid launch target."
        );
        let lower = arg.to_ascii_lowercase();
        if lower.starts_with("http:") || lower.starts_with("https:") {
            return web(arg).map(Some);
        }
        let home = home_dir()?;
        if lower.starts_with("folder ") {
            return folder(&home, arg[7..].trim()).map(Some);
        }
        let name = if lower.starts_with("app ") {
            arg[4..].trim()
        } else {
            arg
        };
        installed(name, &Self::roots(name, &home)?).map(Some)
    }

    #[cfg(windows)]
    fn roots(_: &str, home: &Path) -> Result<Vec<PathBuf>> {
        Ok(vec![home.join("Applications").canonicalize()?])
    }

    #[cfg(unix)]
    fn roots(name: &str, home: &Path) -> Result<Vec<PathBuf>> {
        let mut roots = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/Applications/Utilities"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Applications/Utilities"),
            home.join("Applications"),
        ];
        if name.eq_ignore_ascii_case("Finder") || name.eq_ignore_ascii_case("Finder.app") {
            roots.push("/System/Library/CoreServices".into());
        }
        // Recent macOS versions install Safari in the signed system cryptex.
        if Path::new("/Applications/Safari.app").is_symlink()
            && (name.eq_ignore_ascii_case("Safari") || name.eq_ignore_ascii_case("Safari.app"))
        {
            roots.remove(0);
            roots.push(Path::new("/System/Cryptexes/App/System/Applications").canonicalize()?);
        }
        Ok(roots)
    }

    pub(super) fn description(&self) -> String {
        match &self.0 {
            Target::App(path, _) => format!("Open application {path:?}"),
            Target::Folder(path, ..) => format!("Open folder {path:?}"),
            Target::Web(url) => format!("Open URL {url} in the default browser"),
        }
    }

    pub(in crate::computer) fn verify(&self) -> Result<()> {
        match &self.0 {
            Target::App(path, _) => ensure!(
                path.canonicalize()? == *path && bundle(path.clone())? == *self,
                "Application changed after review."
            ),
            Target::Folder(path, dev, ino) => {
                let m = path.symlink_metadata()?;
                let (device, inode, _) = identity(path)?;
                ensure!(
                    m.is_dir() && path.canonicalize()? == *path && (device, inode) == (*dev, *ino),
                    "Folder changed after review."
                );
            }
            Target::Web(_) => {}
        }
        Ok(())
    }

    pub(super) fn execute(&self) -> Result<u32> {
        ensure!(cfg!(target_os = "macos"), "Open requires macOS.");
        self.verify()?;
        if let Target::App(path, _) = &self.0 {
            let pid = open_app(path, || Ok(()))?;
            self.verify()?;
            return Ok(pid);
        }
        let mut command = Command::new("/usr/bin/open");
        command
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match &self.0 {
            Target::App(..) => unreachable!(),
            Target::Folder(path, ..) => command.arg(path),
            Target::Web(url) => command.arg("-u").arg(url),
        };
        crate::process::run(command, Duration::from_secs(10), "Open")?;
        Ok(0)
    }
}

impl Launch {
    // App-only resolution never delegates free-form text to Launch Services,
    // a URL handler, a shell or the folder-opening command.
    pub(in crate::computer) fn application(name: &str) -> Result<Self> {
        let home = home_dir()?;
        let roots = Self::roots(name, &home)?;
        Self::resolve_application(name, &roots)
    }

    fn resolve_application(name: &str, roots: &[PathBuf]) -> Result<Self> {
        // Preserve punctuation in the name. Ignore spaces inserted by speech
        // recognition, and allow a single extra plural s if unambiguous.
        let key = |s: &str| crate::visual::normalized(s).replace(' ', "");
        let mut request = key(name);
        if request.ends_with(".app") {
            request.truncate(request.len() - 4);
        }
        ensure!(!request.is_empty(), "Missing application name.");
        let singular = request.strip_suffix('s').filter(|s| s.len() >= 3);
        let mut exact = Vec::new();
        let mut plural = Vec::new();
        for root in roots {
            let Ok(entries) = fs::read_dir(root) else {
                continue;
            };
            for entry in entries {
                let file = entry?.file_name();
                let Some(stem) = file.to_str().and_then(|name| name.strip_suffix(".app")) else {
                    continue;
                };
                let candidate = key(stem);
                if candidate == request {
                    exact.push(stem.to_owned());
                } else if singular == Some(candidate.as_str()) {
                    plural.push(stem.to_owned());
                }
            }
        }
        let matches = if exact.is_empty() { plural } else { exact };
        let [matched] = matches.as_slice() else {
            bail!("No unique installed app.");
        };
        installed(matched, roots)
    }

    pub(in crate::computer) fn application_path(&self) -> Result<&Path> {
        let Target::App(path, _) = &self.0 else {
            bail!("Expected an app.")
        };
        Ok(path)
    }

    pub(in crate::computer) fn open_reviewed(&self, check: impl Fn() -> Result<()>) -> Result<u32> {
        self.verify()?;
        let pid = open_app(self.application_path()?, check)?;
        self.verify()?;
        Ok(pid)
    }

    #[cfg(target_os = "macos")]
    pub(in crate::computer) fn contains_executable(&self, path: &Path) -> bool {
        matches!(&self.0, Target::App(_, pins) if pins.iter().any(|pin| pin.path == path))
    }
}

#[cfg(target_os = "macos")]
fn open_app(path: &Path, check: impl Fn() -> Result<()>) -> Result<u32> {
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    use std::{
        ffi::{CStr, CString, OsStr},
        os::unix::ffi::OsStrExt,
        sync::mpsc,
    };
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    // Ask Launch Services for the result of this exact request. Focus can
    // change independently, and a newly started app may not have a window yet.
    let bytes = CString::new(path.as_os_str().as_bytes())?;
    let expected = path.to_owned();
    let (tx, rx) = mpsc::channel();
    // SAFETY: the block owns its sender and path. Borrowed AppKit objects
    // and URL bytes are used only inside their owning autorelease scopes.
    objc2::rc::autoreleasepool(|_| unsafe {
        let completed = block2::RcBlock::new(move |app: *mut AnyObject, error: *mut AnyObject| {
            let result = (|| {
                if !error.is_null() || app.is_null() {
                    return None;
                }
                let url: *mut AnyObject = msg_send![app, bundleURL];
                if url.is_null() {
                    return None;
                }
                let raw: *const libc::c_char = msg_send![url, fileSystemRepresentation];
                if raw.is_null() {
                    return None;
                }
                let actual = Path::new(OsStr::from_bytes(CStr::from_ptr(raw).to_bytes()));
                let pid: i32 = msg_send![app, processIdentifier];
                (pid > 0 && actual.canonicalize().ok()? == expected).then_some(pid as u32)
            })();
            let _ = tx.send(result);
        });
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let config: *mut AnyObject = msg_send![class!(NSWorkspaceOpenConfiguration), configuration];
        let url: *mut AnyObject = msg_send![class!(NSURL),fileURLWithFileSystemRepresentation:bytes.as_ptr(), isDirectory:Bool::YES, relativeToURL:std::ptr::null::<AnyObject>()];
        ensure!(
            !workspace.is_null() && !url.is_null() && !config.is_null(),
            "Cannot open application."
        );
        check()?;
        let _: () = msg_send![workspace,openApplicationAtURL:url,configuration:config,completionHandler:&*completed];
        Ok::<_, anyhow::Error>(())
    })?;
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        check()?;
        ensure!(!crate::interrupted(), "Cancelled");
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(pid)) => return Ok(pid),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
    bail!("Open was requested but the application identity could not be verified.")
}

#[cfg(not(target_os = "macos"))]
fn open_app(_: &Path, _: impl Fn() -> Result<()>) -> Result<u32> {
    bail!("Open requires macOS.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn rejects_other_schemes_and_hidden_authorities() -> Result<()> {
        for target in [
            "file:///tmp/test",
            "javascript:test",
            "-a",
            "../App",
            "app /tmp/Test.app",
            "folder ..",
            "https:///",
            "https://user:password@example.org",
            "https://example.org%40localhost",
            "https://example.org:99999",
            "https://example.org\\@localhost",
            "https://example.org --args",
            "https://example.org\nopen Terminal",
        ] {
            assert!(
                Launch::parse(&format!("open {target}")).is_err(),
                "{target}"
            );
        }
        assert!(Launch::parse("press Blue")?.is_none());
        let url = "https://example.org/a?b=1&c=2#anchor";
        let command = Launch::parse(&format!("Open {url}"))?.unwrap();
        assert!(command.description().contains(url));
        command.verify()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn resolves_stock_application_without_opening_it() -> Result<()> {
        let launch = Launch::parse("Open app TextEdit")?.unwrap();
        assert!(
            launch
                .description()
                .contains("/System/Applications/TextEdit.app")
        );
        launch.verify()
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "uses Launch Services and Swift to open only a temporary, self-closing fixture"]
    fn live_open_verifies_the_owned_bundle_and_pid() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let app = root.join("Flow Launch Check.app");
        let exe = app.join("Contents/MacOS/LaunchCheck");
        fs::create_dir_all(exe.parent().unwrap())?;
        let plist = include_str!("../../../desktop/Practice/Info.plist")
            .replace("Flow Practice", "Flow Launch Check")
            .replace("FlowPractice", "LaunchCheck")
            .replace(
                "app.aihq.flow.practice",
                &format!("app.aihq.flow.launchcheck{}", std::process::id()),
            )
            .replace(
                "<key>LSUIElement</key><true/>",
                "<key>LSUIElement</key><false/>",
            );
        fs::write(app.join("Contents/Info.plist"), plist)?;
        let source = root.join("main.swift");
        fs::write(
            &source,
            r#"
import AppKit
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let window = NSWindow(contentRect: NSRect(x:0, y:0, width:300, height:100), styleMask:[.titled], backing:.buffered, defer:false)
window.title = "Flow launch check"
let dir = Bundle.main.bundleURL.deletingLastPathComponent()
try String(getpid()).write(to:dir.appendingPathComponent("pid"), atomically:true, encoding:.utf8)
window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
DispatchQueue.main.asyncAfter(deadline: .now() + 5) { exit(0) }
app.run()
"#,
        )?;
        ensure!(
            Command::new("/usr/bin/swiftc")
                .arg(&source)
                .arg("-o")
                .arg(&exe)
                .status()?
                .success()
        );
        ensure!(
            Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(&app)
                .status()?
                .success()
        );
        let launch = installed("Flow Launch Check", std::slice::from_ref(&root))?;
        let opened = launch.execute();
        let marker = root.join("pid");
        assert!(
            opened.is_ok() || marker.is_file(),
            "Launch Services did not start the fixture"
        );
        let pid = opened?;
        for _ in 0..40 {
            if marker.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(fs::read_to_string(marker)?, pid.to_string());
        Ok(())
    }

    #[test]
    fn pins_reviewed_app_and_rejects_substitutions() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let path = root.join("Test App.app");
        let exe = path.join(if cfg!(windows) {
            "Contents/MacOS/Test.exe"
        } else {
            "Contents/MacOS/Test"
        });
        fs::create_dir_all(exe.parent().unwrap())?;
        fs::write(path.join("Contents/Info.plist"), "fixture")?;
        fs::write(&exe, "fixture")?;
        #[cfg(unix)]
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
        let roots = [root.clone()];
        let launch = installed("test app", &roots)?;
        assert!(launch.description().contains(&format!("{path:?}")));
        launch.verify()?;
        fs::rename(&exe, path.join("original"))?;
        fs::write(&exe, "replacement")?;
        #[cfg(unix)]
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
        assert!(launch.verify().is_err());
        #[cfg(unix)]
        symlink(tmp.path(), root.join("Other.app"))?;
        assert!(installed("Other", &roots).is_err());
        Ok(())
    }

    #[test]
    fn pins_folder_but_allows_contents_to_change() -> Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("Downloads");
        fs::create_dir(&path)?;
        let launch = folder(home.path(), "downloads")?;
        fs::write(path.join("example"), "fixture")?;
        launch.verify()?;
        fs::rename(&path, home.path().join("old"))?;
        fs::create_dir(path)?;
        assert!(launch.verify().is_err());
        Ok(())
    }
}
