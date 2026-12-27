//! Multi-turn Computer Use through the same JSONL pipe as the app. The
//! fixture owns all mic routes, including in the synthetic engine CLI pass.
#[path = "../src/hex/fixture.rs"]
mod fixture;
use fixture::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

const NO_PARTIALS: Exchange = (
    "GET /capabilities",
    200,
    r#"{"serviceCapture":true,"dictationPartials":false}"#,
);
const LEVELS: Exchange = ("GET /dictations/47/levels", 200, "");
const SPEECH: Exchange = (LEVELS.0, 200, "speech");

struct Listener {
    child: Child,
    events: mpsc::Receiver<String>,
}

impl Listener {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("desktop")
            .env_clear()
            .env("FLOW_ENGINE_DIR", dir)
            .env("FLOW_ENGINE_PATH", std::env::current_exe().unwrap())
            .env("HOME", dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            for line in reader.lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let mut listener = Self { child, events };
        listener.send("listen");
        listener
    }
    fn send(&mut self, op: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{}", json!({"op":op})).unwrap();
    }
    fn event(&self, kind: &str) -> Value {
        let line = self
            .events
            .recv_timeout(Duration::from_secs(8))
            .expect("missing desktop event");
        let event: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(event["event"], kind, "{event}");
        event
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn turns(first: &str, second: &str) {
    let a = json!({"transcript":first}).to_string();
    let b = json!({"transcript":second}).to_string();
    with_host(
        &[
            HEALTH,
            NO_PARTIALS,
            START,
            SPEECH,
            (FINISH.0, 200, &a),
            HEALTH,
            NO_PARTIALS,
            START,
            SPEECH,
            (FINISH.0, 200, &b),
            HEALTH,
            NO_PARTIALS,
            START,
            SPEECH,
            (FINISH.0, 200, r#"{"transcript":"Stop."}"#),
        ],
        |dir, _| {
            let listener = Listener::start(dir);
            for expected in [first, second] {
                listener.event("recording");
                assert_eq!(listener.event("progress")["token"], "speech");
                listener.event("transcribing");
                assert_eq!(
                    listener.event("progress"),
                    json!({"event":"progress","text":expected})
                );
            }
            listener.event("recording");
            assert_eq!(listener.event("progress")["token"], "speech");
            listener.event("transcribing");
            assert_eq!(listener.event("result")["token"], "stopTask");
        },
    );
}

#[test]
fn continuous_without_partials_reopens_until_spoken_stop() {
    turns("Click Blue.", "Approve!");
}

#[test]
fn manual_finish_discard_heartbeat_pause_resume_and_stop() {
    with_host(
        &[
            HEALTH,
            CAPS,
            START,
            LEVELS,
            ("POST /dictations/47/heartbeat", 204, ""),
            CANCEL,
            HEALTH,
            CAPS,
            START,
            LEVELS,
            CANCEL,
            HEALTH,
            CAPS,
            START,
            LEVELS,
            FINISH,
            HEALTH,
            CAPS,
            START,
            LEVELS,
            (FINISH.0, 200, r#"{"transcript":"Pause listening."}"#),
            HEALTH,
            CAPS,
            START,
            LEVELS,
            CANCEL,
        ],
        |dir, _| {
            let mut listener = Listener::start(dir);
            listener.event("recording");
            thread::sleep(Duration::from_millis(3350));
            listener.send("pause");
            listener.event("paused");
            listener.send("resume");
            listener.event("recording");
            listener.send("discard");
            listener.event("recording");
            listener.send("finish");
            listener.event("transcribing");
            assert_eq!(listener.event("progress")["text"], "Question");
            listener.event("recording");
            listener.send("finish");
            listener.event("transcribing");
            listener.event("paused");
            listener.send("resume");
            listener.event("recording");
            listener.send("cancel");
            listener.event("cancelled");
        },
    );
}

#[test]
fn cancellation_during_finish_drops_late_words() {
    with_host(
        &[HEALTH, CAPS, START, LEVELS, (FINISH.0, 0, ""), CANCEL],
        |dir, finishing| {
            let mut listener = Listener::start(dir);
            listener.event("recording");
            listener.send("finish");
            listener.event("transcribing");
            finishing.recv_timeout(Duration::from_secs(4)).unwrap();
            listener.send("cancel");
            listener.event("cancelled");
        },
    );
}

#[test]
fn failure_never_takes_over_other_capture_or_publishes_raw_errors() {
    for script in [
        vec![HEALTH, CAPS, (START.0, 409, "private")],
        vec![HEALTH, CAPS, START, (LEVELS.0, 404, "private"), CANCEL],
        vec![
            HEALTH,
            CAPS,
            START,
            (LEVELS.0, 200, "data: private\n\n"),
            CANCEL,
        ],
    ] {
        with_host(&script, |dir, _| {
            let listener = Listener::start(dir);
            if script.get(3).is_some_and(|level| level.1 == 200) {
                listener.event("recording");
            }
            assert!(!listener.event("error").to_string().contains("private"));
        });
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "uses bundled FlowVoice to transcribe synthetic files only"]
fn engine_speech_multiple_turns() {
    let dir = tempfile::tempdir().unwrap();
    let transcribe = |words: &str, expected: &str| {
        let path = dir.path().join(format!("{expected}.aiff"));
        assert!(
            Command::new("/usr/bin/say")
                .args(["-v", "Samantha", "-o"])
                .arg(&path)
                .arg(words)
                .status()
                .unwrap()
                .success()
        );
        let engine = std::path::PathBuf::from(
            std::env::var_os("FLOW_ENGINE_PATH")
                .expect("Set FLOW_ENGINE_PATH to the built FlowVoice executable."),
        );
        assert!(engine.is_absolute() && engine.ends_with("FlowVoice") && !engine.is_symlink());
        let support = std::env::var_os("FLOW_ENGINE_DIR")
            .expect("Set FLOW_ENGINE_DIR to a disposable engine profile.");
        let reply = Command::new(engine)
            .env("FLOW_ENGINE_DIR", support)
            .args(["transcribe", "--json"])
            .arg(path)
            .output()
            .unwrap();
        assert!(reply.status.success());
        let result: Value = serde_json::from_slice(&reply.stdout).unwrap();
        assert_eq!(result["status"], "transcript");
        let text = result["text"].as_str().unwrap().trim().to_owned();
        assert!(text.to_lowercase().contains(expected));
        text
    };
    turns(
        &transcribe("Click the blue button.", "blue"),
        &transcribe("Click the green button.", "green"),
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "compiles the Swift model and runs it with Rust and a loopback microphone"]
fn desktop_model_with_rust_listener() {
    let work = tempfile::tempdir().unwrap();
    let model = work.path().join("listen-tests");
    let mut compiler = Command::new("swiftc");
    compiler
        .args(["-swift-version", "5", "-parse-as-library"])
        .env("MACOSX_DEPLOYMENT_TARGET", "14.0");
    for file in std::fs::read_dir("desktop").unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "swift") && !path.ends_with("FlowVoice.swift")
        {
            compiler.arg(path);
        }
    }
    assert!(
        compiler
            .args(["desktop/tests/ListenTests.swift", "-o"])
            .arg(&model)
            .status()
            .unwrap()
            .success()
    );
    let mut script = vec![HEALTH, NO_PARTIALS, START, LEVELS, CANCEL];
    for reply in [
        r#"{"transcript":"Blue"}"#,
        r#"{"transcript":"Approve!"}"#,
        r#"{"transcript":"Pause task."}"#,
        r#"{"transcript":"Click Green"}"#,
        r#"{"transcript":"Yes"}"#,
        r#"{"transcript":"Stop!"}"#,
        r#"{"transcript":"Stop task!"}"#,
    ] {
        script.extend([HEALTH, NO_PARTIALS, START, SPEECH, (FINISH.0, 200, reply)]);
    }
    with_host(&script, |dir, _| {
        let status = Command::new(model)
            .env("FLOW_ENGINE_DIR", dir)
            .env("FLOW_ENGINE_PATH", std::env::current_exe().unwrap())
            .arg(env!("CARGO_BIN_EXE_flow"))
            .status()
            .unwrap();
        assert!(status.success());
    });
}

#[test]
fn closing_the_pipe_or_interrupting_recording_releases_lease() {
    for signal in [false, true] {
        with_host(&[HEALTH, CAPS, START, LEVELS, CANCEL], |dir, _| {
            let mut listener = Listener::start(dir);
            listener.event("recording");
            if signal {
                // SAFETY: the child remains owned and unreaped by the fixture.
                assert_eq!(
                    unsafe { libc::kill(listener.child.id() as i32, libc::SIGTERM) },
                    0
                );
            } else {
                listener.child.stdin.take();
            }
            listener.event("cancelled");
        });
    }
}

#[test]
fn pause_during_transcription_waits_for_explicit_resume() {
    with_host(
        &[
            HEALTH,
            CAPS,
            START,
            LEVELS,
            (FINISH.0, 0, ""),
            CANCEL,
            HEALTH,
            CAPS,
            START,
            LEVELS,
            (FINISH.0, 200, r#"{"transcript":"Stop listening."}"#),
        ],
        |dir, finishing| {
            let mut listener = Listener::start(dir);
            listener.event("recording");
            listener.send("finish");
            listener.event("transcribing");
            finishing.recv_timeout(Duration::from_secs(4)).unwrap();
            listener.send("pause");
            listener.event("paused");
            listener.send("resume");
            listener.event("recording");
            listener.send("finish");
            listener.event("transcribing");
            assert_eq!(listener.event("result"), json!({"event":"result"}));
        },
    );
}

#[test]
fn heartbeat_loss_or_recognition_failure_ends_session_without_retry() {
    for failure in ["POST /dictations/47/heartbeat", FINISH.0] {
        with_host(
            &[
                HEALTH,
                CAPS,
                START,
                LEVELS,
                (failure, 503, "private"),
                CANCEL,
            ],
            |dir, _| {
                let mut listener = Listener::start(dir);
                listener.event("recording");
                if failure == FINISH.0 {
                    listener.send("finish");
                    listener.event("transcribing");
                }
                assert!(!listener.event("error").to_string().contains("private"));
            },
        );
    }
}

#[test]
fn queued_pause_cancel_or_eof_prevents_another_lease() {
    for op in [Some("pause"), Some("cancel"), None] {
        with_host(&[HEALTH, CAPS, START, LEVELS, CANCEL], |dir, _| {
            let mut listener = Listener::start(dir);
            listener.event("recording");
            // A single write queues both controls before the discarded
            // capture releases its lease. No further host route is available.
            let mut batch = String::from("{\"op\":\"discard\"}\n");
            if let Some(op) = op {
                batch.push_str(&format!("{}\n", json!({"op":op})));
            }
            listener
                .child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(batch.as_bytes())
                .unwrap();
            if op.is_none() {
                listener.child.stdin.take();
            }
            if op == Some("pause") {
                listener.event("paused");
                listener
                    .child
                    .stdin
                    .as_mut()
                    .unwrap()
                    .write_all(b"{\"op\":\"resume\"}\n{\"op\":\"cancel\"}\n")
                    .unwrap();
            }
            listener.event("cancelled");
        });
    }
}
