"""Stage aggregate usage and the separate local Home preview command."""

import shutil
from pathlib import Path


def stage(dest):
    src = dest / "src"
    path = src / "windows.rs"
    text = path.read_text(encoding="utf-8")
    for before, after in (
        ("pub(crate) mod app;", "mod flow_usage;\npub(crate) mod app;"),
        ("enum Command {", "enum Command {\n    #[command(hide = true)]\n    FlowRecent,\n"
         "    #[command(hide = true)]\n    FlowUsage { since: u64, id: u64 },"),
        ("    if let Command::Control(command) = command {",
         "    if let Command::FlowRecent = command { return flow_usage::recent(); }\n"
         "    if let Command::FlowUsage { since, id } = command {\n"
         "        return flow_usage::report(since, id);\n"
         "    }\n    if let Command::Control(command) = command {"),
        ("Command::Control(_) => unreachable!", "Command::Control(_) | Command::FlowUsage { .. } | Command::FlowRecent => unreachable!"),
    ):
        if text.count(before) != 1:
            raise ValueError("Unexpected Windows usage boundary")
        text = text.replace(before, after)
    path.write_text(text, encoding="utf-8", newline="\n")
    shutil.copyfile(Path(__file__).with_suffix(".rs"), src / "windows/flow_usage.rs")
