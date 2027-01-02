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
    Labs,
    WhatsNew,
    Settings,"""),
        ],
        "rune_ui.rs": [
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
    Labs,
    WhatsNew,"""),
            ("Some(Named::Models) => Destination::Models,", """Some(Named::Models) => Destination::Models,
        Some(Named::Output) => Destination::Output,
        Some(Named::Labs) => Destination::Labs,
        Some(Named::WhatsNew) => Destination::WhatsNew,"""),
            ("let pane = match &destination {", """let pane = match &destination {
        Destination::Output => Pane::Output,
        Destination::WhatsNew => Pane::WhatsNew,
        Destination::Labs => {
            ui.close_dialogs();
            labs::open(ui, tx);
            return ui.labs_open;
        }"""),
        ],
        "windows/rune.rs": [
            ("    let settings = launch.settings;", """    let settings = launch.settings;
    FLOW_HOME_READY.store(settings_error.is_none(), Ordering::Release);"""),
            ("""        window.update(move |ui, tx| {
            crate::rune_ui::show(ui, crate::rune_ui::destination(pane), tx);
        });
        Ok(())""", """        let (sender, reply) = mpsc::sync_channel(1);
        window.update(move |ui, tx| {
            let selected = crate::rune_ui::show_checked(ui, crate::rune_ui::destination(pane), tx);
            let _ = sender.send(selected);
        });
        match reply.recv_timeout(Duration::from_secs(5)) {
            Ok(true) => Ok(()),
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
    for relative, replacements in edits.items():
        path = src / relative
        source = path.read_text(encoding="utf-8")
        for old, new in replacements:
            if source.count(old) != 1:
                raise ValueError(f"Unexpected Windows navigation boundary in {relative}: {old}")
            source = source.replace(old, new)
        path.write_text(source, encoding="utf-8", newline="\n")
