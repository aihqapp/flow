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
    fs::create_dir(dir.path().join(".codex")).unwrap();
    fs::write(dir.path().join("sample clip.wav"), b"synthetic fixture").unwrap();
    script(
        dir.path(),
        "FlowVoice",
        r#"
[ "$#" = 3 ] && [ "$1" = transcribe ] && [ "$2" = --json ] || exit 1
[ "$3" = "$HOME/sample clip.wav" ]
[ "$FLOW_ENGINE_DIR" = "$HOME" ]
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
            .env("CODEX_HOME", root.join(".codex"))
            .env("FLOW_DATA_DIR", root.join("links"))
            .env("FLOW_ENGINE_DIR", &root)
            .env("FLOW_ENGINE_PATH", root.join("FlowVoice"))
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
        script(dir.path(), "FlowVoice", response);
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

#[test]
fn incomplete_native_requests_never_fall_back_to_simulation() {
    let dir = fixture();
    let missing = dir.path().join("missing");
    let path = missing.to_str().unwrap();
    for options in [
        vec!["--pid", "1"],
        vec!["--controller", path],
        vec!["--controller", path, "--pid", "0"],
        vec!["--controller", path, "--pid", "1"],
        vec!["--controller", "relative", "--pid", "1"],
    ] {
        let mut args = vec!["computer", "--text", "Click the blue button"];
        args.extend(options);
        let result = run(&dir, &args, "", false);
        assert!(!result.contains("Type approve") && !result.contains("click count"));
    }
}

#[test]
fn named_ask_reviews_audio_then_resumes_and_forgets_only_in_the_same_project() {
    let dir = fixture();
    let root = dir.path();
    init_repo(root);
    fs::create_dir(root.join("sub")).unwrap();
    script(
        root,
        "codex",
        r#"
[ "$1 $2" = 'exec --json' ]
while [ "$1" != --output-last-message ]; do shift; done
answer=$2
shift 2
id=01930000-1111-7222-aaaa-deadbeef0000
if [ -e "$HOME/calls" ]; then
    [ "$*" = "resume $id -" ]
else
    [ "$*" = "-" ]
fi
echo "$*" >> "$HOME/calls"
/bin/cat > "$HOME/question"
echo 'Fixture answer' > "$answer"
printf '{"type":"thread.started","thread_id":"%s"}\n' "$id"
echo '{"type":"turn.completed"}'
"#,
    );
    let args = [
        "ask",
        "--repo",
        ".",
        "--trust-repo",
        "--conversation",
        "review",
        "--audio",
        "sample clip.wav",
    ];
    run(&dir, &args, "deny\n", true);
    assert!(!root.join("calls").exists() && !root.join("links").exists());
    assert!(run(&dir, &args, Reply::Confirm("send"), true).contains("Fixture answer"));
    let list = ["conversations", "--repo", "."];
    assert_eq!(run(&dir, &list, "", true).trim(), "review");
    assert!(run(&dir, &["conversations", "--repo", "sub"], "", true).is_empty());
    let mut other = args;
    other[2] = "sub";
    assert!(run(&dir, &other, Reply::Confirm("send"), false).contains("another workspace"));
    run(
        &dir,
        &["conversations", "--repo", "sub", "--forget", "review"],
        "",
        false,
    );
    let followup = [
        "ask",
        "--repo",
        ".",
        "--trust-repo",
        "--conversation",
        "review",
        "--text",
        "Why?",
    ];
    assert!(run(&dir, &followup, "", true).contains("Fixture answer"));
    assert_eq!(
        fs::read_to_string(root.join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    run(
        &dir,
        &["conversations", "--repo", ".", "--forget", "review"],
        "",
        true,
    );
    assert!(run(&dir, &list, "", true).is_empty());
}

#[test]
fn packaged_speech_uses_only_its_sibling_and_private_profile() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let bin = root.join("Flow.app/Contents/MacOS");
    fs::create_dir_all(&bin).unwrap();
    let helper = bin.join("flow");
    fs::copy(env!("CARGO_BIN_EXE_flow"), &helper).unwrap();
    fs::write(root.join("fixture.wav"), b"test").unwrap();
    for decoy in ["hex", "FlowVoice"] {
        script(
            &root,
            decoy,
            r#"echo called > "$HOME/wrong-engine"; exit 1"#,
        );
    }
    let invoke = |exe: &Path, override_path: bool| {
        let mut command = Command::new(exe);
        command
            .current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("PATH", root.as_os_str())
            .args(["computer", "--audio", "fixture.wav"]);
        if override_path {
            command.env("FLOW_ENGINE_PATH", root.join("FlowVoice"));
        }
        interact(&mut command, Reply::Pipe("deny\n"))
    };
    assert!(
        !invoke(Path::new(env!("CARGO_BIN_EXE_flow")), false)
            .status
            .success()
    );
    assert!(!invoke(&helper, true).status.success());
    assert!(!root.join("wrong-engine").exists());
    script(
        &bin,
        "FlowVoice",
        r#"
[ "$1" = transcribe ] && [ "$2" = --json ]
[ -z "${FLOW_ENGINE_DIR+x}" ]
echo sibling > "$HOME/used-engine"
echo '{"version":6,"status":"transcript","text":"Click the blue button."}'
"#,
    );
    assert!(invoke(&helper, true).status.success());
    assert!(!root.join("wrong-engine").exists());
    assert_eq!(
        fs::read_to_string(root.join("used-engine")).unwrap(),
        "sibling\n"
    );
}
