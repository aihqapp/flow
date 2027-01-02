//! Protocol 2 subprocess tests with disposable files and no OS input.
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
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
struct Peer {
    child: Child,
    interrupt: UnixStream,
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Peer {
    fn open(dir: &Path, request: Value) -> Self {
        let (interrupt, peer) = UnixStream::pair().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("desktop")
            .env_clear()
            .envs(scripts::environment(dir))
            .env("HOME", dir)
            .env("FLOW_ENGINE_DIR", dir)
            .env("FLOW_DATA_DIR", dir.join("data"))
            .env(
                "PATH",
                if cfg!(windows) {
                    dir.join(".local/bin")
                } else {
                    "/usr/bin:/bin".into()
                },
            )
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(OwnedFd::from(peer))
            .spawn()
            .unwrap();
        let mut p = Self { child, interrupt };
        p.send(request);
        p
    }
    fn send(&mut self, v: Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{v}").unwrap();
    }
    fn read(&mut self) -> Value {
        loop {
            let mut line = String::new();
            BufReader::with_capacity(1, self.child.stdout.as_mut().unwrap())
                .read_line(&mut line)
                .unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["event"] != "progress" || v["paused"] == true {
                return v;
            }
        }
    }
}
fn query(dir: &Path, q: Value) -> Value {
    let r = Peer::open(dir, json!({"op":"tasks","query":q})).read();
    serde_json::from_str(r["text"].as_str().unwrap()).unwrap()
}
fn fixture(dir: &Path) -> Value {
    let path = dir.join("fixture");
    fs::write(&path,r#"#!/bin/sh
set -eu
box='{"x":0,"y":0,"width":500,"height":500}'
win='{"app_name":"Test","title":"Sample","pid":42,"window_id":10,"launched":4,"bundle_id":"demo","bounds":'$box'}'
i=0
count=0
if test -f "$HOME/events"; then count=$(wc -l < "$HOME/events"); fi
while IFS= read -r line; do
 i=$((i+1))
 case "$line" in
 *'"cmd":"health"'*) body='"ax_trusted":true,"protocol":2,"interrupt":true' ;;
 *'"cmd":"ax_snapshot"'*)
 if test -f "$HOME/hold-observer" && test "$count" -gt 0; then
    echo waiting > "$HOME/waiting"
    IFS= read -r unexpected || exit 0
    exit 1
 fi
 body='"continuous":true,"generation":1,"front_window":'$win',"truncated":false,"outline":[{"role":"AXWindow","subrole":"AXStandardWindow","name":"Sample","identity":"a1","ref":"c1","bounds":'$box'},{"role":"AXButton","subrole":"AXIncrementArrow","name":"Canary","ref":"c2","identity":"a2","parent":"a4","enabled":true,"actions":["AXPress"],"operation":"press_increment_arrow","counter":"a4","bounds":'$box'},{"role":"AXStaticText","name":"Count","identity":"a3","ref":"c3","parent":"a1","value":"'$count'","bounds":'$box'},{"role":"AXIncrementor","name":"","ref":"c4","identity":"a4","parent":"a1","enabled":true,"state":'$count',"bounds":'$box'}]' ;;
 *'"cmd":"act"'*) count=$((count+1)); echo pressed >> "$HOME/events"; body='"dispatched":true' ;;
 *) exit 1 ;;
 esac
 printf '{"id":%s,"ok":true,%s}\n' "$i" "$body"
done
"#).unwrap();
    scripts::install(&path);
    let ready = Peer::open(dir, json!({"op":"controller","controller":path})).read();
    assert_eq!(ready["event"], "ready");
    json!({"op":"computer","pid":42,"text":"Click Canary","controller":path,"identity":ready["identity"],"protocol":2,"review_mode":"plan"})
}
fn reply(r: &Value) -> Value {
    json!({"op":"decide","decision":"approve","session":r["session"],"revision":r["revision"],"prompt":r["prompt"],"token":r["token"]})
}

