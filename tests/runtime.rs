//! Drive the real desktop process, a disposable JSONL controller and custom model replies.
#[path = "fixtures/scripts.rs"]
mod scripts;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Child, Command, Stdio},
    thread,
};

struct Run {
    process: Child,
    dir: tempfile::TempDir,
    identity: Value,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Run {
    fn start(goal: &str, provider: &str, vision: bool, switch: bool) -> Self {
        Self::with_fixture(goal, provider, vision, switch, "")
    }

    fn with_fixture(goal: &str, provider: &str, vision: bool, switch: bool, fixture: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if !fixture.is_empty() {
            fs::write(dir.path().join(fixture), "").unwrap();
        }
        let path = dir.path().join("test-control");
        fs::write(&path,r#"#!/bin/sh
set -eu
cd "$HOME"
box='{"x":0,"y":0,"width":320,"height":200}'
root='{"role":"AXWindow","subrole":"AXStandardWindow","name":"Test","ref":"c1","bounds":'$box'}'
id=0
while IFS= read -r line; do
    id=$((id+1))
    window=17
    if test -f changed; then window=22; fi
    win='{"pid":42,"window_id":'$window',"app_name":"Practice","bundle_id":"sample","title":"Test","bounds":'$box'}'
    other='{"pid":54,"window_id":14,"app_name":"Other","bundle_id":"other","title":"Test","bounds":'$box'}'
    if test -f blocked; then win='{"pid":42,"window_id":17,"app_name":"Passwords","bundle_id":"sample","title":"Test","bounds":'$box'}'; fi
    name=Blue
    test ! -f moved || name=Red
    case "$line" in
      *'"cmd":"health"'*) data='"ax_trusted":true' ;;
      *'"cmd":"ax_windows"'*) data='"roots":['$win','$other']' ;;
      *'"cmd":"ax_snapshot"'*)
        case "$line" in *'"pid":54'*) win=$other ;; esac
        btn='{"role":"AXButton","name":"'$name'","ref":"c2","enabled":true,"bounds":'$box'}'
        secret='{"role":"AXTextField","name":"secret label","value":"secret value","subrole":"AXSecureTextField","ref":"c3","enabled":true,"bounds":'$box'}'
        if test -f slow; then
            touch observing
            sleep 0.4
        fi
        private='{"role":"AXStaticText","ref":"c4","value":"Bearer XXXXXXXXXXXXXXXXXXXXX"}'
        field=a5
        value=before
        if test -f events; then
            value=hello
            if test -f replaced; then field=a6; fi
        fi
        if test -f content; then value=$(cat content); fi
        if test -f ownedit; then value=personal; fi
        note='{"role":"AXTextField","name":"Note","value":"'$value'","ref":"c5","identity":"'$field'","enabled":true,"bounds":'$box'}'
        trunc=false
        if test -f truncated; then trunc=true; fi
        if test -f titlebar; then private='{"role":"AXGroup","ref":"c6","name":"Window buttons"}'; fi
        if test -f duplicate; then private='{"role":"AXButton","ref":"c4","name":"Blue","enabled":true,"bounds":'$box'}'; fi
        data='"front_window":'$win',"truncated":'$trunc',"outline":['$root','$btn','$secret','$private','$note']' ;;
      *'"cmd":"capture"'*) echo captured >> events; exit 1 ;;
      *'"cmd":"act"'*)
        printf '%s\n' "$line" >> events
        case "$line" in
            *'"kind":"set_value"'*) printf '%s' "$line" | sed -n 's/.*"text":"\([^"]*\)".*/\1/p' > content ;;
        esac
        data='"dispatched":true'
        if test -f lost; then exit 1; fi ;;
      *) exit 1 ;;
    esac
    printf '{"id":%s,"ok":true,%s}\n' "$id" "$data"
