use super::*;
use std::{fs, path::PathBuf};
use tempfile::TempDir;

fn replies() -> Vec<Value> {
    let root = json!({"pid":42,"window_id":17,"app_name":"App","bundle_id":"demo","title":"private",
        "bounds":{"x":0,"y":0,"width":300,"height":200}});
    let windows = json!({"roots":[root]});
    let snapshot = json!({"front_window":root,"outline":[
        {"role":"AXWindow","subrole":"AXStandardWindow","ref":"c1","name":root["title"],"bounds":root["bounds"]},
        {"role":"AXButton","ref":"c2","name":"Blue","enabled":true,
         "bounds":{"x":15,"y":20,"width":60,"height":20}}]});
    vec![
        json!({"ax_trusted":true}),
        windows.clone(),
        snapshot.clone(),
        windows.clone(),
        windows.clone(),
        snapshot,
        windows,
        json!({"dispatched":true}),
    ]
}

#[cfg(unix)]
pub(super) fn install_controller(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let script = format!("#!/bin/sh\nif [ \"$1\" = --probe ]; then exit 0; fi\n{body}");
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();

    // A concurrent fork may still hold our writable descriptor until exec.
    // Probe before opening a session. Never replay a protocol request.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match std::process::Command::new(path).arg("--probe").spawn() {
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            result => {
                assert!(result.unwrap().wait().unwrap().success());
                break;
            }
        }
    }
}

struct Fixture {
    _dir: TempDir,
    executable: PathBuf,
    log: PathBuf,
}

impl Fixture {
    fn new(mut replies: Vec<Value>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("controller");
        #[cfg(unix)]
        let log = dir.path().join("log");
        #[cfg(windows)]
        let log = executable.with_extension("requests");
        #[cfg(windows)]
        install_controller(&executable, &mut replies);
        #[cfg(unix)]
        {
            let mut script = String::from("set -e\n");
            for (index, reply) in replies.iter_mut().enumerate() {
                reply["id"] = json!(index + 1);
                if reply["ok"].is_null() {
                    reply["ok"] = json!(true);
                }
                script.push_str(&format!(
                    r#"IFS= read -r line
printf '%s\n' "$line" >> "${{0%/*}}/log"
printf '%s\n' '{reply}'
"#
                ));
            }
            script.push_str("IFS= read -r line\nexit 1\n");
            install_controller(&executable, &script);
        }
        Self {
            _dir: dir,
            executable,
            log,
        }
    }

    fn requests(&self) -> Vec<Value> {
        fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn presses(&self) -> usize {
        self.requests()
            .iter()
            .filter(|request| request["cmd"] == "ax_press")
            .count()
    }

    fn propose(&self) -> Result<Task> {
        Task::propose(&self.executable, 42, "Click the blue button.")
    }
}

#[test]
fn exact_scoped_protocol_and_single_approval() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    assert_eq!(label("Press Save")?, "Save");
    assert!(label("Do not press Save").is_err());
    let fake = Fixture::new(replies());
    let mut task = fake.propose()?;
    assert_eq!(
        task.preview(),
        r#"Press "Blue" once in "App" (PID 42, window 17)?"#
    );
    assert_eq!(fake.presses(), 0);
    task.approve()?;
    assert!(task.approve().is_err());
    let list = |id: u32| {
        #[cfg(windows)]
        let frame = json!({"cmd":"ax_windows","id":id,"pid":42});
        #[cfg(unix)]
        let frame = json!({"cmd":"ax_windows","id":id});
        frame
    };
    assert_eq!(
        fake.requests(),
        vec![
            json!({"cmd":"health","id":1}),
            list(2),
            json!({"cmd":"ax_snapshot","pid":42,"max_nodes":MAX_NODES,"id":3}),
            list(4),
            list(5),
            json!({"cmd":"ax_snapshot","pid":42,"max_nodes":MAX_NODES,"id":6}),
            list(7),
            json!({"cmd":"ax_press","ref":"c2","id":8}),
        ]
    );
    Ok(())
}

#[test]
fn stopped_task_cannot_dispatch() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let fake = Fixture::new(replies());
    let mut task = fake.propose()?;
    task.stop();
    assert!(task.approve().is_err());
    assert_eq!(fake.requests().len(), 4);
    assert_eq!(fake.presses(), 0);
    Ok(())
}

#[test]
fn ambiguous_or_changed_target_consumes_approval() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for case in 0..6 {
        let mut data = replies();
        match case {
            0 => data[5]["front_window"]["pid"] = json!(99),
            1 => data[5]["outline"][1]["bounds"]["x"] = json!(55),
            2 => data[5]["outline"][1]["enabled"] = json!(false),
            3 => data[5]["outline"][1]["ref"] = json!("c3"),
            4 => {
                let duplicate = data[5]["outline"][1].clone();
                data[5]["outline"].as_array_mut().unwrap().push(duplicate);
            }
            _ => data[6]["roots"][0]["window_id"] = json!(18),
        }
        let fake = Fixture::new(data);
        let mut task = fake.propose()?;
        assert!(task.approve().is_err());
        assert!(task.approve().is_err());
        assert_eq!(fake.presses(), 0);
    }
    Ok(())
}

