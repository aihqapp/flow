//! Desktop protocol with disposable providers only.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn start(dir: &Path, request: Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("CODEX_HOME", dir)
        .env("FLOW_DATA_DIR", dir.join("links"))
        .env("FLOW_ENGINE_DIR", dir)
        .env("FLOW_ENGINE_PATH", std::env::current_exe().unwrap())
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    send(&mut child, request);
    child
}

fn send(child: &mut Child, request: Value) {
    writeln!(child.stdin.as_mut().unwrap(), "{request}").unwrap();
}

fn event(child: &mut Child) -> Value {
    let mut line = String::new();
    BufReader::with_capacity(1, child.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

fn finish(child: Child) -> Value {
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    fs::write(
        &path,
        format!("#!/bin/sh\nset -eu\necho private >&2\n{body}"),
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn ask_requires_current_identity_trust_and_valid_text() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let init = || {
        assert!(
            Command::new("git")
                .env_clear()
                .env("HOME", dir)
                .current_dir(dir)
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success()
        )
    };
    init();
    script(
        dir,
        "codex",
        r#"
cat > "$HOME/question"
while [ "$1" != --output-last-message ]; do shift; done
printf "Fixture answer" > "$2"
echo '{"type":"thread.started","thread_id":"01234567-0123-0123-0123-0123456789ab"}'
echo '{"type":"turn.completed"}'
"#,
    );
    let run = |request| finish(start(dir, request));
    let list = || run(json!({"op":"list","repo":dir}));
    let mut ask =
        json!({"op":"ask","repo":dir,"key":list()["key"],"trust":false,"text":"Question"});
    assert_eq!(run(ask.clone())["event"], "error");
    ask["trust"] = json!(true);
    ask["text"] = json!(" ");
    assert_eq!(run(ask.clone())["event"], "error");
    ask["text"] = json!("Question");
    fs::rename(dir.join(".git"), dir.join("old")).unwrap();
    init();
    assert_eq!(run(ask.clone())["event"], "error");
    assert!(!dir.join("question").exists());
    ask["key"] = list()["key"].clone();
    assert_eq!(
        run(ask.clone()),
        json!({"event":"answer","text":"Fixture answer"})
    );
    ask["conversation"] = json!("demo");
    let first = run(ask.clone());
    assert_eq!(first["event"], "answer");
    assert_eq!(first["thread"], "01234567-0123-0123-0123-0123456789ab");
    let saved = list();
    assert_eq!(saved["names"], json!(["demo"]));
    assert_eq!(saved["threads"], json!({"demo":first["thread"]}));
    assert!(
        fs::read_to_string(dir.join("question"))
            .unwrap()
            .ends_with("Question")
    );

    // A concurrent create, forget or replacement must stop before Codex.
    fs::remove_file(dir.join("question")).unwrap();
    assert_eq!(run(ask.clone())["event"], "error");
    ask["expected"] = saved["threads"]["demo"].clone();
    let link = dir.join("links/demo.json");
    let original = fs::read(&link).unwrap();
    fs::remove_file(&link).unwrap();
    assert_eq!(run(ask.clone())["event"], "error");
    let mut replacement: Value = serde_json::from_slice(&original).unwrap();
    replacement["thread"] = json!("abcdef01-0123-0123-0123-0123456789ab");
    fs::write(&link, replacement.to_string()).unwrap();
    fs::set_permissions(&link, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(list()["threads"]["demo"], replacement["thread"]);
    let rejected = run(ask.clone());
    assert_eq!(rejected["event"], "error");
    assert!(!rejected.to_string().contains("abcdef01"));
    assert!(!dir.join("question").exists());
    fs::write(&link, original).unwrap();
    assert_eq!(run(ask.clone()), first);

    script(dir, "codex", r#"touch "$HOME/running"; exec sleep 10"#);
    let child = start(dir, ask);
    let began = Instant::now();
    while !dir.join("running").exists() {
        assert!(began.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: This is our unreaped child.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
    assert_eq!(finish(child), json!({"event":"cancelled"}));
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[test]
fn only_a_fresh_review_can_press() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    script(
        dir,
        "peer",
        r#"
box='{"x":0,"y":0,"width":100,"height":100}'
window='{"pid":42,"window_id":17,"app_name":"Demo","bundle_id":"demo","title":"private","bounds":'$box'}'
root='{"role":"AXWindow","subrole":"AXStandardWindow","name":"private","ref":"c1","bounds":'$box'}'
button='{"role":"AXButton","name":"Blue","ref":"c2","enabled":true,"bounds":'$box'}'
id=0
while IFS= read -r line; do
    id=$((id+1))
    case "$line" in
        *health*) data='"ax_trusted":true' ;;
        *ax_windows*) data='"roots":['$window']' ;;
        *ax_snapshot*) data='"front_window":'$window',"outline":['$root','$button']' ;;
        *ax_press*) echo "$id" >> "$HOME/press"; data='"dispatched":true' ;;
        *) exit 1 ;;
    esac
    printf '{"id":%s,"ok":true,%s}\n' "$id" "$data"
done
"#,
    );
    let controller = dir.join("peer");
    let connected = finish(start(
        dir,
        json!({"op":"controller","controller":controller}),
    ));
    assert_eq!(connected["event"], "ready");
    let identity = connected["identity"].as_str().unwrap();
    let preview = || {
        let mut child = start(
            dir,
            json!({"op":"computer","controller":controller,"identity":identity,"pid":42,"text":"Click blue."}),
        );
        let review = event(&mut child);
        assert_eq!(review["event"], "preview");
        assert_eq!(
            review["text"],
            r#"Press "Blue" once in "Demo" (PID 42, window 17)?"#
        );
        let token = review["token"].as_str().unwrap().to_owned();
        (child, json!({"op":"approve","token":token}))
    };
    let (child, old) = preview();
    assert_eq!(finish(child)["event"], "cancelled");
    let (mut child, _) = preview();
    send(&mut child, old);
    assert_eq!(finish(child)["event"], "cancelled");
    let (mut child, current) = preview();
    assert!(!dir.join("press").exists());
    send(&mut child, current);
    assert_eq!(finish(child)["event"], "result");
    assert_eq!(fs::read_to_string(dir.join("press")).unwrap(), "8\n");

    script(dir, "replacement", r#"touch "$HOME/untrusted""#);
    fs::rename(dir.join("replacement"), &controller).unwrap();
    let rejected = finish(start(
        dir,
        json!({"op":"computer","controller":controller,"identity":identity,"pid":42,"text":"Click blue."}),
    ));
    assert_eq!(rejected["event"], "error");
    assert!(rejected["text"].as_str().unwrap().contains("Reconnect"));
    assert!(!dir.join("untrusted").exists());
}

#[test]
fn controller_change_during_health_check_requires_reconnection() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    script(
        dir,
        "peer",
        r#"
read -r line
mv "$HOME/peer" "$HOME/old"
cp "$HOME/old" "$HOME/peer"
echo '{"id":1,"ok":true,"ax_trusted":true}'
"#,
    );
    let rejected = finish(start(
        dir,
        json!({"op":"controller","controller":dir.join("peer")}),
    ));
    assert_eq!(rejected["event"], "error");
    assert!(rejected["text"].as_str().unwrap().contains("Reconnect"));
}

#[test]
fn recording_is_explicit_and_releases_engine_on_eof() {
    use fixture::*;
    with_host(
        &[
            HEALTH, CAPS, HEALTH, CAPS, START, CANCEL, HEALTH, CAPS, START, CANCEL, HEALTH, CAPS,
            START, FINISH,
        ],
        |dir, _| {
            assert_eq!(
                finish(start(dir, json!({"op":"status"}))),
                json!({"event":"status","version":"3.9.1","capture":true})
            );
            let record = || {
                let mut child = start(dir, json!({"op":"record"}));
                assert_eq!(event(&mut child), json!({"event":"recording"}));
                child
            };
            assert_eq!(finish(record()), json!({"event":"cancelled"}));
            let mut child = record();
            send(&mut child, json!({"op":"cancel"}));
            assert_eq!(finish(child), json!({"event":"cancelled"}));
            let mut child = record();
            send(&mut child, json!({"op":"finish"}));
            assert_eq!(event(&mut child), json!({"event":"transcribing"}));
            assert_eq!(
                finish(child),
                json!({"event":"transcript","text":"Question"})
            );
        },
    );
}

#[path = "../src/hex/fixture.rs"]
mod fixture;

// The fixture runs under the engine's bundle filename. No installed app or
// personal discovery document participates in this test.
#[test]
fn bundled_capture_checks_the_sibling_process_before_authentication() {
    use fixture::*;
    let executable = std::env::current_exe().unwrap();
    if executable.ends_with("FlowVoice") {
        let bin = executable.parent().unwrap();
        with_host(&[HEALTH, CAPS, START, FINISH], |root, _| {
            let start = |path: &Path| {
                let mut child = Command::new(path)
                    .arg("desktop")
                    .env_clear()
                    .env("HOME", root)
                    .env("FLOW_ENGINE_DIR", root)
                    .env("FLOW_ENGINE_PATH", &executable)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                send(&mut child, json!({"op":"record"}));
                child
            };
            let error = finish(start(&bin.join("Other.app/Contents/MacOS/flow")));
            assert_eq!(error["event"], "error");
            assert!(error["text"].as_str().unwrap().contains("does not belong"));
            let mut own = start(&bin.join("flow"));
            assert_eq!(event(&mut own)["event"], "recording");
            send(&mut own, json!({"op":"finish"}));
            assert_eq!(event(&mut own)["event"], "transcribing");
            assert_eq!(finish(own)["text"], "Question");
        });
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("Flow.app/Contents/MacOS");
    let other = bin.join("Other.app/Contents/MacOS");
    fs::create_dir_all(&other).unwrap();
    for folder in [&bin, &other] {
        fs::copy(env!("CARGO_BIN_EXE_flow"), folder.join("flow")).unwrap();
    }
    script(&other, "FlowVoice", "exit 1");
    let engine = bin.join("FlowVoice");
    fs::copy(executable, &engine).unwrap();
    let result = Command::new(engine)
        .args([
            "--exact",
            "bundled_capture_checks_the_sibling_process_before_authentication",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
}

#[test]
fn rewrite_returns_only_a_preview_and_rejects_invalid_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    script(
        dir,
        "codex",
        r#"
test "$1 $2" = 'exec --ephemeral'
test "$PWD" = "$HOME/task"
case "$*" in *'--sandbox read-only'*'--disable shell_tool'*'--disable apps'*) ;; *) exit 3 ;; esac
data=$(cat)
case "$data" in *'Make brief'*'Draft only'*) ;; *) exit 4 ;; esac
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"text":"Preview only"}' > "$2"
"#,
    );
    let run = |prompt: &str, text: &str| {
        finish(start(
            dir,
            json!({"op":"rewrite","prompt":prompt,"text":text}),
        ))
    };
    assert_eq!(
        run("Make brief", "Draft only"),
        json!({"event":"preview","text":"Preview only"})
    );
    for (prompt, text) in [("Make brief", "  "), ("", "Draft only"), ("x", "\0")] {
        assert_eq!(run(prompt, text)["event"], "error");
    }
    script(
        dir,
        "codex",
        r#"while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"text":"private","steps":[1]}' > "$2""#,
    );
    let malformed = run("Make brief", "Draft only");
    assert_eq!(malformed["event"], "error");
    assert!(!malformed.to_string().contains("private"));
    assert!(!dir.join("links").exists());
}