done
"#).unwrap();
        scripts::install(&path);
        if provider == "kiro-cli" {
            let local = dir.path().join(".local/bin");
            fs::create_dir_all(&local).unwrap();
            let cli = local.join(format!("{provider}{}", std::env::consts::EXE_SUFFIX));
            fs::write(dir.path().join("ai-provider"), provider).unwrap();
            fs::write(&cli,r#"#!/bin/sh
set -eu
touch "$HOME/planned"
case "$*" in *--model*) exit 1;; esac
case "$(cat)" in *secret*|*XXXX*) exit 2;; *Blue*) ;; *) exit 3;; esac
printf '%s\n' '{"type":"agent_message_chunk","content":{"text":"{\"kind\":\"press\",\"ref\":\"c2\"}"}}'
"#).unwrap();
            scripts::install(&cli);
        }
        let spawn = || {
            Command::new(env!("CARGO_BIN_EXE_flow"))
                .arg("desktop")
                .current_dir(dir.path())
                .env_clear()
                .env("HOME", dir.path())
                .env("FLOW_ENGINE_DIR", dir.path())
                .env("PATH", "/usr/bin:/bin")
                .envs(scripts::environment(dir.path()))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let mut control = spawn();
        writeln!(
            control.stdin.as_mut().unwrap(),
            "{}",
            json!({"op":"controller","controller":path})
        )
        .unwrap();
        let connected: Value =
            serde_json::from_slice(&control.wait_with_output().unwrap().stdout).unwrap();
        assert_eq!(connected["event"], "ready");
        let mut process = spawn();
        let request = if provider == "watch" {
            json!({"op":"watch","pid":42,"text":goal,"identity":connected["identity"],"controller":path})
        } else {
            json!({"op":"start","pid":42,"text":goal,"provider":provider,"vision":vision,"allow_switch":switch,
                   "identity":connected["identity"],"controller":path})
        };
        writeln!(process.stdin.as_mut().unwrap(), "{request}").unwrap();
        Self {
            dir,
            process,
            identity: connected["identity"].clone(),
        }
    }

    fn next(&mut self, mut request: Value) {
        let _ = self.process.wait();
        let dir = self.dir.path();
        if request["op"] != "tasks" {
            request["identity"] = self.identity.clone();
            request["controller"] = json!(dir.join("test-control"));
        }
        self.process = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("desktop")
            .current_dir(dir)
            .env_clear()
            .env("HOME", dir)
            .env("PATH", "/usr/bin:/bin")
            .envs(scripts::environment(dir))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        self.send(request);
    }

    fn send(&mut self, value: Value) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{value}").unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        BufReader::with_capacity(1, self.process.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert!(!line.contains("secret"));
        serde_json::from_str(&line).expect("Missing desktop reply")
    }

    fn expect(&mut self, kind: &str) -> Value {
        loop {
            let value = self.read();
            if value["event"] == "progress" && value["paused"] == false {
                continue;
            }
            assert_eq!(value["event"], kind, "{value}");
            return value;
        }
    }

    fn flag(&self, flag: &str) {
        fs::write(self.dir.path().join(flag), "").unwrap();
    }

    fn actions(&self) -> Vec<Value> {
        fs::read_to_string(self.dir.path().join("events"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

#[test]
fn pause_invalidates_decisions_and_replace_changes_only_pending_steps() {
    let mut run = Run::start("Click blue then press Blue twice", "offline", false, false);
    let first = run.expect("approval");
    assert!(run.actions().is_empty());
    run.send(json!({"op":"approve","token":first["token"]}));
    let second = run.expect("approval");
    assert_ne!(first["token"], second["token"]);
    run.send(json!({"op":"pause"}));
    assert_eq!(run.expect("progress")["paused"], true);
    run.send(json!({"op":"resume","text":"Scroll down then press Tab"}));
    let scroll = run.expect("approval");
    assert!(scroll.to_string().contains("Scroll"));
    run.send(json!({"op":"deny","token":scroll["token"]}));
    let tab = run.expect("approval");
    assert_ne!(tab["token"], scroll["token"]);
    run.send(json!({"op":"approve","token":tab["token"]}));
    let done = run.expect("result");
    assert!(
        done["text"]
            .as_str()
            .unwrap()
            .contains("2 actions dispatched · 1 skipped")
    );
    let actions = run.actions();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0]["action"]["ref"], "c2");
    assert_eq!(actions[1]["action"]["text"], "tab");
    assert_eq!(actions[1]["activate"], true);
}

#[test]
fn denial_stop_and_stale_or_changed_target_never_replay() {
    for flag in [
        "changed",
        "moved",
        "lost",
        "cancel",
        "old",
        "eof",
        "duplicate",
        "truncated",
        "blocked",
    ] {
        let mut run = Run::start("Press Blue twice", "offline", false, false);
        let action = run.expect("approval");
        let expected = if flag == "eof" {
            run.process.stdin.take();
            "cancelled"
        } else if flag == "cancel" {
            run.send(json!({"op":"cancel"}));
            "cancelled"
        } else {
            run.flag(flag);
            let token = if flag == "old" {
                json!("expired")
            } else {
                action["token"].clone()
            };
            run.send(json!({"op":"approve","token":token}));
            "error"
        };
        run.expect(expected);
        assert_eq!(run.actions().len(), usize::from(flag == "lost"));
    }
}

#[test]
fn locked_apps_private_fields_and_unknown_commands_fail_closed() {
    for goal in [
        "Focus Other",
        "Press Blue then launch a script",
        "Click control c3",
        "Click at 900 0",
        "Set to value",
        "Press Blue 100 times",
    ] {
        let mut run = Run::start(goal, "offline", false, false);
        run.expect("error");
        assert!(run.actions().is_empty());
    }
    let mut protected = Run::start("read", "local:1234/model", true, false);
    assert!(protected.expect("error").to_string().contains("protected"));
    assert!(protected.actions().is_empty());
}

#[test]
fn switch_requires_user_review_and_scopes_next_step() {
    let mut run = Run::start("Focus Other, then click Blue", "offline", false, true);
    for kind in ["focus", "press"] {
        let prompt = run.expect("approval");
        assert!(prompt["text"].as_str().unwrap().contains("PID 54"));
        run.send(json!({"op":"approve","token":prompt["token"]}));
        if kind == "focus" {
            continue;
        }
        run.expect("result");
    }
    for action in run.actions() {
        assert_eq!(action["pid"], 54);
        assert_eq!(action["window_id"], 14);
    }
}

#[test]
fn watcher_can_be_steered_and_cancelled() {
    let mut run = Run::start("Watch for Green then press Blue", "offline", false, false);
    loop {
        if run.read().to_string().contains("Watch for") {
            break;
        }
    }
    run.send(json!({"op":"replan","text":"Wait for Blue then press Blue"}));
    run.expect("approval");
    run.send(json!({"op":"cancel"}));
    run.expect("cancelled");
    assert!(run.actions().is_empty());
}

fn model(listener: &TcpListener, step: Value) -> Value {
    let mut socket = BufReader::new(listener.accept().unwrap().0);
    let mut length = 0;
    loop {
        let mut line = String::new();
        socket.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse::<usize>().unwrap();
        }
    }
    let mut body = vec![0; length];
    socket.read_exact(&mut body).unwrap();
    let request: Value = serde_json::from_slice(&body).unwrap();
    let response = json!({"choices":[{"message":{"content":step.to_string()}}]}).to_string();
    write!(socket.get_mut(),"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",response.len(),response).unwrap();
    request
}

