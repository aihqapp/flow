"""Connect the staged Windows voice host to its bundled Flow workspace."""

import os
from pathlib import Path
import subprocess


def voice(dest: Path) -> None:
    """Use Flow's pause slicing and playback boundary with the Windows service."""
    here = Path(__file__).resolve().parent
    subprocess.run(
        ["git", "apply", "--no-index", "--whitespace=error", "-"],
        input=(here / "windows-voice.patch").read_bytes().replace(b"\r\n", b"\n"),
        # Prevent Git from silently filtering paths relative to a parent checkout.
        env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(dest.resolve().parent)),
        cwd=dest,
        check=True,
    )
    if "/dictations/watch-speech" not in (dest / "src/local_api.rs").read_text(encoding="utf-8"):
        raise ValueError("Flow Windows voice patch did not apply")
    source = (here / "flow_voice_chat.rs").read_text(encoding="utf-8")
    # The Mac recognition worker above this impl is AppKit-host specific.
    shared = source[source.index("impl DictationCapture {"):]
    imports = source[:source.index("use crate::parakeet")].replace(", audio::DictationAudio", "").replace(
        "context::ContextSnapshot, ", ""
    )
    onset = next(line for line in source.splitlines() if line.startswith("const ONSET_WINDOWS:"))
    (dest / "src/dictation/voice_chat.rs").write_text(
        imports + onset + "\n\n" + shared, encoding="utf-8", newline="\n"
    )



_WINDOWS = r'''
#[derive(Clone, Copy)]
pub(crate) enum Workspace {
    Ask,
    Computer,
    Float,
    Google,
}

impl Workspace {
    fn launch(self) -> std::io::Result<()> {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

        let exe = std::env::current_exe()?.with_file_name("FlowWorkspace.exe");
        let info = exe.symlink_metadata()?;
        if !info.is_file() || info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::Error::other("Invalid Flow workspace executable"));
        }
        let mode = match self {
            Self::Ask => "ask",
            Self::Computer => "computer",
            Self::Float => "float",
            Self::Google => "google",
        };
        // The workspace owns its window lifetime independently of the voice tray.
        let _workspace = std::process::Command::new(&exe)
            .current_dir(exe.parent().expect("absolute executable path"))
            .arg(mode)
            .spawn()?;
        Ok(())
    }

    pub(crate) fn open(self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows_sys::core::w;

        if let Err(error) = self.launch() {
            tracing::warn!(%error, "Could not open Flow workspace");
            // SAFETY: Both strings are static, NUL-terminated UTF-16 literals.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    w!("Could not open the workspace. Repair your Flow installation and try again."),
                    w!("Flow"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
    }
}

fn flow_menu(view: &TrayView) -> Vec<rune::TrayItem> {
    use rune::TrayItem;

    let mut items = vec![
        TrayItem::action("flow-ask", "Flow Ask"),
        TrayItem::action("flow-computer", "Computer Use"),
        TrayItem::action("flow-float", "Start on desktop"),
        TrayItem::action("flow-google", "Google sync"),
        TrayItem::Separator,
    ];
    items.extend(view.menu());
    items
}

'''


def stage(dest: Path) -> None:
    src = dest / "src"
    if not (src / "flow_profile.rs").is_file():
        raise ValueError("Expected a staged Flow host")

    voice(dest)
    sidebar = src / "rune_ui/sidebar.rs"
    host = src / "windows/rune.rs"
    changes = {}
    for path, marker, count, replacement in [
        (sidebar, '    let nav = lists::source_list(col().key("nav"))', 1, '''    use crate::windows::rune::Workspace;
    let nav = lists::source_list(col().key("nav"))
        .child(nav_slot(p, "nav-ask", &icons::SPARKLES, "Flow Ask", false, |_, _| {
            Workspace::Ask.open();
        }))
        .child(nav_slot(p, "nav-computer", &icons::HAND, "Computer Use", false, |_, _| {
            Workspace::Computer.open();
        }))
        .child(nav_slot(p, "nav-google", &icons::SPARKLES, "Google sync", false, |_, _| {
            Workspace::Google.open();
        }))'''),
        # Both tray creation and subsequent recording/model updates rebuild the menu.
        (host, "view.menu()", 2, "flow_menu(&view)"),
        (host, "fn create_tray(", 1, _WINDOWS + "fn create_tray("),
        (host, "        rune::TrayEvent::Menu(id) => match TrayCommand::from_id(&id) {", 1, '''        rune::TrayEvent::Menu(id) if id == "flow-ask" => Workspace::Ask.open(),
        rune::TrayEvent::Menu(id) if id == "flow-computer" => Workspace::Computer.open(),
        rune::TrayEvent::Menu(id) if id == "flow-float" => Workspace::Float.open(),
        rune::TrayEvent::Menu(id) if id == "flow-google" => Workspace::Google.open(),
        rune::TrayEvent::Menu(id) => match TrayCommand::from_id(&id) {'''),
    ]:
        if path not in changes:
            changes[path] = path.read_text(encoding="utf-8")
        if changes[path].count(marker) != count:
            raise ValueError(f"Unexpected Windows workspace integration point in {path}: {marker}")
        changes[path] = changes[path].replace(marker, replacement)

    for path, source in changes.items():
        path.write_text(source, encoding="utf-8", newline="\n")
