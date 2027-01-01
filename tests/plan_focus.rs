//! Exercise the desktop helper, review, native adapter and undo record over
//! private pipes. The disposable controller logs requests and sends no input.

#[cfg(windows)]
#[path = "../src/local_pipe.rs"]
mod local_pipe;
#[cfg(unix)]
use std::os::{fd::OwnedFd, unix::net::UnixStream};
#[cfg(windows)]
use {local_pipe::Endpoint as UnixStream, std::os::windows::io::OwnedHandle as OwnedFd};
#[path = "fixtures/scripts.rs"]
mod scripts;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

fn exchange(dir: &Path, request: Value, decision: &str) -> Vec<Value> {
    let (_interrupt, peer) = UnixStream::pair().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .env_clear()
        .envs(scripts::environment(dir))
        .env("HOME", dir)
        .env("FLOW_DATA_DIR", dir.join("data"))
        .env("PATH", "/usr/bin:/bin")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(OwnedFd::from(peer))
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut events = Vec::new();
    writeln!(input, "{request}").unwrap();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let kind = event["event"].as_str().unwrap();
        if kind == "review" {
            let reply = json!({"op":"decide","session":event["session"],"revision":event["revision"],
                "prompt":event["prompt"],"token":event["token"],"decision":decision});
            writeln!(input, "{reply}").unwrap();
        }
        let done = !matches!(kind, "progress" | "review");
        events.push(event);
        if done {
            break;
        }
    }
    let _ = child.kill();
    child.wait().unwrap();
    events
}

#[derive(PartialEq, Clone, Copy)]
enum Case {
    Approved,
    Disabled,
    Denied,
    Replaced,
    Unverified,
}

fn run(case: Case) -> (Vec<Value>, Vec<Value>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture");
    let bounds = json!({"x":150,"y":100,"width":400,"height":500});
    let window = |pid: i32, name: &str| {
        json!({"bounds":bounds,"app_name":name,"title":"Fixture",
        "pid":pid,"window_id":pid+1,"bundle_id":format!("demo.{name}"),"launched":1800000000123456_u64})
    };
    let root = json!({"bounds":bounds,"name":"Fixture","identity":"a1","ref":"c1",
        "role":"AXWindow","subrole":"AXStandardWindow"});
    let source = json!({"continuous":true,"generation":1,"truncated":false,
        "front_window":window(42,"Current"),"outline":[root]});
    let mut offered = source.clone();
    offered["switch"] = json!({"window":window(62,"Other"),"generation":2,"handle":3,
        "continuous":true,"selected":false});
    let mut preflight = offered.clone();
    if case == Case::Replaced {
        preflight["switch"]["window"]["launched"] = json!(77);
    }
    let destination = json!({"continuous":true,"generation":2,"truncated":false,
        "frontmost":case!=Case::Unverified,"front_window":window(62,"Other"),
        "outline":[root,{"role":"AXCheckBox","name":"Banner alerts","identity":"a2","ref":"c2",
            "parent":"a1","enabled":true,"bounds":bounds,"state":0,"actions":["AXPress"]}]});
    let mut script = String::from("#!/bin/sh\nset -eu\n");
    for (i, mut response) in [
        json!({"ax_trusted":true,"protocol":2,"interrupt":true}),
        source,
        offered,
        preflight,
        json!({"dispatched":true}),
        destination.clone(),
        destination,
    ]
    .into_iter()
    .enumerate()
    {
        response["ok"] = json!(true);
        response["id"] = json!(i + 1);
        script += &format!(
            "IFS= read -r request\nprintf '%s\\n' \"$request\" >> \"$0.requests\"\nprintf '%s\\n' '{response}'\n"
        );
    }
    fs::write(&path, script).unwrap();
    scripts::install(&path);
    let ready = exchange(
        dir.path(),
        json!({"op":"controller","controller":path}),
        "deny",
    );
    assert_eq!(ready[0]["event"], "ready");
    let start = json!({"op":"start","protocol":2,"pid":42,"window_id":43,"provider":"offline",
        "text":"Switch to Other, then check Banner alerts","controller":path,"identity":ready[0]["identity"],
        "vision":false,"allow_switch":case!=Case::Disabled,"review_mode":"plan"});
    let decision = if case == Case::Denied {
        "deny"
    } else {
        "approve"
    };
    let events = exchange(dir.path(), start, decision);
    let requests = fs::read_to_string(path.with_extension(if cfg!(windows) {
        "sh.requests"
    } else {
        "requests"
    }))
    .unwrap()
    .lines()
    .map(|line| serde_json::from_str(line).unwrap())
    .collect();
    (events, requests)
}

#[test]
fn a04_a05_a10_verified_switch_rebinds_read_and_records_one_undo() {
    let (events, requests) = run(Case::Approved);
    let reviews: Vec<_> = events.iter().filter(|e| e["event"] == "review").collect();
    assert_eq!(reviews.len(), 1);
    assert_eq!(reviews[0]["kind"], "sensitive");
    let row = &reviews[0]["rows"][0];
    assert_eq!(row["operation"], "switch_app");
    assert_eq!(row["target"], "Other");
    assert!(row["values"].as_str().unwrap().contains("window 63"));
    let actions: Vec<_> = requests.iter().filter(|r| r["cmd"] == "act").collect();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["pid"], 42);
    assert_eq!(
        actions[0]["action"],
        json!({"kind":"switch_app","handle":3})
    );
    let last = requests.last().unwrap();
    assert_eq!(last["pid"], 62);
    assert_eq!(last["window_id"], 63);
    assert_eq!(last["cmd"], "ax_snapshot");
    let undos: Vec<_> = events
        .iter()
        .filter(|e| e["undoChange"] == "push")
        .collect();
    assert_eq!(undos.len(), 1);
    let undo: Value = serde_json::from_str(undos[0]["undoEntry"].as_str().unwrap()).unwrap();
    assert_eq!(undo["window"]["pid"], 62);
    assert_eq!(undo["change"]["Focus"]["from"]["pid"], 42);
    let result = events.last().unwrap();
    assert_eq!(result["outcome"], "verified");
    assert_eq!(result["text"], "Banner alerts · off");
}

#[test]
fn a05_a06_a23_switch_without_opt_in_approval_or_same_destination_sends_nothing() {
    for case in [Case::Disabled, Case::Denied, Case::Replaced] {
        let (events, requests) = run(case);
        assert_eq!(events.last().unwrap()["outcome"], "blocked");
        assert_eq!(
            events.iter().filter(|e| e["event"] == "review").count(),
            usize::from(case != Case::Disabled)
        );
        assert!(!requests.iter().any(|r| r["cmd"] == "act"));
        assert!(!events.iter().any(|e| e["undoEntry"].is_string()));
        if case == Case::Disabled {
            assert!(!requests.iter().any(|r| r.get("switch_app").is_some()));
        }
    }
}

#[test]
fn a08_unconfirmed_focus_stops_before_undo_or_followup_read() {
    let (events, requests) = run(Case::Unverified);
    assert_eq!(events.last().unwrap()["outcome"], "uncertain");
    assert!(!events.iter().any(|e| e["undoEntry"].is_string()));
    assert_eq!(requests.iter().filter(|r| r["cmd"] == "act").count(), 1);
    assert_eq!(requests.iter().filter(|r| r["pid"] == 62).count(), 1);
}
