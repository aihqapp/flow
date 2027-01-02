//! Real desktop subprocesses with isolated task storage and synthetic windows.
#[cfg(windows)]
#[path = "fixtures/windows_history.rs"]
mod native;
#[cfg(windows)]
#[path = "../src/private_fs.rs"]
mod private_fs;
use serde_json::{Value, json};
#[cfg(windows)]
use std::fs::hard_link as unsafe_link;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink as unsafe_link};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

#[cfg(unix)]
fn environment(_: &Path) -> [(&str, &str); 0] {
    []
}
#[cfg(windows)]
use native::environment;
fn start(dir: &Path, request: Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .env_clear()
        .current_dir(dir)
        .env("HOME", dir)
        .envs(environment(dir))
        .env("FLOW_DATA_DIR", dir.join("data"))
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

fn next(child: &mut Child, kind: &str) -> Value {
    let mut line = String::new();
    BufReader::with_capacity(1, child.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    let event: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(event["event"], kind, "{event}");
    event
}

fn call(dir: &Path, request: Value) -> Value {
    let out = start(dir, request).wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn query(dir: &Path, query: Value) -> Value {
    let event = call(dir, json!({"op":"tasks","query":query}));
    assert_eq!(event["event"], "result", "{event}");
    serde_json::from_str(event["text"].as_str().unwrap()).unwrap()
}
fn rejected(dir: &Path, query: Value) {
    assert_eq!(
        call(dir, json!({"op":"tasks","query":query}))["event"],
        "error"
    );
}

fn list(dir: &Path) -> Value {
    query(dir, json!({"action":"list"}))
}
fn enable(dir: &Path) {
    assert_eq!(
        query(dir, json!({"action":"configure","enabled":true,"days":7}))["settings"]["enabled"],
        true
    );
}
fn failed(dir: &Path, text: &str) {
    assert_eq!(
        call(
            dir,
            json!({"op":"computer","text":text,"pid":42,"controller":dir.join("missing"),"identity":"fixture"})
        )["event"],
        "error"
    );
}

fn fixture(dir: &Path) -> Value {
    let path = dir.join(format!("controller{}", std::env::consts::EXE_SUFFIX));
    #[cfg(windows)]
    native::install(&path);
    #[cfg(unix)]
    fs::write(&path,r#"#!/bin/sh
n=0
box='{"x":0,"y":0,"width":500,"height":500}'
window='{"app_name":"Demo","title":"Fixture title","pid":42,"window_id":10,"bundle_id":"demo","bounds":'$box'}'
while IFS= read -r request; do
 n=$((n+1))
 case "$request" in
 *health*) data='"ax_trusted":true';;
 *ax_windows*) data='"roots":['$window']';;
 *ax_snapshot*) data='"front_window":'$window',"outline":[{"role":"AXWindow","subrole":"AXStandardWindow","name":"Fixture title","ref":"c1","bounds":'$box'},{"name":"Blue","ref":"c2","role":"AXButton","enabled":true,"bounds":'$box'}]';;
 *ax_press*|*act*) data='"dispatched":true';;
 *) exit 1;;
 esac
 printf '{"id":%s,"ok":true,%s}\n' "$n" "$data"
done
"#).unwrap();
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let ready = call(dir, json!({"op":"controller","controller":path}));
    assert_eq!(ready["event"], "ready");
    json!({"op":"computer","text":"Click Blue","pid":42,"controller":path,"identity":ready["identity"]})
}

fn buttons(dir: &Path) -> Child {
    start(dir, fixture(dir))
}

