//! Stop the real CLI at protocol boundaries using only a disposable JSONL peer.
#![cfg(unix)]

use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const HELPER: &str = r#"#!/bin/sh
set -eu
dir=${0%/*}
echo "$$" >> "$dir/pid"
echo raw-fixture >&2
bounds='{"x":0,"y":0,"width":300,"height":200}'
window='{"pid":42,"window_id":17,"app_name":"App","bundle_id":"demo","title":"raw-fixture","bounds":'$bounds'}'
root='{"role":"AXWindow","subrole":"AXStandardWindow","name":"raw-fixture","ref":"c1","bounds":'$bounds'}'
button='{"role":"AXButton","name":"Blue","ref":"c2","enabled":true,"bounds":{"x":15,"y":20,"width":60,"height":20}}'
id=0
while IFS= read -r line; do
    id=$((id+1))
    echo "$line" >> "$dir/requests"
    case "$id" in
        1) data='"ax_trusted":true' ;;
        2|4|5|7) data='"roots":['$window']' ;;
        3|6) data='"front_window":'$window',"outline":['$root','$button']' ;;
        8) data='"dispatched":true' ;;
        *) exit 1 ;;
    esac
    if [ -e "$dir/hold-$id" ]; then
        : > "$dir/paused"
        # If not stopped, return success well within the controller timeout.
        /bin/sleep 2
    fi
    printf '{"id":%s,"ok":true,%s}\n' "$id" "$data"
done
"#;

struct Flow(Child);

impl Drop for Flow {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "Flow timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

fn interrupt(last_request: usize, signal: i32) {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| dir.path().join(name);
    let helper = file("flow-noca-ctrl");
    fs::write(&helper, HELPER).unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
    if last_request > 4 {
        File::create(file(&format!("hold-{last_request}"))).unwrap();
    }
    let mut flow = Flow(
        Command::new(env!("CARGO_BIN_EXE_flow"))
            .args(["computer", "--controller"])
            .arg(helper)
            .args(["--pid", "42", "--text", "Click the blue button."])
            .stdin(Stdio::piped())
            .stderr(File::create(file("stderr")).unwrap())
            .stdout(File::create(file("stdout")).unwrap())
            .spawn()
            .unwrap(),
    );
    let read = |name: &str| fs::read_to_string(file(name)).unwrap();
    let code = until(|| {
        assert!(
            flow.0.try_wait().unwrap().is_none(),
            "CLI exited before review"
        );
        read("stderr").lines().find_map(|line| {
            line.strip_prefix("Type approve ")?
                .strip_suffix(" to continue. Anything else cancels.")
                .map(str::to_owned)
        })
    });
    assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
    assert!(read("stderr").contains("Press \"Blue\" once in \"App\" (PID 42, window 17)?"));
    if last_request > 4 {
        writeln!(flow.0.stdin.as_mut().unwrap(), "approve {code}").unwrap();
        until(|| file("paused").exists().then_some(()));
    }
    // SAFETY: Flow is our own unreaped child.
    assert_eq!(unsafe { libc::kill(flow.0.id() as i32, signal) }, 0);
    let status = until(|| flow.0.try_wait().unwrap());
    assert_eq!(status.code(), Some(1));
    let pid: i32 = read("pid").trim().parse().unwrap();
    // SAFETY: signal 0 only probes whether the helper (even a zombie) exists.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH)
    );
    let stderr = read("stderr");
    assert!(stderr.contains("Cancelled"));
    if last_request == 8 {
        assert!(stderr.contains("Press unconfirmed"));
    }
    assert!(!stderr.contains("raw-fixture"));
    assert!(read("stdout").is_empty());
    let requests = read("requests");
    let commands: Vec<_> = requests
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            request["cmd"].as_str().unwrap().to_owned()
        })
        .collect();
    let expected = [
        "health",
        "ax_windows",
        "ax_snapshot",
        "ax_windows",
        "ax_windows",
        "ax_snapshot",
        "ax_windows",
        "ax_press",
    ];
    assert_eq!(commands, &expected[..last_request]);
}

#[test]
fn termination_during_review_reaps_controller() {
    interrupt(4, libc::SIGTERM);
}

#[test]
fn interrupt_during_reinspection_prevents_dispatch() {
    interrupt(6, libc::SIGINT);
}

#[test]
fn termination_after_dispatch_does_not_retry_or_report_success() {
    interrupt(8, libc::SIGTERM);
}