#[test]
fn local_planner_clarifies_shares_only_scoped_context_and_observes_after_action() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = format!("local:{}/fixture", listener.local_addr().unwrap().port());
    let server = thread::spawn(move || {
        let first = model(&listener, json!({"kind":"question","text":"Which button?"}));
        let next = model(&listener, json!({"kind":"press","ref":"c2"}));
        let last = model(&listener, json!({"kind":"done","text":"No visible change"}));
        for request in [&first, &next, &last] {
            let content = request["messages"][1]["content"].as_str().unwrap();
            assert!(
                !content.contains("secret")
                    && !content.contains("Other")
                    && !content.contains("XXXX")
            );
        }
        assert!(next.to_string().contains("the blue one"));
        assert!(last.to_string().contains("unverified"));
    });
    let mut run = Run::start("test", &provider, false, false);
    let q = run.expect("question");
    run.send(json!({"op":"answer","token":q["token"],"text":"the blue one"}));
    let p = run.expect("approval");
    assert!(run.actions().is_empty());
    run.send(json!({"op":"approve","token":p["token"]}));
    run.expect("result");
    assert_eq!(run.actions().len(), 1);
    server.join().unwrap();
}

#[test]
fn background_watches_only_notify_never_dispatch() {
    let mut matching = Run::start("blue", "watch", false, false);
    matching.expect("result");
    assert!(matching.actions().is_empty());
    let mut watching = Run::start("changes", "watch", false, false);
    assert_eq!(watching.read()["event"], "progress");
    watching.flag("moved");
    watching.expect("result");
    assert!(watching.actions().is_empty());
    let mut stopped = Run::start("secret value", "watch", false, false);
    assert_eq!(stopped.read()["event"], "progress");
    stopped.send(json!({"op":"cancel"}));
    stopped.expect("cancelled");
    assert!(stopped.actions().is_empty());
}