#[test]
fn history_is_opt_in_searchable_paged_and_private() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    failed(dir, "Click Off");
    assert_eq!(list(dir)["tasks"], json!([]));
    enable(dir);
    for i in 0..26 {
        failed(dir, &format!("Click Blue {i}"));
    }
    let first = list(dir);
    let second = query(dir, json!({"action":"list","before":first["before"]}));
    assert_eq!(first["tasks"].as_array().unwrap().len(), 25);
    assert_eq!(second["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(second["tasks"][0]["goal"], "Click Blue 0");
    let found = query(dir, json!({"action":"list","search":"bLuE 15"}));
    assert_eq!(found["tasks"].as_array().unwrap().len(), 1);
    let id = &found["tasks"][0]["id"];
    let detail = query(dir, json!({"action":"detail","id":id}));
    assert_eq!(detail["task"]["status"], "failed");
    assert_eq!(detail["timeline"][0]["kind"], "error");
    let root = dir.join("data/tasks");
    #[cfg(unix)]
    assert_eq!(root.metadata().unwrap().mode() & 0o777, 0o700);
    for entry in fs::read_dir(&root).unwrap() {
        #[cfg(windows)]
        {
            private_fs::read(&entry.unwrap().path()).unwrap();
        }
        #[cfg(unix)]
        assert_eq!(entry.unwrap().metadata().unwrap().mode() & 0o077, 0);
    }
    query(dir, json!({"action":"delete","id":id}));
    rejected(dir, json!({"action":"detail","id":id}));
    rejected(dir, json!({"action":"delete","id":"../../outside"}));
    rejected(dir, json!({"action":"configure","enabled":true,"days":365}));
    query(dir, json!({"action":"configure","enabled":false,"days":30}));
    failed(dir, "Click Ignored");
    assert!(list(dir)["before"].is_null());
    query(dir, json!({"action":"clear"}));
    assert_eq!(list(dir)["tasks"], json!([]));
}

#[test]
fn process_death_preserves_complete_events_and_active_tasks_cannot_be_deleted() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    let mut child = buttons(dir);
    let review = next(&mut child, "preview");
    let page = list(dir);
    let id = &page["tasks"][0]["id"];
    assert_eq!(page["tasks"][0]["status"], "running");
    rejected(dir, json!({"action":"clear"}));
    rejected(dir, json!({"action":"delete","id":id}));
    rejected(dir, json!({"action":"configure","enabled":false,"days":7}));
    child.kill().unwrap();
    child.wait().unwrap();
    let file = dir
        .join("data/tasks")
        .join(format!("{}.jsonl", id.as_str().unwrap()));
    let raw = fs::read_to_string(&file).unwrap();
    assert!(!raw.contains(review["token"].as_str().unwrap()) && !raw.contains("Fixture title"));
    fs::OpenOptions::new()
        .append(true)
        .open(file)
        .unwrap()
        .write_all(b"{")
        .unwrap();
    let detail = query(dir, json!({"action":"detail","id":id}));
    assert_eq!(detail["task"]["status"], "interrupted");
    assert_eq!(detail["timeline"][0]["kind"], "preview");
    assert_eq!(detail["timeline"][1]["kind"], "interrupted");
    query(dir, json!({"action":"clear"}));
}

#[test]
fn paused_review_and_approval_round_trip_in_order() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    let mut child = buttons(dir);
    let mut review = next(&mut child, "preview");
    for _ in 0..25 {
        send(&mut child, json!({"op":"pause","token":review["token"]}));
        let paused = next(&mut child, "paused");
        send(&mut child, json!({"op":"resume","token":paused["token"]}));
        review = next(&mut child, "preview");
    }
    send(&mut child, json!({"op":"approve","token":review["token"]}));
    next(&mut child, "result");
    assert!(child.wait().unwrap().success());
    let page = list(dir);
    let id = &page["tasks"][0]["id"];
    let first = query(dir, json!({"action":"detail","id":id}));
    assert_eq!(first["offset"], 100);
    assert_eq!(first["timeline"][1]["kind"], "pause");
    assert_eq!(first["timeline"][2]["kind"], "paused");
    let tail = query(dir, json!({"action":"detail","id":id,"offset":100}));
    assert_eq!(tail["task"]["status"], "completed");
    assert_eq!(tail["timeline"][1]["kind"], "approve");
    assert_eq!(tail["timeline"][2]["kind"], "step");
    assert_eq!(tail["timeline"][3]["kind"], "result");
}