#[test]
fn a01_a11_local_first_and_no_cli_switch_during_review() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let mut req = fixture(dir);
    req["op"] = json!("start");
    req["allow_switch"] = json!(false);
    for (provider, image) in [("codex", false), ("", true), ("byok:", true)] {
        req["provider"] = json!(provider);
        req["vision"] = json!(image);
        let mut peer = Peer::open(dir, req.clone());
        let review = peer.read();
        assert_eq!(review["kind"], "plan", "{review}");
        peer.send(reply(&review));
        assert_eq!(peer.read()["outcome"], "verified");
    }
    req["text"] = json!("Please check whether Banner alerts is on");
    req["provider"] = json!("codex");
    req["vision"] = json!(false);
    let unavailable = Peer::open(dir, req.clone()).read();
    assert_eq!(unavailable["event"], "error", "{unavailable}");
    assert!(
        unavailable["text"]
            .as_str()
            .unwrap()
            .contains("unavailable")
    );

    let bin = dir.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    for cli in ["codex", "claude"] {
        let file = bin.join(format!("{cli}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&file, "#!/bin/sh\ntouch \"$HOME/called\"\nexit 1\n").unwrap();
        scripts::install(&file);
    }
    let mut peer = Peer::open(dir, req);
    let share = peer.read();
    assert_eq!(share["kind"], "share", "{share}");
    assert!(share["reason"].as_str().unwrap().contains("Codex"));
    fs::write(dir.join("ai-provider"), "claude").unwrap();
    peer.send(reply(&share));
    let changed = peer.read();
    assert_eq!(changed["event"], "error", "{changed}");
    assert!(
        changed["text"]
            .as_str()
            .unwrap()
            .contains("provider changed")
    );
    assert!(!dir.join("called").exists());
    assert_eq!(
        fs::read_to_string(dir.join("events"))
            .unwrap()
            .lines()
            .count(),
        3
    );
}
#[test]
fn a10_version_expiry_and_no_legacy_authority() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let req = fixture(dir);
    for (key, value) in [
        ("protocol", json!(3)),
        ("review_mode", json!(null)),
        ("extra", json!(true)),
    ] {
        let mut wrong = req.clone();
        wrong[key] = value;
        assert_eq!(Peer::open(dir, wrong).read()["event"], "error");
    }
    let mut peer = Peer::open(dir, req.clone());
    let review = peer.read();
    assert_eq!(review["event"], "review");
    peer.send(json!({"op":"approve","token":review["token"]}));
    assert_ne!(peer.read()["event"], "result");
    let mut fresh = Peer::open(dir, req);
    let rev = fresh.read();
    assert_ne!(review["session"], rev["session"]);
    fresh.send(reply(&review));
    assert_ne!(fresh.read()["event"], "result");
    assert!(!dir.join("events").exists());
}
#[test]
fn a11_history_only_projects_approved_categories() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let req = fixture(dir);
    query(dir, json!({"action":"configure","enabled":true,"days":7}));
    let mut peer = Peer::open(dir, req);
    let review = peer.read();
    assert_eq!(review["event"], "review");
    peer.send(reply(&review));
    let result = peer.read();
    assert_eq!(result["outcome"], "verified", "{result}");
    let id = query(dir, json!({"action":"list"}))["tasks"][0]["id"].clone();
    let details = query(dir, json!({"action":"detail","id":id})).to_string();
    assert!(details.contains("Verified result"));
    for field in [
        "Canary",
        review["token"].as_str().unwrap(),
        review["session"].as_str().unwrap(),
    ] {
        assert!(!details.contains(field))
    }
}
#[test]
fn a12_pause_invalidates_pending_review() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let mut peer = Peer::open(dir, fixture(dir));
    let r = peer.read();
    assert_eq!(r["event"], "review");
    peer.interrupt.write_all(b"!").unwrap();
    peer.send(json!({"op":"pause","session":r["session"],"revision":r["revision"]}));
    let paused = peer.read();
    assert_eq!(paused["paused"], true, "{paused}");
    let mut cleanup = [0];
    peer.interrupt.read_exact(&mut cleanup).unwrap();
    assert_eq!(&cleanup, b"N");
    peer.send(json!({"op":"resume","session":r["session"],"revision":r["revision"]}));
    let fresh = peer.read();
    assert_eq!(fresh["event"], "review", "{fresh}");
    assert_ne!(fresh["revision"], r["revision"]);
    peer.send(reply(&r));
    assert_ne!(peer.read()["event"], "result");
    assert!(!dir.join("events").exists());
}

