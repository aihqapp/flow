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
            return;
        }"""),
        ],
        "windows/rune.rs": [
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
