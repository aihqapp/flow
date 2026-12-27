//! Desktop protocol with disposable providers only.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
};

fn start(dir: &Path, request: Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("CODEX_HOME", dir)
        .env("FLOW_DATA_DIR", dir.join("links"))
        .env("HEX_APPLICATION_SUPPORT_DIR", dir)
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

struct Session {
    dir: tempfile::TempDir,
    child: Child,
}

impl Session {
    fn new(text: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let controller = dir.path().join("peer");
        fs::write(&controller, r#"#!/bin/sh
set -eu
cd "$HOME"
box='{"x":0,"y":0,"width":100,"height":100}'
root='{"role":"AXWindow","subrole":"AXStandardWindow","name":"private","ref":"c1","bounds":'$box'}'
id=0
while IFS= read -r line; do
    id=$((id+1))
    wid=17
    if [ -f replace ] && [ -f presses ]; then wid=18; fi
    window='{"pid":42,"window_id":'$wid',"app_name":"Demo","bundle_id":"demo","title":"private","bounds":'$box'}'
    case "$line" in
        *health*) data='"ax_trusted":true' ;;
        *ax_windows*) data='"roots":['$window']' ;;
        *ax_snapshot*)
            outline=$root
            for pair in Blue:2 Green:3 Reset:4; do
                [ ! -f disabled ] || break
                outline=$outline',{"role":"AXButton","name":"'${pair%:*}'","ref":"c'${pair#*:}'","enabled":true,"bounds":'$box'}'
            done
            data='"front_window":'$window',"outline":['$outline']' ;;
        *ax_press*)
            echo "$line" >> presses
            data='"dispatched":true'
            if [ -f uncertain ]; then data='"dispatched":false'; fi ;;
        *) exit 1 ;;
    esac
    printf '{"id":%s,"ok":true,%s}\n' "$id" "$data"
done
"#).unwrap();
        fs::set_permissions(&controller, fs::Permissions::from_mode(0o700)).unwrap();
        let connected = finish(start(
            dir.path(),
            json!({"op":"controller","controller":controller}),
        ));
        assert_eq!(connected["event"], "ready");
        let child = start(
            dir.path(),
            json!({"op":"computer","identity":connected["identity"],"controller":controller,"pid":42,"text":text}),
        );
        Self { dir, child }
    }

    fn event(&mut self, kind: &str) -> Value {
        let event = event(&mut self.child);
        assert_eq!(event["event"], kind, "{event}");
        if !matches!(kind, "preview" | "paused") {
            assert!(self.child.wait().unwrap().success());
        }
        event
    }

    fn reply(&mut self, op: &str, review: &Value) {
        send(&mut self.child, json!({"op":op,"token":review["token"]}));
    }

    fn flag(&self, name: &str) {
        fs::write(self.dir.path().join(name), "").unwrap();
    }

    fn presses(&self) -> Vec<Value> {
        fs::read_to_string(self.dir.path().join("presses"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["ref"].clone())
            .collect()
    }
}
#[test]
fn each_press_requires_a_fresh_review() {
    let mut s =
        Session::new("Click the blue button, then click the green button, then press Reset.");
    let expected = ["c2", "c3", "c4"];
    let mut previous = Value::Null;
    let steps = json!(["Press blue", "Press green", "Press Reset"]);
    for index in 0..3 {
        let review = s.event("preview");
        assert_eq!(review["steps"], steps);
        assert_eq!(review["index"], index);
        assert_ne!(review["token"], previous);
        previous = review["token"].clone();
        assert_eq!(s.presses(), expected[..index]);
        s.reply("approve", &review);
    }
    assert_eq!(s.event("result")["steps"], steps);
    assert_eq!(s.presses(), expected);
}

#[test]
fn stale_approval_and_cancellation_stop_remaining_presses() {
    for op in ["approve", "cancel"] {
        let mut s = Session::new("Click Blue twice.");
        let first = s.event("preview");
        s.reply("approve", &first);
        let next = s.event("preview");
        assert_ne!(first["token"], next["token"]);
        if op == "cancel" {
            send(&mut s.child, json!({"op":"cancel"}));
        } else {
            s.reply(op, &first);
        }
        assert_eq!(s.event("cancelled")["index"], 1);
        assert_eq!(s.presses(), ["c2"]);
    }
}

#[test]
fn invalid_tail_rejects_entire_plan() {
    for command in [
        "Press Blue then type Red",
        "Click Blue then",
        "Press Blue, press Green 12 times",
        "Press Blue 0 times",
    ] {
        let mut s = Session::new(command);
        s.event("error");
        assert!(s.presses().is_empty());
    }
}

#[test]
fn pause_resume_and_edit_preserve_progress_and_require_review() {
    let mut s = Session::new("Press Blue and then press Green");
    let first = s.event("preview");
    s.reply("approve", &first);
    let second = s.event("preview");
    s.reply("pause", &second);
    let paused = s.event("paused");
    s.reply("resume", &paused);
    let fresh = s.event("preview");
    assert_ne!(fresh["token"], second["token"]);
    let edit = json!({"op":"replan","token":fresh["token"],"text":"Press Reset"});
    send(&mut s.child, edit);
    let reset = s.event("preview");
    assert_eq!(reset["steps"], json!(["Press Blue", "Press Reset"]));
    assert_eq!(reset["index"], 1);
    assert_eq!(s.presses(), ["c2"]);
    s.reply("approve", &reset);
    s.event("result");
    assert_eq!(s.presses(), ["c2", "c4"]);
}

#[test]
fn changed_window_missing_button_or_uncertain_dispatch_stops_the_task() {
    for flag in ["replace", "disabled", "uncertain"] {
        let mut s = Session::new("Press Blue and press Green twice");
        let first = s.event("preview");
        if flag == "replace" {
            s.flag(flag);
        }
        s.reply("approve", &first);
        if flag != "replace" {
            let next = s.event("preview");
            s.flag(flag);
            s.reply("approve", &next);
        }
        let error = s.event("error");
        let text = error["text"].as_str().unwrap();
        assert!(text.contains("Step 2 of 3 stopped. 1 confirmed."));
        assert!(!text.contains("private"));
        if flag == "uncertain" {
            assert!(text.contains("unconfirmed"));
            assert_eq!(s.presses(), ["c2", "c3"]);
        } else {
            assert_eq!(s.presses(), ["c2"]);
        }
    }
}

#[test]
fn paused_token_cannot_press_and_resuming_checks_original_window() {
    let mut s = Session::new("Click Blue twice.");
    let first = s.event("preview");
    s.reply("pause", &first);
    let paused = s.event("paused");
    assert_ne!(first["token"], paused["token"]);
    s.reply("approve", &paused);
    s.event("cancelled");
    assert!(s.presses().is_empty());

    let mut s = Session::new("Press Blue twice");
    let first = s.event("preview");
    s.reply("approve", &first);
    let second = s.event("preview");
    s.reply("pause", &second);
    let paused = s.event("paused");
    s.flag("replace");
    s.reply("resume", &paused);
    let error = s.event("error");
    assert!(error["text"].as_str().unwrap().contains("Window changed"));
    assert_eq!(s.presses(), ["c2"]);
}