#[test]
fn a12_pause_after_effect_keeps_receipts_without_replaying() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let mut request = fixture(dir);
    request["text"] = json!("Press Canary twice");
    request["review_mode"] = json!("action");
    let mut peer = Peer::open(dir, request);
    let first = peer.read();
    assert_eq!(first["total"], 2, "{first}");
    peer.send(reply(&first));
    let next = peer.read();
    assert_eq!(next["current"], 2, "{next}");
    peer.interrupt.write_all(b"!").unwrap();
    peer.send(json!({"op":"pause","session":next["session"],"revision":next["revision"]}));
    let paused = peer.read();
    assert_eq!(paused["paused"], true, "{paused}");
    let mut cleanup = [0];
    peer.interrupt.read_exact(&mut cleanup).unwrap();
    assert_eq!(&cleanup, b"R");
    peer.send(json!({"op":"resume","review_mode":"plan","session":next["session"],"revision":next["revision"]}));
    let fresh = peer.read();
    assert_eq!(fresh["current"], 2, "{fresh}");
    assert_eq!(fresh["kind"], "plan");
    assert_eq!(fresh["rows"].as_array().unwrap().len(), 1);
    assert_ne!(fresh["revision"], first["revision"]);
    peer.send(reply(&fresh));
    let outcome = peer.read();
    assert_eq!(outcome["outcome"], "verified", "{outcome}");
    assert_eq!(outcome["total"], 2);
    assert_eq!(outcome["session"], first["session"]);
    assert_eq!(outcome["revision"], fresh["revision"]);
    assert_eq!(
        outcome["receipts"],
        json!([{"ordinal":1,"outcome":"verified"},{"ordinal":2,"outcome":"verified"}])
    );
    assert_eq!(
        fs::read_to_string(dir.join("events")).unwrap(),
        "pressed\npressed\n"
    );
}

fn routine(review: &Value) -> Value {
    let mut answer = reply(review);
    answer["decision"] = json!("routine");
    answer
}

fn request(dir: &Path, text: &str) -> Value {
    let mut req = fixture(dir);
    req["review_mode"] = json!("action");
    req["conversation"] = json!(true);
    req["text"] = json!(text);
    req["op"] = json!("start");
    req["allow_switch"] = json!(false);
    req["provider"] = json!("offline");
    req["vision"] = json!(false);
    req
}

#[test]
fn routine_is_bound_to_one_observed_action_and_closed_to_plan_approval() {
    for stale in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let mut peer = Peer::open(dir, request(dir, "Press Canary twice"));
        let first = peer.read();
        assert_eq!(first["kind"], "action", "{first}");
        assert_eq!(first["rows"][0]["routine_eligible"], true);
        assert!(first["rows"][1].get("routine_eligible").is_none());
        peer.send(routine(&first));
        let second = peer.read();
        assert_eq!(second["current"], 2, "{second}");
        assert_eq!(second["rows"][0]["routine_eligible"], true);
        assert_ne!(first["token"], second["token"]);
        peer.send(routine(if stale { &first } else { &second }));
        let done = peer.read();
        assert_eq!(
            done["outcome"],
            if stale { "blocked" } else { "verified" },
            "{done}"
        );
        assert_eq!(
            fs::read_to_string(dir.join("events")).unwrap(),
            if stale {
                "pressed\n"
            } else {
                "pressed\npressed\n"
            }
        );
        if stale {
            assert!(done.get("guidance").is_none());
        } else {
            assert_eq!(done["guidance"]["label"], "Canary");
        }
    }
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let mut peer = Peer::open(dir, fixture(dir));
    let review = peer.read();
    assert_eq!(review["kind"], "plan");
    assert!(review["rows"][0].get("routine_eligible").is_none());
    peer.send(routine(&review));
    assert_eq!(peer.read()["outcome"], "blocked");
    assert!(!dir.join("events").exists());
}