#[test]
fn goals_with_sensitive_data_never_reach_the_journal() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    for text in [
        "Type marker",
        "Set Name to marker",
        "Click password marker",
        "Visit https://example.org/?key=marker",
        "Fill City with marker",
        "Click marker@example.org",
    ] {
        failed(dir, text);
    }
    for item in list(dir)["tasks"].as_array().unwrap() {
        assert!(item["goal"].is_null());
    }
    for file in dir.join("data/tasks").read_dir().unwrap() {
        let file = file.unwrap();
        if file.file_type().unwrap().is_file() {
            assert!(!fs::read_to_string(file.path()).unwrap().contains("marker"));
        }
    }
}

#[test]
fn linked_catalog_and_task_files_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    let root = dir.join("data/tasks");
    let outside = dir.join("other");
    fs::write(&outside, "untouched").unwrap();
    let id = "f".repeat(48);
    unsafe_link(&outside, root.join(format!("{id}.jsonl"))).unwrap();
    rejected(dir, json!({"action":"detail","id":id}));
    rejected(dir, json!({"action":"clear"}));
    fs::remove_file(root.join(".catalog")).unwrap();
    unsafe_link(&outside, root.join(".catalog")).unwrap();
    rejected(dir, json!({"action":"list"}));
    assert_eq!(fs::read_to_string(outside).unwrap(), "untouched");
}

#[test]
fn retention_prunes_expired_tasks_and_leaves_other_files_alone() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    failed(dir, "Click Blue");
    let root = dir.join("data/tasks");
    let old = root.join(format!("{}.jsonl", "0".repeat(48)));
    #[cfg(windows)]
    private_fs::create_new(&old).unwrap();
    fs::write(&old, "expired").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&old, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(root.join("notes.jsonl"), "untouched").unwrap();
    assert_eq!(list(dir)["tasks"].as_array().unwrap().len(), 1);
    assert!(!old.exists());
    query(dir, json!({"action":"clear"}));
    assert_eq!(
        fs::read_to_string(root.join("notes.jsonl")).unwrap(),
        "untouched"
    );
}

#[test]
fn history_distinguishes_watch_task_browser_and_undo_without_saving_values() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    let mut request = fixture(dir);
    request["op"] = json!("watch");
    request["text"] = json!("Blue");
    let mut watch = start(dir, request.clone());
    next(&mut watch, "progress");
    next(&mut watch, "result");
    assert!(watch.wait().unwrap().success());

    request["op"] = json!("start");
    request["text"] = json!("Click Blue");
    request["provider"] = json!("offline");
    request["allow_switch"] = json!(false);
    request["vision"] = json!(false);
    let mut task = start(dir, request.clone());
    next(&mut task, "progress");
    let approval = next(&mut task, "approval");
    send(&mut task, json!({"op":"deny","token":approval["token"]}));
    next(&mut task, "result");
    assert!(task.wait().unwrap().success());
    assert_eq!(
        call(
            dir,
            json!({"op":"browser","provider":"invalid","text":"Fill Name with marker"})
        )["event"],
        "error"
    );
    assert_eq!(
        call(
            dir,
            json!({"op":"undo","entry":"marker","controller":dir.join("missing"),"identity":"marker"})
        )["event"],
        "error"
    );

    let page = list(dir);
    let items = page["tasks"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    for kind in ["start", "watch", "browser", "undo"] {
        let task = items.iter().find(|item| item["kind"] == kind).unwrap();
        let detail = query(dir, json!({"action":"detail","id":task["id"]}));
        let raw = detail.to_string();
        assert!(!raw.contains("marker") && !raw.contains("Fixture title"));
        match kind {
            "start" => {
                assert!(raw.contains("Skipped by the user") && raw.contains("Review button press"))
            }
            "watch" => assert!(raw.contains("The phrase appeared.")),
            _ => assert!(task["goal"].is_null()),
        }
    }
}

#[test]
fn cancellation_keeps_the_review_but_never_a_confirmed_press() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    enable(dir);
    let mut task = buttons(dir);
    next(&mut task, "preview");
    send(&mut task, json!({"op":"cancel"}));
    next(&mut task, "cancelled");
    assert!(task.wait().unwrap().success());
    let page = list(dir);
    let task = &page["tasks"][0];
    assert_eq!(task["status"], "cancelled");
    let detail = query(dir, json!({"action":"detail","id":task["id"]}));
    let kinds: Vec<_> = detail["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["preview", "cancel", "cancelled"]);
}