#[test]
fn skipping_a_destination_cannot_retarget_pending_steps() {
    for goal in [
        "Focus Other then type hello",
        "Open https://example.org then type hello",
    ] {
        let mut run = Run::start(goal, "offline", false, true);
        let step = run.expect("approval");
        run.send(json!({"op":"deny","token":step["token"]}));
        run.expect("cancelled");
        assert!(run.actions().is_empty());
    }
}

#[test]
fn replaced_field_with_same_value_and_position_is_not_verified() {
    for fixture in ["", "replaced"] {
        let mut run = Run::with_fixture("Set Note to hello", "offline", false, false, fixture);
        let step = run.expect("approval");
        run.send(json!({"op":"approve","token":step["token"]}));
        let report = run.expect("result");
        assert_eq!(
            report["steps"][0]
                .as_str()
                .unwrap()
                .contains("Verified the new field value"),
            fixture.is_empty()
        );
    }
}

#[test]
fn stop_during_observation_and_private_targets_do_not_contact_a_planner() {
    for fixture in ["slow", "blocked", "truncated", "sensitive_goal"] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let provider = format!("local:{}/fixture", listener.local_addr().unwrap().port());
        let goal = if fixture == "sensitive_goal" {
            "Bearer XXXXXXXXXXXXXXXXXXXXX"
        } else {
            "test"
        };
        let mut run = Run::with_fixture(goal, &provider, false, false, fixture);
        if fixture == "slow" {
            let marker = run.dir.path().join("observing");
            let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !marker.exists() {
                assert!(std::time::Instant::now() < until);
                thread::sleep(std::time::Duration::from_millis(10));
            }
            run.send(json!({"op":"cancel"}));
            run.expect("cancelled");
        } else {
            run.expect("error");
        }
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert!(run.actions().is_empty());
    }
}

#[test]
fn cancellation_during_local_inference_discards_the_pending_reply() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = format!("local:{}/fixture", listener.local_addr().unwrap().port());
    let mut run = Run::start("test", &provider, false, false);
    let _outstanding = listener.accept().unwrap();
    run.send(json!({"op":"cancel"}));
    run.expect("cancelled");
    assert!(run.actions().is_empty());
}

#[test]
fn unrelated_title_bar_updates_do_not_hide_a_stable_named_button() {
    let mut run = Run::start("Click Blue", "offline", false, false);
    let step = run.expect("approval");
    run.flag("titlebar");
    run.send(json!({"op":"approve","token":step["token"]}));
    run.expect("result");
    assert_eq!(run.actions().len(), 1);
}

