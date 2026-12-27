//! Reopen a pre-existing Codex CLI 0.174 session via separate desktop processes.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const ID: &str = "01234567-0123-0123-0123-0123456789ab";

fn run(root: &Path, request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env("CODEX_HOME", root.join("home"))
        .env("FLOW_DATA_DIR", root.join("links"))
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let event: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!event.to_string().contains("SECRET_SENTINEL"));
    event
}

fn setup(root: &Path) -> (Value, PathBuf, String) {
    let dir = root.join("home/sessions/2026/12/27");
    fs::create_dir_all(&dir).unwrap();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", root)
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success()
    );
    let codex = root.join("codex");
    fs::write(
        &codex,
        format!(
            r#"#!/bin/sh
set -eu
cat > "$HOME/input"
while [ "$1" != --output-last-message ]; do shift; done
printf 'Answer' > "$2"
echo '{{"type":"thread.started","thread_id":"{ID}"}}'
echo '{{"type":"turn.completed"}}'
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let list = run(root, &json!({"op":"list","repo":repo}));
    let mut request =
        json!({"op":"history","repo":repo,"key":list["key"],"conversation":"review","expected":ID});
    let mut ask = request.clone();
    ask.as_object_mut().unwrap().remove("expected");
    ask["op"] = json!("ask");
    ask["trust"] = json!(true);
    ask["text"] = json!("Question\nQuestion:\nTwo");
    assert_eq!(run(root, &ask)["thread"], ID);
    let question = fs::read_to_string(root.join("input")).unwrap();
    fs::remove_file(root.join("input")).unwrap();
    request["repo"] = json!(repo.canonicalize().unwrap());
    (
        request,
        dir.join(format!("rollout-2026-12-27T01-00-00-{ID}.jsonl")),
        question,
    )
}

fn session(cwd: &Value) -> String {
    format!(
        "{}\n",
        json!({"type":"session_meta","payload":{"id":ID,"source":"exec","cwd":cwd,"base_instructions":"SECRET_SENTINEL"}})
    )
}

fn turn(cwd: &Value, id: usize, user: &str, answer: &str) -> String {
    let id = id.to_string();
    let events = [
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":id}}),
        json!({"type":"turn_context","payload":{"turn_id":id,"cwd":cwd}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"SECRET_SENTINEL"}]}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","thread_id":ID,"turn_id":id,"item":{"type":"UserMessage","content":[{"type":"text","text":user}]}}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","thread_id":ID,"turn_id":id,"item":{"type":"AgentMessage","phase":"commentary","content":[{"type":"Text","text":"SECRET_SENTINEL"}]}}}),
        json!({"type":"response_item","payload":{"type":"reasoning","content":"SECRET_SENTINEL"}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","output":"SECRET_SENTINEL"}}),
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":id,"last_agent_message":answer}}),
    ];
    events.iter().map(|e| format!("{e}\n")).collect()
}

#[test]
fn reads_only_ask_turns_in_order_without_starting_codex_or_copying_content() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (request, path, q) = setup(root);
    let cwd = &request["repo"];
    let original = fs::read(root.join("links/review.json")).unwrap();
    let mut text = session(cwd);
    text += &turn(cwd, 1, &q, "First\nanswer");
    text += &turn(cwd, 4, &q, "Failed").replace(r#""Failed""#, "null");
    text += &turn(
        cwd,
        2,
        "SECRET_SENTINEL\n\nQuestion:\nSECRET_SENTINEL",
        "SECRET_SENTINEL",
    );
    text += &turn(
        cwd,
        3,
        &q.replace("Question\nQuestion:\nTwo", "Follow-up"),
        "Second",
    );
    text += "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"unfinished\"}}\n";
    fs::write(path, text).unwrap();
    assert_eq!(
        run(root, &request),
        json!({"event":"history","thread":ID,"turns":[{"question":"Question\nQuestion:\nTwo","answer":"First\nanswer"},{"question":"Follow-up","answer":"Second"}]})
    );
    assert!(!root.join("input").exists());
    assert_eq!(fs::read(root.join("links/review.json")).unwrap(), original);
    assert_eq!(fs::read_dir(root.join("links")).unwrap().count(), 1);
}

#[test]
fn rejects_wrong_or_unsafe_session_and_stale_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (request, path, q) = setup(root);
    let cwd = &request["repo"];
    let text = session(cwd) + &turn(cwd, 1, &q, "SECRET_SENTINEL");
    let reject = || assert_eq!(run(root, &request)["event"], "error");
    reject();
    for invalid in [
        text.replacen(ID, "other", 1),
        text.replace(&format!(r#""thread_id":"{ID}""#), r#""thread_id":"other""#),
        text.replacen(&cwd.to_string(), "\"other\"", 1),
        session(cwd) + &turn(&json!("/other"), 1, &q, "SECRET_SENTINEL"),
        text.replacen("\"turn_id\":\"1\"", "\"turn_id\":\"2\"", 1),
        text.clone() + "SECRET_SENTINEL malformed JSON\n",
        text.clone() + &session(cwd),
    ] {
        fs::write(&path, invalid).unwrap();
        reject();
    }
    let other = root.join("other");
    fs::write(&other, &text).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&other, &path).unwrap();
    reject();
    fs::remove_file(&path).unwrap();
    fs::write(&path, text).unwrap();
    for field in ["expected", "conversation", "key"] {
        let mut changed = request.clone();
        changed[field] = json!("wrong");
        assert_eq!(run(root, &changed)["event"], "error");
    }
    let lock = fs::File::open(root.join("links")).unwrap();
    lock.lock().unwrap();
    reject();
    lock.unlock().unwrap();
    fs::rename(root.join("codex"), root.join("other-codex")).unwrap();
    symlink(root.join("other-codex"), root.join("codex")).unwrap();
    reject();
    fs::rename(root.join("other-codex"), root.join("codex")).unwrap();
    fs::rename(root.join("home"), root.join("original")).unwrap();
    fs::create_dir(root.join("home")).unwrap();
    fs::rename(root.join("original/sessions"), root.join("home/sessions")).unwrap();
    reject();
}

#[test]
fn large_histories_continue_on_turn_boundaries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut request, path, q) = setup(root);
    let cwd = &request["repo"];
    let mut file = fs::File::create(path).unwrap();
    write!(file, "{}", session(cwd)).unwrap();
    for i in 0..13 {
        write!(
            file,
            "{}",
            turn(cwd, i, &q, &format!("{i}{}", "x".repeat(1_000_000)))
        )
        .unwrap();
    }
    let first = run(root, &request);
    assert_eq!(first["next"], 12);
    assert_eq!(first["turns"].as_array().unwrap().len(), 12);
    request["offset"] = first["next"].clone();
    let last = run(root, &request);
    assert!(last.get("next").is_none());
    assert_eq!(last["turns"].as_array().unwrap().len(), 1);
    assert!(
        last["turns"][0]["answer"]
            .as_str()
            .unwrap()
            .starts_with("12")
    );
}
