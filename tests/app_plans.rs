//! Private protocol fixtures. Targets are deliberately invalid applications
//! in a disposable profile. No system applications or launches are exercised.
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

fn app(home: &Path, name: &str) {
    let contents = home
        .join("Applications")
        .join(format!("{name}.app/Contents"));
    let executable = contents.join(format!("MacOS/Synthetic{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(contents.join("Info.plist"), "not a runnable app").unwrap();
    fs::write(&executable, "fixture").unwrap();
    scripts::install(&executable);
}

fn review(home: &Path, text: &str, decide: impl FnOnce(&Value) -> Value) -> Value {
    let (_monitor, peer) = UnixStream::pair().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .args(["desktop", "--plans-only"])
        .env_clear()
        .envs(scripts::environment(home))
        .env("HOME", home)
        .env("FLOW_ENGINE_DIR", home)
        .env("FLOW_DATA_DIR", home.join("data"))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(OwnedFd::from(peer))
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"op":"applications","protocol":2,"review_mode":"plan","text":text})
    )
    .unwrap();
    let mut send = Some(decide);
    let mut last = Value::Null;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
        match event["event"].as_str().unwrap() {
            "progress" => {}
            "review" => {
                let answer = send.take().unwrap()(&event);
                writeln!(stdin, "{answer}").unwrap();
            }
            "error" => last = event,
            _ => panic!("Unexpected response {event}"),
        }
    }
    assert!(child.wait().unwrap().success());
    assert_eq!(last["event"], "error");
    assert_eq!(last["receipts"], json!([]));
    assert!(last.get("application_pid").is_none());
    last
}

fn reply(r: &Value, choice: &str) -> Value {
    json!({"op":"decide","decision":choice,"session":r["session"],"revision":r["revision"],"prompt":r["prompt"],"token":r["token"]})
}

#[test]
fn application_list_is_local_complete_reviewed_and_denied_without_launch() {
    let tmp = tempfile::tempdir().unwrap();
    // Match the production bundle pinning contract even when macOS
    // supplies /var/... as a symlink to its canonical /private/var path.
    let canonical = tmp.path().canonicalize().unwrap();
    let home = canonical.as_path();
    app(home, "FlowFixtureAlpha");
    app(home, "Flow Fixture Beta");
    let error = review(
        home,
        "Please open Flow Fixture Alpha, then launch Flow Fixture Betas.",
        |review| {
            assert_eq!(review["kind"], "plan");
            assert_eq!(review["total"], 2);
            assert_eq!(review["rows"][0]["operation"], "open_app");
            assert_eq!(review["rows"][0]["target"], "FlowFixtureAlpha");
            assert_eq!(review["rows"][1]["target"], "Flow Fixture Beta");
            assert!(
                review["rows"][0]["values"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!(
                        "{}FlowFixtureAlpha.app",
                        std::path::MAIN_SEPARATOR
                    ))
            );
            reply(review, "deny")
        },
    );
    assert!(
        error["text"].as_str().unwrap().contains("denied"),
        "{error}"
    );
}

#[test]
fn missing_ambiguous_and_changed_apps_stop_before_dispatch() {
    let tmp = tempfile::tempdir().unwrap();
    let canonical = tmp.path().canonicalize().unwrap();
    let home = canonical.as_path();
    app(home, "FlowFixtureAlpha");
    for command in [
        "Open FlowFixtureAlpha then type words",
        "Open FlowFixtureAlpha and missing fixture app",
    ] {
        let error = review(home, command, |_| panic!("Partial review"));
        assert!(error["unresolved_app"].is_string());
    }
    let error = review(home, "Open FlowFixtureAlpha", |review| {
        fs::remove_dir_all(home.join("Applications/FlowFixtureAlpha.app")).unwrap();
        reply(review, "approve")
    });
    assert!(
        error["text"].as_str().unwrap().contains("changed"),
        "{error}"
    );
    app(home, "FlowFixtureAlpha");
    app(home, "Flow Fixture Alpha");
    let error = review(home, "Open Flow Fixture Alpha", |_| {
        panic!("Ambiguous review")
    });
    assert!(error["unresolved_app"].is_string());
}