#[test]
fn global_undo_restores_only_a_verified_field_and_redoes_after_new_process() {
    let mut run = Run::start("Set Note to hello", "offline", false, false);
    let prompt = run.expect("approval");
    run.send(json!({"op":"approve","token":prompt["token"]}));
    let mut receipt = Value::Null;
    loop {
        let next = run.read();
        if next["undoEntry"].is_string() {
            receipt = next["undoEntry"].clone();
        }
        if next["event"] == "result" {
            break;
        }
        assert_eq!(next["event"], "progress");
    }
    assert!(receipt.is_string(), "missing verified edit");
    for redo in [false, true] {
        run.next(json!({"op":"undo","redo":redo,"entry":receipt}));
        let prompt = run.expect("approval");
        assert!(prompt["text"].as_str().unwrap().contains("Practice"));
        assert_eq!(run.actions().len(), if redo { 2 } else { 1 });
        run.send(json!({"op":"approve","token":prompt["token"]}));
        run.expect("result");
        assert_eq!(
            fs::read_to_string(run.dir.path().join("content")).unwrap(),
            if redo { "hello" } else { "before" }
        );
    }
    run.next(json!({"op":"undo","entry":receipt}));
    let prompt = run.expect("approval");
    run.flag("ownedit");
    run.send(json!({"op":"approve","token":prompt["token"]}));
    run.expect("error");
    assert_eq!(run.actions().len(), 3);
}

#[test]
fn stale_retention_edit_cannot_restore_consent() {
    let mut run = Run::start("Read window", "offline", false, false);
    run.expect("result");
    run.next(json!({"op":"tasks","query":{"action":"configure","enabled":false,"days":30}}));
    run.expect("result");
    run.next(json!({"op":"tasks","query":{
        "action":"configure","enabled":true,"days":7,"remember_undo":true,
        "expected":{"enabled":true,"days":30,"remember_undo":true}
    }}));
    run.expect("error");
    run.next(json!({"op":"tasks","query":{"action":"list"}}));
    let page = run.expect("result");
    let data: Value = serde_json::from_str(page["text"].as_str().unwrap()).unwrap();
    assert_eq!(data["settings"]["enabled"], false);
    assert_eq!(data["settings"]["remember_undo"], false);
    assert_eq!(data["settings"]["days"], 30);
}

#[test]
fn remembered_undo_survives_restart_and_clear_removes_it() {
    let mut run = Run::start("Read window", "offline", false, false);
    run.expect("result");
    run.next(json!({"op":"tasks","query":{"action":"configure","enabled":true,"days":7,"remember_undo":true}}));
    run.expect("result");
    run.next(json!({"op":"start","pid":42,"provider":"offline","text":"Set Note to hello","vision":false,"allow_switch":false}));
    let prompt = run.expect("approval");
    run.send(json!({"op":"approve","token":prompt["token"]}));
    run.expect("result");
    run.next(json!({"op":"undo"}));
    let prompt = run.expect("approval");
    run.send(json!({"op":"deny","token":prompt["token"]}));
    run.expect("cancelled");
    run.next(json!({"op":"undo"}));
    let prompt = run.expect("approval");
    run.send(json!({"op":"approve","token":prompt["token"]}));
    run.expect("result");
    assert_eq!(
        fs::read_to_string(run.dir.path().join("content")).unwrap(),
        "before"
    );
    run.next(json!({"op":"undo","redo":true}));
    let prompt = run.expect("approval");
    run.send(json!({"op":"approve","token":prompt["token"]}));
    run.expect("result");
    assert_eq!(
        fs::read_to_string(run.dir.path().join("content")).unwrap(),
        "hello"
    );
    run.next(json!({"op":"tasks","query":{"action":"clear"}}));
    run.expect("result");
    run.next(json!({"op":"undo"}));
    run.expect("error");
    assert_eq!(run.actions().len(), 3);
}

#[test]
fn selected_cli_plans_a_text_action_but_needs_approval_and_cannot_request_images() {
    let mut run = Run::start("press the button", "kiro-cli", false, false);
    let proposal = run.expect("approval");
    assert!(run.dir.path().join("planned").exists());
    assert!(run.actions().is_empty());
    run.send(json!({"op":"cancel","token":proposal["token"]}));
    run.expect("cancelled");
    assert!(run.actions().is_empty());
    let mut rejected = Run::start("press the button", "kiro-cli", true, false);
    rejected.expect("error");
    assert!(!rejected.dir.path().join("planned").exists());
}
