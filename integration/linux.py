"""Linux identity changes for the verified, exported Flow Voice host only."""

from pathlib import Path


def stage(dest: Path) -> None:
    src = dest / "src"
    if (
        not (src / "flow_profile.rs").is_file()
        or dest.resolve()
        == (Path(__file__).resolve().parents[1] / "upstream/hex").resolve()
    ):
        raise ValueError("Expected an isolated Flow staging directory")

    def edit(name, *pairs):
        path = src / name
        text = path.read_text(encoding="utf-8")
        for before, after in pairs:
            if before not in text:
                raise ValueError(f"Unexpected Linux source in {name}: {before}")
            text = text.replace(before, after)
        path.write_text(text, encoding="utf-8", newline="\n")

    # Flow never adopts an upstream installation, probes a shim on PATH,
    # or runs the upstream updater, even outside the package build script.
    edit(
        "linux.rs",
        ('name = "hex"', 'name = "FlowVoice"'),
        ("`hex ", "`FlowVoice "),
        (
            """    // 2.3.1's updater installed this build into its own folder.
    if matches!(
        command,
        Command::App { .. } | Command::Service { embedded: false }
    ) && crate::updater::legacy::take_over()
    {
        return Ok(());
    }
""",
            "",
        ),
    )
    edit(
        "updater.rs",
        ("let method = platform::method();", "let method = Method::Source;"),
    )
    edit("control/cli/completions.rs", ('command, "hex",', 'command, "FlowVoice",'))
    edit(
        "linux/service.rs",
        ("hex.service", "flow-voice.service"),
        ("HEX_SYSTEMD_UNIT", "FLOW_SYSTEMD_UNIT"),
        ("HEX_APPLICATION_SUPPORT_DIR", "FLOW_ENGINE_DIR"),
        ('data.join("hex")', 'data.join("aihqapp/flow/engine")'),
    )
    app_id = "app.aihq.flow.voice"
    # The old and current IDs are both used by cleanup code, including KDE
    # action removal. Neither may identify another product.
    entries = [
        ("anomaly.hex", app_id),
        ("hex.desktop", "flow-voice.desktop"),
        ("X-Hex-Managed", "X-Flow-Voice-Managed"),
        ("Name=Hex", "Name=Flow Voice"),
    ]
    edit("linux/portal.rs", *entries, ('"hex"', '"flow-voice"'))
    edit(
        "linux/login_item.rs",
        *entries,
        ("hex.service", "flow-voice.service"),
        ('.join("current").join("hex")', '.join("current").join("FlowVoice")'),
        ("Ok(shim(&executable).unwrap_or(executable))", "Ok(executable)"),
    )
    edit(
        "linux/gnome_shortcuts.rs", ('"hex-', '"flow-voice-'), ('"Hex:', '"Flow Voice:')
    )
    edit(
        "linux/tray.rs",
        ('TraySpec::new("hex", "Hex",', f'TraySpec::new("{app_id}", "Flow Voice",'),
    )
    edit(
        "linux/input/route.rs",
        ('STREAM_NAME: &str = "hex"', 'STREAM_NAME: &str = "flow-voice"'),
    )
    # Keep the embedded PNGs and their provenance intact, changing only
    # the icon installation names and include paths in this staging tree.
    edit("linux/icons.rs", ("anomaly.hex", app_id))
    icons = list(
        (dest / "packaging/linux/icons").glob("hicolor/*/apps/anomaly.hex.png")
    )
    if len(icons) != 8:
        raise ValueError("Incomplete Linux icon set")
    for icon in icons:
        icon.rename(icon.with_name(f"{app_id}.png"))
