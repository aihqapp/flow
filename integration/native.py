"""Stage the pinned voice host without touching a user installation."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


def replace(path, before, after):
    source = path.read_text(encoding="utf-8")
    if before not in source:
        raise ValueError(f"Unexpected source in {path}: {before}")
    path.write_text(source.replace(before, after), encoding="utf-8", newline="\n")


def windows(dest):
    src = dest / "src"
    # Capture requests run on the main UI thread. The MSVC default reserve
    # overflows in unoptimized builds before the first Ask recording starts.
    anchor = 'println!("cargo:rerun-if-env-changed=VULKAN_SDK");'
    replace(dest / "build.rs", anchor,
            anchor + '\n            println!("cargo:rustc-link-arg-bin=hex=/STACK:8388608");')
    # Reuse only the Mac mode schema and processor changes. In particular
    # don't change recording retention or enable the writing style lab.
    recording = Path("integration/recording.patch").read_bytes().replace(b"\r\n", b"\n")
    styles = [part for part in re.split(rb"(?m)(?=^--- a/)", recording)
              if part.startswith((b"--- a/src/app_settings/dictation_processing.rs\n",
                                  b"--- a/src/dictation/processor.rs\n"))]
    if len(styles) != 2:
        raise ValueError("Missing Flow writing style patches")
    subprocess.run(
        ["git", "apply", "--no-index", "--whitespace=error", "-"],
        input=b"".join(styles),
        # Prevent Git from silently filtering paths relative to a parent checkout.
        env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(dest.resolve().parent)),
        cwd=dest,
        check=True,
    )
    replace(
        src / "dictation/processor.rs",
        "    pub(crate) fn style_for(&self,",
        '    #[cfg(target_os = "macos")]\n    pub(crate) fn style_for(&self,',
    )
    replace(
        src / "dictation/processor.rs",
        "    fn the_dictation_style_writes_a_dictation_and_leaves_typed_text_and_the_api_alone() {",
        """    fn voice_mode_style_overrides_only_enabled_dictation() {
        use crate::app_settings::DictationStyle::{Casual, Verbatim};
        let settings = serde_json::from_str(r#"{
            "modes":[{"name":"Editor","applications":["zed"],"flow_style":"casual"}]
        }"#).unwrap();
        let profiles = Profiles::from_settings(&settings);
        let said = "Um, I'll call Ravi.";
        let run = |app, style, source, paste| {
            profiles.process_cancellable_inner(
                said, "en", &context(app, None), &AtomicBool::new(false), source, None, paste,
                DictationLabs { dictation_style: style, ..DictationLabs::default() },
            ).text
        };
        assert_eq!(run("zed", Some(Verbatim), Source::Dictation, true), "i'll call Ravi");
        assert_eq!(run("other", Some(Verbatim), Source::Dictation, true), said);
        assert_eq!(run("zed", None, Source::Dictation, true), said);
        assert_eq!(run("zed", Some(Casual), Source::TypedText, true), said);
        assert_eq!(run("zed", Some(Casual), Source::Dictation, false), said);
    }

    #[test]
    fn the_dictation_style_writes_a_dictation_and_leaves_typed_text_and_the_api_alone() {""",
    )
    subprocess.run(
        ["git", "apply", "--no-index", "--whitespace=error", "-"],
        input=Path("integration/media.patch").read_bytes().replace(b"\r\n", b"\n"),
        # Prevent Git from silently filtering paths relative to a parent checkout.
        env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(dest.resolve().parent)),
        cwd=dest,
        check=True,
    )
    # A failed GPU marker lookup reports a profile error through eyre.
    # Install the hook once, before this optional probe can initialize it.
    replace(src / "windows.rs", "    color_eyre::install()?;\n", "")
    replace(
        src / "main.rs",
        "    windows::attach_parent_console();",
        "    windows::attach_parent_console();\n    color_eyre::install()?;",
    )
    replace(src / "control/cli/completions.rs", 'command, "hex",', 'command, "FlowVoice.exe",')
    replace(src / "windows.rs", "`hex ", "`FlowVoice.exe ")
    replace(src / "windows.rs", "Hex over its owner-only pipe", "Flow Voice over its owner-only pipe")
    replace(src / "windows.rs", "3 Hex isn't running", "3 Flow Voice isn't running")
    shutil.copyfile("src/private_fs.rs", src / "private_fs.rs")
    replace(
        src / "main.rs",
        "mod app_paths;",
        "mod app_paths;\n#[cfg(windows)]\nmod private_fs;",
    )
    replace(
        dest / "Cargo.toml",
        '  "Win32_Security",',
        '  "Win32_Security", "Win32_Security_Authorization",',
    )
    replace(
        src / "app_paths.rs",
        'PathBuf::from(local).join("hex")',
        'PathBuf::from(local).join("aihqapp/flow/engine")',
    )
    replace(
        src / "app_paths.rs",
        'std::env::var_os("HEX_APPLICATION_SUPPORT_DIR")',
        "std::env::var_os(flow_profile::OVERRIDE)",
    )
    # The host and helper must agree on the owner from first launch, even
    # when the process token defaults to the Administrators group.
    replace(
        src / "app_paths.rs",
        "Ok(flow_profile::directory()?)",
        """let root = flow_profile::directory()?;
    crate::private_fs::create_dir_all(&root)?;
    Ok(root)""",
    )
    replace(
        src / "local_api/discovery.rs",
        "let mut file = options.open(&temporary)?;",
        """#[cfg(windows)]
        let mut file = crate::private_fs::create_new(&temporary)?;
        #[cfg(unix)]
        let mut file = options.open(&temporary)?;""",
    )
    replace(
        src / "updater.rs",
        "let method = platform::method();",
        "let method = Method::Source;",
    )
    service = src / "desktop/opencode_service"
    replace(service / "wsl.rs", '.join("hex")', '.join("aihqapp/flow/engine")')
    for path in [service / "wsl.rs", service.with_suffix(".rs")]:
        replace(path, ".local/share/hex/opencode", ".local/share/aihqapp/flow/engine/opencode")
    app = src / "windows/app.rs"
    replace(app, "anomaly.hex.app", "app.aihq.flow.voice")
    replace(app, 'data.join("hex")', 'data.join("aihqapp/flow/engine")')
    replace(app, "HEX_APPLICATION_SUPPORT_DIR", "FLOW_ENGINE_DIR")
    replace(
        src / "windows/login_item.rs",
        'VALUE_NAME: &str = "Hex"',
        'VALUE_NAME: &str = "Flow Voice"',
    )
    replace(src / "windows/login_item.rs", "hex.exe", "FlowVoice.exe")
    replace(
        src / "windows/rune.rs",
        'TraySpec::new("hex", "Hex", icon)',
        'TraySpec::new("app.aihq.flow.voice", "Flow Voice", icon)',
    )
    replace(src / "windows.rs", 'name = "hex"', 'name = "FlowVoice"')
    replace(src / "windows.rs", "Local Hex dictation", "Local Flow Voice dictation")
    replace(
        src / "windows.rs",
        """    // 2.3.1's updater installed this build into its own folder.
    if matches!(command, Command::App { .. }) && crate::updater::legacy::take_over() {
        return Ok(());
    }
""",
        "",
    )
    for key, old, new in [
        ("ProductName", "Hex", "Flow Voice"),
        ("FileDescription", "Hex", "Flow Voice"),
        ("InternalName", "hex", "FlowVoice"),
        ("OriginalFilename", "hex.exe", "FlowVoice.exe"),
    ]:
        replace(dest / "build.rs", f'VALUE "{key}", "{old}"', f'VALUE "{key}", "{new}"')


def stage(dest):
    subprocess.run([sys.executable, "integration/export.py", dest], check=True)
    patch = b"".join(
        Path("integration", name).read_bytes().replace(b"\r\n", b"\n")
        for name in ("identity.patch", "hud.patch")
    )
    subprocess.run(
        ["git", "apply", "--no-index", "--whitespace=error", "-"],
        input=patch,
        # Prevent Git from silently filtering paths relative to a parent checkout.
        env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(dest.resolve().parent)),
        cwd=dest,
        check=True,
    )
    shutil.copyfile("src/hex/profile.rs", dest / "src/flow_profile.rs")
    if sys.platform == "win32":
        import workspace
        import windows_recovery
        import windows_usage

        windows(dest)
        workspace.stage(dest)
        windows_usage.stage(dest)
        windows_recovery.stage(dest)
    elif sys.platform == "linux":
        import linux

        linux.stage(dest)
    else:
        raise SystemExit("Use integration/stage.sh on macOS")
    replace(
        dest / "src/control/cli/launch.rs",
        "let legacy_handoff = crate::updater::legacy::will_take_over();",
        "let legacy_handoff = false;",
    )
    replace(
        dest / "src/updater.rs",
        '#[cfg(any(target_os = "linux", target_os = "windows"))]\npub mod legacy;',
        "",
    )
    import agents

    agents.stage(dest)
    command = "FlowVoice.exe" if sys.platform == "win32" else "FlowVoice"
    for path in [dest / "src/control/cli.rs", dest / "src" / ("windows.rs" if sys.platform == "win32" else "linux.rs")]:
        lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
        help_text = "".join(
            re.sub(r"\bHex\b", "Flow Voice", line).replace("`hex`", f"`{command}`").replace("`hex ", f"`{command} ")
            if line.lstrip().startswith("///") else line
            for line in lines
        )
        path.write_text(help_text, encoding="utf-8", newline="\n")
    for area in ["rune_ui", "desktop/i18n"]:
        for path in (dest / "src" / area).rglob("*.rs"):
            lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
            text = "".join(
                re.sub(r"\bHex\b", "Flow Voice", line)
                if '"' in line
                and not re.search(r"^\s*//|https?://|/Applications/", line)
                else line
                for line in lines
            )
            path.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    stage(Path(sys.argv[1]).resolve())
