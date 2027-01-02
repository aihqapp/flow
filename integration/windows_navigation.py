"""Connect the workspace and the native Windows settings window in staging."""
from pathlib import Path


def stage(dest: Path) -> None:
    src = dest / "src"
    # Extend only the Windows host's existing authenticated window command.
    # Selection goes through the same visibility and policy checks as the sidebar.
    edits = {
        "control.rs": [
            ("pub enum Pane {\n    Settings,", """pub enum Pane {
    Output,
    Shortcuts,
    Annotate,
    Labs,
    WhatsNew,
    Settings,"""),
        ],
        "rune_ui.rs": [
            ("    let dark = crate::labs::window_dark(&ui.settings.labs, cx.system_dark());",
             """    let dark = crate::labs::window_dark(&ui.settings.labs, cx.system_dark());
    #[cfg(target_os = "windows")]
    let dark = crate::windows::rune::workspace_dark().unwrap_or(dark);"""),
            ("""        .hover_motion_within(Anim::INSTANT, Anim::INSTANT)
        .child(sidebar(ui, p, cx))
        .child(panel);""", """        .hover_motion_within(Anim::INSTANT, Anim::INSTANT);
    #[cfg(target_os = "windows")]
    let window = if crate::windows::rune::settings_window_embedded() {
        window
    } else {
        window.child(sidebar(ui, p, cx))
    };
    #[cfg(not(target_os = "windows"))]
    let window = window.child(sidebar(ui, p, cx));
    let window = window.child(panel);"""),
            ("pub(crate) fn show(ui: &mut Ui, destination: Destination, tx: &mut Tx) {",
             """pub(crate) fn show(ui: &mut Ui, destination: Destination, tx: &mut Tx) {
    let _ = show_checked(ui, destination, tx);
}

pub(crate) fn show_checked(ui: &mut Ui, destination: Destination, tx: &mut Tx) -> bool {"""),
            ("    if pane.shown(ui) {\n        ui.select_pane(pane, tx);\n    }\n    match destination {",
             """    if !pane.shown(ui) { return false; }
    ui.select_pane(pane, tx);
    match destination {"""),
            ("            scrawl::routing_rules::open(ui);\n        }\n        _ => {}\n    }\n}",
             """            scrawl::routing_rules::open(ui);
        }
        _ => {}
    }
    ui.pane == pane && !ui.labs_open
}"""),
            ("pub(crate) enum Destination {", """pub(crate) enum Destination {
    Output,
    Shortcuts,
    Annotate,
    Labs,
    WhatsNew,"""),
            ("Some(Named::Models) => Destination::Models,", """Some(Named::Models) => Destination::Models,
        Some(Named::Output) => Destination::Output,
        Some(Named::Shortcuts) => Destination::Shortcuts,
        Some(Named::Annotate) => Destination::Annotate,
        Some(Named::Labs) => Destination::Labs,
        Some(Named::WhatsNew) => Destination::WhatsNew,"""),
            ("let pane = match &destination {", """let pane = match &destination {
        Destination::Output => Pane::Output,
        Destination::Shortcuts => Pane::Shortcuts,
        Destination::Annotate => Pane::Annotate,
        Destination::WhatsNew => Pane::WhatsNew,
        Destination::Labs => {
            ui.close_dialogs();
            labs::open(ui, tx);
            return ui.labs_open;
        }"""),
        ],
        "windows/rune.rs": [
            ("/// Blends the native title bar into the window:", """\
// Read the workspace theme only while hosted. Never write the user's Labs
// preference when switching screens or opening standalone settings.
pub(crate) fn workspace_dark() -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetPropW;
    if !settings_window_embedded() {
        return None;
    }
    let hwnd = TITLED_WINDOW.load(Ordering::Relaxed);
    match unsafe { GetPropW(hwnd, windows_sys::core::w!("Flow.Workspace.Theme")) } as usize {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

pub(crate) fn settings_window_embedded() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_CHILD};

    let hwnd = TITLED_WINDOW.load(Ordering::Relaxed);
    !hwnd.is_null() && unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD != 0 }
}

/// Blends the native title bar into the window:"""),
            ("    if message == WM_NCDESTROY {", """    if message == WM_NCDESTROY {
        let _ = TITLED_WINDOW.compare_exchange(
            hwnd, std::ptr::null_mut(), Ordering::Relaxed, Ordering::Relaxed,
        );"""),
            ("    let settings = launch.settings;", """    let settings = launch.settings;
    FLOW_HOME_READY.store(settings_error.is_none(), Ordering::Release);"""),
            ("""        window.open();
        window.update(move |ui, tx| {
            crate::rune_ui::show(ui, crate::rune_ui::destination(pane), tx);
        });
        Ok(())""", """        let (sender, reply) = mpsc::sync_channel(1);
        window.update(move |ui, tx| {
            let selected = crate::rune_ui::show_checked(ui, crate::rune_ui::destination(pane), tx);
            let _ = sender.send(selected);
        });
        match reply.recv_timeout(Duration::from_secs(5)) {
            Ok(true) => {
                if !settings_window_embedded() {
                    window.open();
                }
                Ok(())
            }
            Ok(false) => Err(ControlError::new("unsupported", "This pane is not available")),
            Err(_) => Err(ControlError::new("unavailable", "The window did not answer")),
        }"""),
            ("let tray = match added_tray {", """// Never replace onboarding, a settings load error or an explicit hidden launch.
    let start_hidden = start_hidden
        || (added_tray.is_ok() && settings_error.is_none() && Workspace::welcome());
    let tray = match added_tray {"""),
            ("        relaunch.open();", """        if !Workspace::welcome() {
            relaunch.open();
        }"""),
            ("rune::TrayEvent::Activate { .. } => window.open(),", """rune::TrayEvent::Activate { .. } => {
            if !Workspace::welcome() { window.open(); }
        }"""),
        ],
    }
    # The same two launchers appear in the standard and alternate General views.
    for page in ("general/page.rs", "general/page_v2.rs"):
        edits["rune_ui/" + page] = [
            ('let mut content = controls::page(p, "content")', """let mut content = controls::page(p, "content")
        .child(crate::rune_ui::general::flow_preferences(p))""")
        ]
    edits["rune_ui/general.rs"] = [
        ("mod page;", """mod page;

pub(super) fn flow_preferences(p: Paint) -> El {
    use crate::windows::rune::Workspace;
    card(p, "flow-assistant", vec![
        icon_row(p, "flow-provider", &SPARKLES, "AI provider", None,
            quiet_button(p, "select-provider", "Choose…", "Choose AI provider", |_| Workspace::Provider.open())),
        icon_row(p, "flow-reply-voice", &SPEAKER, "Reply voice",
            Some("Choose a Windows voice for spoken replies."),
            quiet_button(p, "select-voice", "Choose…", "Choose reply voice", |_| Workspace::ReplyVoice.open())),
    ])
}""")
    ]
    for relative, replacements in edits.items():
        path = src / relative
        source = path.read_text(encoding="utf-8")
        for old, new in replacements:
            if source.count(old) != 1:
                raise ValueError(f"Unexpected Windows navigation boundary in {relative}: {old}")
            source = source.replace(old, new)
        path.write_text(source, encoding="utf-8", newline="\n")