#[test]
fn point_to_a_control_is_native_only_and_dispatches_nothing() {
    for text in [
        "Point to Canary",
        "Could you show me where Canary is?",
        "Point at Canary.",
    ] {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let result = Peer::open(dir, request(dir, text)).read();
        assert_eq!(result["outcome"], "verified", "{result}");
        let hint = &result["guidance"];
        assert_eq!(hint["label"], "Canary");
        assert_eq!(hint["pid"], 42);
        assert_eq!(hint["window_id"], 10);
        assert_eq!(hint["launched"], 4);
        assert_eq!(hint["bounds"]["width"], 500);
        assert_eq!(hint["window_bounds"]["width"], 500.0);
        assert!(!dir.join("events").exists());
    }
    for text in [
        "Point to Canary then click Canary",
        "Show me where Missing is",
        "Point at",
    ] {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let result = Peer::open(dir, request(dir, text)).read();
        assert_eq!(result["event"], "error", "{result}");
        assert!(result.get("guidance").is_none());
        assert!(!dir.join("events").exists());
    }
}

#[test]
fn first_input_followed_by_speech_onset_during_verification_never_sends_the_next() {
    use std::time::{Duration, Instant};
    for action in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        fs::write(dir.join("hold-observer"), "").unwrap();
        let mut req = request(dir, "Press Canary twice");
        if !action {
            req["review_mode"] = json!("plan");
            req["conversation"] = json!(false);
        }
        let mut peer = Peer::open(dir, req);
        let first = peer.read();
        assert_eq!(first["total"], 2, "{first}");
        peer.send(if action {
            routine(&first)
        } else {
            reply(&first)
        });
        let end = Instant::now() + Duration::from_secs(3);
        while !dir.join("waiting").exists() {
            assert!(Instant::now() < end, "No confirmation read started");
            std::thread::sleep(Duration::from_millis(2));
        }
        peer.interrupt
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        peer.interrupt.write_all(b"!").unwrap();
        peer.send(json!({"op":"pause","session":first["session"],"revision":first["revision"]}));
        let mut cleanup = [0];
        peer.interrupt.read_exact(&mut cleanup).unwrap();
        assert_eq!(&cleanup, b"U");
        let result = peer.read();
        assert_eq!(result["outcome"], "uncertain", "{result}");
        assert_eq!(
            result["receipts"],
            json!([{"ordinal":1,"outcome":"uncertain"}])
        );
        assert!(result.get("guidance").is_none());
        assert_eq!(fs::read_to_string(dir.join("events")).unwrap(), "pressed\n");
    }
}

#[test]
fn routine_eligibility_requires_an_exact_application_name_and_live_pin() {
    // The fixture cannot be launched. Even for an exact request the file is
    // removed before answering the token, so revalidation must stop the plan.
    for (name, eligible) in [("VerdantFolio", true), ("VerdantFolios", false)] {
        let home = tempfile::tempdir().unwrap();
        // The launcher rejects symlinked roots, including macOS's /var alias.
        let canonical = home.path().canonicalize().unwrap();
        let dir = canonical.as_path();
        let contents = dir.join("Applications/VerdantFolio.app/Contents");
        let executable = contents.join(format!("MacOS/Invalid{}", std::env::consts::EXE_SUFFIX));
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(contents.join("Info.plist"), "fixture only").unwrap();
        fs::write(&executable, "fixture only").unwrap();
        scripts::install(&executable);
        let mut peer = Peer::open(
            dir,
            json!({"op":"applications","protocol":2,
            "review_mode":"action","conversation":true,"text":format!("Open {name}")}),
        );
        let review = peer.read();
        assert_eq!(review["kind"], "action", "{review}");
        assert_eq!(review["rows"][0]["routine_eligible"] == true, eligible);
        fs::remove_file(&executable).unwrap();
        peer.send(routine(&review));
        let done = peer.read();
        assert_eq!(done["outcome"], "blocked", "{done}");
        assert_eq!(done["receipts"], json!([]));
        assert!(done.get("application_pid").is_none());
    }
}

#[test]
fn reviewed_action_editor_cannot_receive_a_silent_conversation_token() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    let mut req = request(dir, "Press Canary");
    req.as_object_mut().unwrap().remove("conversation");
    let mut peer = Peer::open(dir, req);
    let review = peer.read();
    assert_eq!(review["kind"], "action");
    assert!(review["rows"][0].get("routine_eligible").is_none());
    peer.send(routine(&review));
    assert_eq!(peer.read()["outcome"], "blocked");
    assert!(!dir.join("events").exists());
}