#[test]
fn permission_check_and_uncertain_dispatch_do_not_leak_or_retry() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let denied = Fixture::new(vec![json!({"ax_trusted":false})]);
    assert!(check(&denied.executable).is_err());
    assert_eq!(denied.requests().len(), 1);
    let mut data = replies();
    data[7] = json!({"ok":false,"error":"private"});
    let fake = Fixture::new(data);
    let mut task = fake.propose()?;
    let error = task.approve().unwrap_err();
    assert!(!format!("{error:#}").contains("private"));
    assert!(task.approve().is_err());
    assert_eq!(fake.presses(), 1);
    Ok(())
}

#[test]
fn empty_accessibility_outline_blocks_review_and_invalidates_approval() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for index in [2, 5] {
        let mut data = replies();
        data[index]["outline"] = json!([]);
        let fake = Fixture::new(data);
        let error = if index == 2 {
            fake.propose().err().expect("must block review")
        } else {
            let mut task = fake.propose()?;
            let error = task.approve().unwrap_err();
            assert!(task.approve().is_err());
            error
        };
        assert!(error.to_string().contains("Mac is unlocked"));
        assert_eq!(fake.presses(), 0);
    }
    Ok(())
}

#[test]
fn reject_unscoped_or_incomplete_proposals() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for case in 0..3 {
        let mut data = replies();
        match case {
            0 => {
                let mut other = data[1]["roots"][0].clone();
                other["window_id"] = json!(18);
                data[1]["roots"].as_array_mut().unwrap().push(other);
            }
            1 => data[2]["outline"][1]["bounds"]["x"] = json!(301),
            _ => data[2]["outline"]
                .as_array_mut()
                .unwrap()
                .resize(MAX_NODES, Value::Null),
        }
        let fake = Fixture::new(data);
        assert!(fake.propose().is_err());
        assert_eq!(fake.presses(), 0);
    }
}

#[test]
fn reject_overlapping_panels_and_missing_or_ambiguous_window_evidence() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for case in 0..9 {
        let mut data = replies();
        let nodes = data[5]["outline"].as_array_mut().unwrap();
        match case {
            0 => nodes[0]["subrole"] = json!("AXFloatingWindow"),
            1 => nodes[0]["bounds"]["width"] = json!(250),
            2 => nodes[0]["name"] = json!("Another window"),
            3 => nodes[0]["role"] = json!("AXApplication"),
            4 => nodes[0]["subrole"] = json!("AXDialog"),
            5 => nodes.push(json!({"role":"AXSheet","ref":"c3"})),
            6 => nodes.push(json!({"role":"AXWindow","ref":"c3"})),
            7 => nodes[0]["ref"] = json!("c7"),
            _ => {
                nodes.remove(0);
                nodes[0]["ref"] = json!("c1");
            }
        }
        let fake = Fixture::new(data);
        let mut task = fake.propose()?;
        assert!(task.approve().is_err());
        assert_eq!(fake.presses(), 0);
    }
    Ok(())
}

#[test]
fn missing_visible_title_still_requires_stable_accessibility_title() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut data = replies();
    for index in [1, 3, 4, 6] {
        data[index]["roots"][0]["title"] = json!("");
    }
    for index in [2, 5] {
        data[index]["front_window"]["title"] = json!("");
    }
    data[5]["outline"][0]["name"] = json!("Different window");
    let fake = Fixture::new(data);
    let mut task = fake.propose()?;
    assert!(task.approve().is_err());
    assert_eq!(fake.presses(), 0);
    Ok(())
}

#[cfg(windows)]
pub(super) fn install_controller(path: &std::path::Path, replies: &mut [Value]) {
    static EXE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let bytes = EXE.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("controller.exe");
        assert!(
            std::process::Command::new("rustc")
                .args(["--edition=2024", "tests/fixtures/controller.rs", "-o"])
                .arg(&out)
                .status()
                .unwrap()
                .success()
        );
        fs::read(out).unwrap()
    });
    let mut lines = String::new();
    for (index, reply) in replies.iter_mut().enumerate() {
        reply["id"] = json!(index + 1);
        if reply["ok"].is_null() {
            reply["ok"] = json!(true);
        }
        lines.push_str(&reply.to_string());
        lines.push('\n');
    }
    fs::write(path.with_extension("replies"), lines).unwrap();
    fs::write(path, bytes).unwrap();
}
