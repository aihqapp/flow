#![cfg(unix)]

mod support;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use support::{Reply, init_repo, interact};
use tempfile::TempDir;

fn script(dir: &Path, name: &str, body: &str) {
    let file = dir.join(name);
    fs::write(&file, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("sample clip.wav"), b"synthetic fixture").unwrap();
    script(
        dir.path(),
        "hex",
        r#"
[ "$#" = 3 ] && [ "$1" = transcribe ] && [ "$2" = --json ] || exit 1
[ "$3" = "$HOME/sample clip.wav" ]
echo '{"version":6,"status":"transcript","text":"Click the blue button."}'
"#,
    );
    script(
        dir.path(),
        "codex",
        r#"
echo called >> "$HOME/calls"
[ "$1" = exec ]
while [ "$1" != --output-last-message ]; do shift; done
/bin/cat > "$HOME/question"
echo "Fixture answer" > "$2"
echo private-trace >&2
"#,
    );
    dir
}

fn run<'a>(dir: &TempDir, args: &[&str], input: impl Into<Reply<'a>>, success: bool) -> String {
    let root = dir.path().canonicalize().unwrap();
    let output = interact(
        Command::new(env!("CARGO_BIN_EXE_flow"))
            .current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("HEX_APPLICATION_SUPPORT_DIR", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .args(args),
        input.into(),
    );
    let messages = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.success(), success, "{messages}");
    assert!(!messages.contains("private-trace"));
    messages
}

#[test]
fn simulated_click_requires_explicit_approval_even_for_audio() {
    let dir = fixture();
    let args = ["computer", "--audio", "sample clip.wav"];
    for reply in ["", "yes\n", "deny\n", "approve\n", "approve all\n"] {
        let output = run(&dir, &args, reply, true);
        assert!(output.contains("blue button"));
        assert!(!output.contains("click count"));
    }
    let output = run(&dir, &args, Reply::Confirm("approve"), true);
    assert_eq!(output.matches("click count").count(), 1);
    assert!(!dir.path().join("calls").exists());
}

#[test]
fn unsupported_or_failed_transcription_keeps_diagnostics_private() {
    let dir = fixture();
    for response in [
        r#"echo '{"version":99,"status":"transcript","text":"Click the blue button.","detail":"private-trace"}'"#,
        r#"echo '{"version":6,"status":"error","text":"private-trace"}'"#,
        "echo private-trace >&2; exit 1",
    ] {
        script(dir.path(), "hex", response);
        let output = run(&dir, &["computer", "--audio", "sample clip.wav"], "", false);
        assert!(!output.contains("click count"));
    }
}

#[test]
fn ask_requires_workspace_trust_and_review_of_audio() {
    let dir = fixture();
    init_repo(dir.path());
    let calls = dir.path().join("calls");
    let question = dir.path().join("question");
    run(&dir, &["ask", "--repo", ".", "--text", "Where?"], "", false);
    let audio = [
        "ask",
        "--repo",
        ".",
        "--trust-repo",
        "--audio",
        "sample clip.wav",
    ];
    let preview = run(&dir, &audio, "", true);
    assert!(preview.contains("Click the blue button."));
    run(&dir, &audio, "send\n", true);
    assert!(!calls.exists());

    let answer = run(&dir, &audio, Reply::Confirm("send"), true);
    assert!(answer.contains("Fixture answer"));
    assert!(!answer.contains("click count"));
    assert!(
        fs::read_to_string(&question)
            .unwrap()
            .contains("Click the blue button.")
    );
    let text = ["ask", "--repo", ".", "--trust-repo", "--text", "Where?"];
    assert!(run(&dir, &text, "", true).contains("Fixture answer"));
    assert!(fs::read_to_string(question).unwrap().contains("Where?"));
    assert_eq!(fs::read_to_string(calls).unwrap(), "called\ncalled\n");
}

#[test]
fn piped_voice_request_stops_before_desktop_discovery() {
    let dir = fixture();
    let output = run(&dir, &["computer", "--voice"], "", false);
    assert!(
        output.contains("--voice needs an interactive terminal"),
        "{output}"
    );
}
