//! Opt-in host check. The only real action is on the test's own AppKit window.
#![cfg(target_os = "macos")]

use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn ready(target: &mut Child, state: &Path) -> u32 {
    let start = Instant::now();
    loop {
        assert!(target.try_wait().unwrap().is_none(), "fixture exited");
        if let Ok(value) = fs::read_to_string(state) {
            return value.strip_suffix(" 0").unwrap().parse().unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "fixture timeout");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
#[ignore = "requires FLOW_TEST_CONTROLLER, Accessibility, Swift and stock Hex with an English model"]
fn stock_hex_to_native_button() {
    let controller = PathBuf::from(env::var_os("FLOW_TEST_CONTROLLER").expect(
        "set FLOW_TEST_CONTROLLER to the absolute path of the trusted flow-noca-ctrl binary",
    ));
    assert!(controller.is_absolute() && controller.is_file());
    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("speech.aiff");
    let binary = dir.path().join("FlowTarget");
    let state = dir.path().join("state");
    assert!(
        Command::new("/usr/bin/swiftc")
            .args(["tests/fixtures/FlowTarget.swift", "-o"])
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("/usr/bin/say")
            .args(["-v", "Samantha", "-o"])
            .arg(&audio)
            .arg("Click the blue button.")
            .status()
            .unwrap()
            .success()
    );
    let mut target = Guard(
        Command::new(binary)
            .arg(&state)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let pid = target.0.id();
    let window = ready(&mut target.0, &state);
    let preview = format!("Press \"Blue\" once in \"FlowTarget\" (PID {pid}, window {window})?");

    enum Review {
        Deny,
        Approve,
        RemoveBeforeApproval,
    }
    use Review::*;
    for (review, before, expected) in [(Deny, 0, 0), (Approve, 0, 1), (RemoveBeforeApproval, 1, 1)]
    {
        let mut flow = Guard(
            Command::new(env!("CARGO_BIN_EXE_flow"))
                .args(["computer", "--controller"])
                .arg(&controller)
                .arg("--pid")
                .arg(pid.to_string())
                .arg("--audio")
                .arg(&audio)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        // Check the actual fixture identity before answering each fresh challenge.
        let mut lines = BufReader::new(flow.0.stderr.take().unwrap()).lines();
        let mut line = || lines.next().expect("missing review prompt").unwrap();
        assert!(line().starts_with("Hex heard "));
        assert_eq!(line(), preview);
        let challenge = line();
        let code = challenge
            .strip_prefix("Type approve ")
            .unwrap()
            .strip_suffix(" to continue. Anything else cancels.")
            .unwrap();
        assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
        assert!(target.0.try_wait().unwrap().is_none());
        assert_eq!(
            fs::read_to_string(&state).unwrap(),
            format!("{window} {before}")
        );
        if matches!(review, RemoveBeforeApproval) {
            target.0.kill().unwrap();
            target.0.wait().unwrap();
        }
        let mut input = flow.0.stdin.take().unwrap();
        match review {
            Deny => writeln!(input, "deny").unwrap(),
            Approve | RemoveBeforeApproval => writeln!(input, "approve {code}").unwrap(),
        }
        drop(input);
        let status = flow.0.wait().unwrap();
        let result = std::io::read_to_string(flow.0.stdout.take().unwrap()).unwrap();
        assert_eq!(status.success(), !matches!(review, RemoveBeforeApproval));
        if matches!(review, Approve) {
            assert!(result.contains("Controller confirmed one button press."));
        } else {
            assert!(result.is_empty());
        }
        // AXPress can return before the AppKit action is delivered.
        if !matches!(review, RemoveBeforeApproval) {
            thread::sleep(Duration::from_millis(500));
            assert!(target.0.try_wait().unwrap().is_none());
        }
        assert_eq!(
            fs::read_to_string(&state).unwrap(),
            format!("{window} {expected}")
        );
    }
}
