//! Desktop protocol with disposable providers only.
use serde_json::{Value, json};
#[path = "fixtures/scripts.rs"]
mod scripts;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(windows)]
#[path = "../src/private_fs.rs"]
#[allow(dead_code)]
mod private_fs;
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn fixture_home() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    private_fs::protect(tmp.path()).unwrap();
    tmp
}

fn executable_path(dir: &Path, name: &str) -> std::path::PathBuf {
    dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn environment(dir: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    let mut vars = scripts::environment(dir);
    #[cfg(unix)]
    let path = format!("{}:/usr/bin:/bin", dir.display()).into();
    #[cfg(windows)]
    let path =
        std::env::join_paths([dir, &Path::new(env!("ProgramFiles")).join("Git/cmd")]).unwrap();
    vars.push(("PATH", path));
    vars
}

fn interrupt(child: &Child) {
    // SAFETY: this is our unreaped child in its own Windows process group.
    #[cfg(unix)]
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::*;
        assert_ne!(
            unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) },
            0
        );
    }
}

fn start(dir: &Path, request: Value) -> Child {
    start_with_flags(dir, request, &[])
}

fn start_with_flags(dir: &Path, request: Value, flags: &[&str]) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flow"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command
        .arg("desktop")
        .args(flags)
        .current_dir(dir)
        .env_clear()
        .envs(environment(dir))
        .env("HOME", dir)
        .env("CODEX_HOME", dir)
        .env("FLOW_DATA_DIR", dir.join("links"))
        .env("FLOW_ENGINE_DIR", dir)
        .env("FLOW_ENGINE_PATH", std::env::current_exe().unwrap())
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

#[test]
fn invalid_key_configuration_never_echoes_credentials_or_becomes_a_task() {
    let tmp = fixture_home();
    // Rejection must happen before accessing a Keychain, even on macOS.
    let request = json!({"op":"byok","action":"save","host":"https://bad.invalid/path",
                         "model":"fixture","key":"disposable-private-marker"});
    for flags in [&[][..], &["--plans-only"][..]] {
        let result = finish(start_with_flags(tmp.path(), request.clone(), flags));
        assert_eq!(result["event"], "error");
        assert!(!result.to_string().contains("disposable-private-marker"));
        assert!(result.get("keyPresent").is_none());
        assert!(result.get("session").is_none());
    }
    assert!(!tmp.path().join("links").exists());
}

#[test]
fn a10_plans_only_never_dispatches_a_legacy_command() {
    let tmp = fixture_home();
    let dir = tmp.path();
    // Empty text keeps even a broken dispatcher from opening a real browser.
    let browser = json!({"op":"browser","provider":"offline","text":""});
    let mut malformed = browser.clone();
    malformed["protocol"] = json!("2");
    malformed["review_mode"] = json!("plan");
    for request in [browser, malformed, json!({"op":"cancel"})] {
        let reply = finish(start_with_flags(dir, request, &["--plans-only"]));
        assert_eq!(reply["event"], "error");
        assert_eq!(reply["text"], "Invalid v2 task.");
    }
    let ordinary = finish(start(dir, json!({"op":"cancel"})));
    assert_eq!(ordinary["event"], "cancelled");
}

fn script(dir: &Path, name: &str, body: &str) {
    let path = executable_path(dir, name);
    fs::write(
        &path,
        format!("#!/bin/sh\nset -eu\necho private >&2\n{body}"),
    )
    .unwrap();
    scripts::install(&path);
}

#[test]
fn ask_requires_current_identity_trust_and_valid_text() {
    let tmp = fixture_home();
    let dir = tmp.path();
    let init = || {
        assert!(
            Command::new("git")
                .env_clear()
                .env("HOME", dir)
                .envs(environment(dir))
                .current_dir(dir)
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success()
        )
    };
    init();
    script(
        dir,
        "codex",
        r#"
cat > "$HOME/question"
while [ "$1" != --output-last-message ]; do shift; done
printf "Fixture answer" > "$2"
echo '{"type":"thread.started","thread_id":"01234567-0123-0123-0123-0123456789ab"}'
echo '{"type":"turn.completed"}'
"#,
    );
    let run = |request| finish(start(dir, request));
    let list = || run(json!({"op":"list","repo":dir}));
    let mut ask =
        json!({"op":"ask","repo":dir,"key":list()["key"],"trust":false,"text":"Question"});
    assert_eq!(run(ask.clone())["event"], "error");
    ask["trust"] = json!(true);
    ask["text"] = json!(" ");
    assert_eq!(run(ask.clone())["event"], "error");
    ask["text"] = json!("Question");
    fs::rename(dir.join(".git"), dir.join("old")).unwrap();
    init();
    assert_eq!(run(ask.clone())["event"], "error");
    assert!(!dir.join("question").exists());
    ask["key"] = list()["key"].clone();
    assert_eq!(
        run(ask.clone()),
        json!({"event":"answer","text":"Fixture answer"})
    );
    ask["conversation"] = json!("demo");
    let first = run(ask.clone());
    assert_eq!(first["event"], "answer");
    assert_eq!(first["thread"], "01234567-0123-0123-0123-0123456789ab");
    let saved = list();
    assert_eq!(saved["names"], json!(["demo"]));
    assert_eq!(saved["threads"], json!({"demo":first["thread"]}));
    assert!(
        fs::read_to_string(dir.join("question"))
            .unwrap()
            .ends_with("Question")
    );

    // A concurrent create, forget or replacement must stop before Codex.
    fs::remove_file(dir.join("question")).unwrap();
    assert_eq!(run(ask.clone())["event"], "error");
    ask["expected"] = saved["threads"]["demo"].clone();
    let link = dir.join("links/demo.json");
    let original = fs::read(&link).unwrap();
    fs::remove_file(&link).unwrap();
    assert_eq!(run(ask.clone())["event"], "error");
    let mut replacement: Value = serde_json::from_slice(&original).unwrap();
    replacement["thread"] = json!("abcdef01-0123-0123-0123-0123456789ab");
    #[cfg(windows)]
    private_fs::create_new(&link).unwrap();
    fs::write(&link, replacement.to_string()).unwrap();
    #[cfg(windows)]
    private_fs::read(&link).unwrap();
    #[cfg(unix)]
    fs::set_permissions(&link, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(list()["threads"]["demo"], replacement["thread"]);
    let rejected = run(ask.clone());
    assert_eq!(rejected["event"], "error");
    assert!(!rejected.to_string().contains("abcdef01"));
    assert!(!dir.join("question").exists());
    fs::write(&link, original).unwrap();
    assert_eq!(run(ask.clone()), first);

    script(dir, "codex", r#"touch "$HOME/running"; exec sleep 10"#);
    let child = start(dir, ask);
    let began = Instant::now();
    while !dir.join("running").exists() {
        assert!(began.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: This is our unreaped child.
    interrupt(&child);
    assert_eq!(finish(child), json!({"event":"cancelled"}));
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[test]
fn only_a_fresh_review_can_press() {
    let tmp = fixture_home();
    let dir = tmp.path();
    script(
        dir,
        "peer",
        r#"
box='{"x":0,"y":0,"width":100,"height":100}'
window='{"pid":42,"window_id":17,"app_name":"Demo","bundle_id":"demo","title":"private","bounds":'$box'}'
root='{"role":"AXWindow","subrole":"AXStandardWindow","name":"private","ref":"c1","bounds":'$box'}'
button='{"role":"AXButton","name":"Blue","ref":"c2","enabled":true,"bounds":'$box'}'
id=0
while IFS= read -r line; do
    id=$((id+1))
    case "$line" in
        *health*) data='"ax_trusted":true' ;;
        *ax_windows*) data='"roots":['$window']' ;;
        *ax_snapshot*) data='"front_window":'$window',"outline":['$root','$button']' ;;
        *ax_press*) echo "$id" >> "$HOME/press"; data='"dispatched":true' ;;
        *) exit 1 ;;
    esac
    printf '{"id":%s,"ok":true,%s}\n' "$id" "$data"
done
"#,
    );
    let controller = executable_path(dir, "peer");
    let connected = finish(start(
        dir,
        json!({"op":"controller","controller":controller}),
    ));
    assert_eq!(connected["event"], "ready");
    let identity = connected["identity"].as_str().unwrap();
    let preview = || {
        let mut child = start(
            dir,
            json!({"op":"computer","controller":controller,"identity":identity,"pid":42,"text":"Click blue."}),
        );
        let review = event(&mut child);
        assert_eq!(review["event"], "preview");
        assert_eq!(
            review["text"],
            r#"Press "Blue" once in "Demo" (PID 42, window 17)?"#
        );
        let token = review["token"].as_str().unwrap().to_owned();
        (child, json!({"op":"approve","token":token}))
    };
    let (child, old) = preview();
    assert_eq!(finish(child)["event"], "cancelled");
    let (mut child, _) = preview();
    send(&mut child, old);
    assert_eq!(finish(child)["event"], "cancelled");
    let (mut child, current) = preview();
    assert!(!dir.join("press").exists());
    send(&mut child, current);
    let outcome = finish(child);
    assert_eq!(outcome["event"], "result", "{outcome}");
    assert_eq!(fs::read_to_string(dir.join("press")).unwrap(), "8\n");

    script(dir, "replacement", r#"touch "$HOME/untrusted""#);
    fs::rename(executable_path(dir, "replacement"), &controller).unwrap();
    let rejected = finish(start(
        dir,
        json!({"op":"computer","controller":controller,"identity":identity,"pid":42,"text":"Click blue."}),
    ));
    assert_eq!(rejected["event"], "error");
    assert!(rejected["text"].as_str().unwrap().contains("Reconnect"));
    assert!(!dir.join("untrusted").exists());
}

#[test]
fn controller_change_during_health_check_requires_reconnection() {
    let tmp = fixture_home();
    let dir = tmp.path();
    script(
        dir,
        "peer",
        r#"
read -r line
peer="$HOME/peer"
if test -f "$peer.exe"; then peer="$peer.exe"; fi
mv "$peer" "$HOME/old"
cp "$HOME/old" "$peer"
echo '{"id":1,"ok":true,"ax_trusted":true}'
"#,
    );
    let rejected = finish(start(
        dir,
        json!({"op":"controller","controller":executable_path(dir,"peer")}),
    ));
    assert_eq!(rejected["event"], "error");
    assert!(rejected["text"].as_str().unwrap().contains("Reconnect"));
}

#[test]
fn interruptions_use_the_active_model_without_postprocessing_or_history() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let request = |len| json!({"op":"interruption","pcm":STANDARD.encode(vec![7; len])});
    let begin = ("POST /streams", 201, "");
    let audio = "POST /streams/19/audio";
    let end = "POST /streams/19/finish";
    fixture::with_host(
        &[
            fixture::HEALTH,
            fixture::CAPS,
            begin,
            (audio, 204, "262144"),
            (audio, 204, "1000"),
            (end, 200, r#"{"text":"Pause","processed":"different"}"#),
            fixture::HEALTH,
            fixture::CAPS,
            begin,
            (audio, 204, "16000"),
            (end, 200, r#"{"text":""}"#),
            fixture::HEALTH,
            fixture::CAPS,
            begin,
            (audio, 409, "2"),
            ("POST /streams/19/cancel", 204, ""),
        ],
        |dir, _| {
            let transcribe = |len| finish(start(dir, request(len)));
            assert_eq!(
                transcribe(263144),
                json!({"event":"transcript","text":"Pause"})
            );
            assert_eq!(transcribe(16000), json!({"event":"transcript","text":""}));
            assert_eq!(transcribe(2)["event"], "error");
            assert!(!dir.join("links").exists());
        },
    );
    let tmp = fixture_home();
    for invalid in [
        request(0),
        request(1),
        request(1_280_002),
        json!({"op":"interruption","pcm":"/%"}),
    ] {
        assert_eq!(finish(start(tmp.path(), invalid))["event"], "error");
    }
}

#[test]
fn ending_voice_chat_cancels_pending_interruption_inference() {
    fixture::with_host(
        &[
            fixture::HEALTH,
            fixture::CAPS,
            ("POST /streams", 201, ""),
            ("POST /streams/19/audio", 204, "2"),
            ("POST /streams/19/finish", 0, ""),
            ("POST /streams/19/cancel", 204, ""),
        ],
        |dir, pending| {
            let mut child = start(dir, json!({"op":"interruption","pcm":"Bwc="}));
            pending.recv_timeout(Duration::from_secs(3)).unwrap();
            // SAFETY: Our child has sent /finish and has not been reaped.
            interrupt(&child);
            wait_for_voice_exit(&mut child);
            assert_eq!(finish(child), json!({"event":"cancelled"}));
        },
    );
}

#[test]
fn recording_is_explicit_and_releases_engine_on_eof() {
    use fixture::*;
    with_host(
        &[
            HEALTH, CAPS, HEALTH, CAPS, START, CANCEL, HEALTH, CAPS, START, CANCEL, HEALTH, CAPS,
            START, FINISH,
        ],
        |dir, _| {
            assert_eq!(
                finish(start(dir, json!({"op":"status"}))),
                json!({"event":"status","version":"3.9.1","capture":true})
            );
            let record = || {
                let mut child = start(dir, json!({"op":"record"}));
                assert_eq!(event(&mut child), json!({"event":"recording"}));
                child
            };
            assert_eq!(finish(record()), json!({"event":"cancelled"}));
            let mut child = record();
            send(&mut child, json!({"op":"cancel"}));
            assert_eq!(finish(child), json!({"event":"cancelled"}));
            let mut child = record();
            send(&mut child, json!({"op":"finish"}));
            assert_eq!(event(&mut child), json!({"event":"transcribing"}));
            assert_eq!(
                finish(child),
                json!({"event":"transcript","text":"Question"})
            );
        },
    );
}

#[path = "../src/hex/fixture.rs"]
mod fixture;

// Keep stdin open so a missing auto-finish cannot pass as an EOF cancellation.
fn wait_for_voice_exit(child: &mut Child) {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() >= Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("voice capture did not finish");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn only_voice_chat_after_playback_requests_a_follow_up_capture() {
    use fixture::*;
    let room = (LEVELS.0, 200, "room");
    for (request, source) in [
        (json!({"op":"record","autoFinish":true}), "Flow"),
        (
            json!({"op":"record","autoFinish":true,"afterPlayback":false}),
            "Flow",
        ),
        (
            json!({"op":"record","autoFinish":true,"afterPlayback":true}),
            "Flow Voice follow-up",
        ),
    ] {
        with_capture_source(source, &[HEALTH, CAPS, START, room, CANCEL], |dir, _| {
            let mut child = start(dir, request);
            assert_eq!(event(&mut child), json!({"event":"recording"}));
            send(&mut child, json!({"op":"cancel"}));
            assert_eq!(finish(child), json!({"event":"cancelled"}));
        });
    }
}

#[test]
fn cancelling_while_the_microphone_opens_never_reports_listening() {
    use fixture::*;
    for startup in ["pending", "opening"] {
        let pending = (LEVELS.0, 200, startup);
        with_capture_source(
            "Flow Voice follow-up",
            &[HEALTH, CAPS, START, pending, CANCEL],
            |dir, subscribed| {
                let mut child = start(
                    dir,
                    json!({"op":"record","autoFinish":true,"afterPlayback":true}),
                );
                subscribed.recv_timeout(Duration::from_secs(3)).unwrap();
                send(&mut child, json!({"op":"cancel"}));
                wait_for_voice_exit(&mut child);
                assert_eq!(event(&mut child), json!({"event":"cancelled"}));
            },
        );
    }
}

#[test]
fn voice_chat_counts_the_first_meter_reading_towards_a_short_reply() {
    use fixture::*;
    // Exactly five voiced levels followed by a pause. Losing even the first
    // one would leave the detector waiting for more speech.
    let speech = (LEVELS.0, 200, "question");
    with_host(
        &[HEALTH, CAPS, START, speech, VOICE_PAUSE, CANCEL],
        |dir, _| {
            let mut child = start(dir, json!({"op":"record","autoFinish":true}));
            wait_for_voice_exit(&mut child);
            assert_eq!(event(&mut child), json!({"event":"recording"}));
            assert_eq!(event(&mut child), json!({"event":"transcribing"}));
            assert_eq!(
                finish(child),
                json!({"event":"transcript","text":"Question"})
            );
        },
    );
}

#[test]
fn spoken_command_needs_no_finish_and_is_withheld_if_the_mic_cannot_be_released() {
    use fixture::*;
    // A Computer Use turn only returns words. The separate plan request
    // must never get a command from a capture that failed to close.
    let levels = (LEVELS.0, 200, "question");
    let pause = (VOICE_PAUSE.0, 200, r#"{"transcript":"Open Calculator."}"#);
    for release in [CANCEL, (CANCEL.0, 409, "private")] {
        with_host(&[HEALTH, CAPS, START, levels, pause, release], |dir, _| {
            let mut child = start(dir, json!({"op":"record","autoFinish":true}));
            wait_for_voice_exit(&mut child);
            assert_eq!(event(&mut child)["event"], "recording");
            assert_eq!(event(&mut child)["event"], "transcribing");
            let result = finish(child);
            if release == CANCEL {
                assert_eq!(
                    result,
                    json!({"event":"transcript","text":"Open Calculator."})
                );
            } else {
                assert_eq!(result["event"], "error");
                assert!(!result.to_string().contains("Calculator"));
                assert!(!result.to_string().contains("private"));
            }
        });
    }
}

#[test]
fn voice_chat_keeps_listening_after_repeated_noise_until_words_arrive() {
    use fixture::*;
    let pause = (LEVELS.0, 200, "question");
    // One start and one levels subscription. The next sound arrives
    // before the server answers the preceding pause.
    let script = [
        HEALTH,
        CAPS,
        START,
        pause,
        (VOICE_PAUSE.0, 200, "empty"),
        (VOICE_PAUSE.0, 200, "blank"),
        (VOICE_PAUSE.0, 200, "punctuation"),
        VOICE_PAUSE,
        CANCEL,
    ];
    with_capture_source("Flow Voice follow-up", &script, |dir, _| {
        let mut child = start(
            dir,
            json!({"op":"record","autoFinish":true,"afterPlayback":true}),
        );
        // Keep the original input pipe open and send nothing else.
        for _ in 0..4 {
            assert_eq!(event(&mut child), json!({"event":"recording"}));
            assert_eq!(event(&mut child), json!({"event":"transcribing"}));
        }
        wait_for_voice_exit(&mut child);
        assert_eq!(
            finish(child),
            json!({"event":"transcript","text":"Question"})
        );
    });
}

fn stop_voice(mut child: Child, eof: bool) {
    if eof {
        drop(child.stdin.take());
    } else {
        send(&mut child, json!({"op":"cancel"}));
    }
    wait_for_voice_exit(&mut child);
    assert_eq!(finish(child), json!({"event":"cancelled"}));
}

#[test]
fn voice_chat_stop_and_eof_discard_a_pending_automatic_transcription() {
    use fixture::*;
    let pause = (LEVELS.0, 200, "question");
    let pending = (VOICE_PAUSE.0, 0, "");
    for eof in [false, true] {
        with_host(
            &[HEALTH, CAPS, START, pause, pending, CANCEL],
            |dir, finishing| {
                let mut child = start(dir, json!({"op":"record","autoFinish":true}));
                assert_eq!(event(&mut child)["event"], "recording");
                assert_eq!(event(&mut child)["event"], "transcribing");
                // Only cancellation can release this reply. No new level or
                // capture will arrive to wake a blocked helper.
                finishing.recv_timeout(Duration::from_secs(3)).unwrap();
                stop_voice(child, eof);
            },
        );
    }
}

#[test]
fn voice_chat_stop_during_recovery_prevents_a_second_capture() {
    use fixture::*;
    let pause = (LEVELS.0, 200, "question");
    let slow = (VOICE_PAUSE.0, 200, "slow");
    for command in ["cancel", "finish"] {
        with_host(
            &[HEALTH, CAPS, START, pause, slow, CANCEL],
            |dir, checking| {
                let mut child = start(dir, json!({"op":"record","autoFinish":true}));
                assert_eq!(event(&mut child)["event"], "recording");
                assert_eq!(event(&mut child)["event"], "transcribing");
                checking.recv_timeout(Duration::from_secs(3)).unwrap();
                send(&mut child, json!({"op":command}));
                wait_for_voice_exit(&mut child);
                let expected = match command {
                    "finish" => json!({"event":"transcript","text":""}),
                    _ => json!({"event":"cancelled"}),
                };
                assert_eq!(finish(child), expected);
            },
        );
    }
}

#[test]
fn voice_chat_stop_and_eof_still_reach_the_same_microphone_after_noise() {
    use fixture::*;
    let pause = (LEVELS.0, 200, "question");
    let blank = (VOICE_PAUSE.0, 200, "quiet");
    for eof in [false, true] {
        with_host(&[HEALTH, CAPS, START, pause, blank, CANCEL], |dir, _| {
            let mut child = start(dir, json!({"op":"record","autoFinish":true}));
            assert_eq!(event(&mut child)["event"], "recording");
            assert_eq!(event(&mut child)["event"], "transcribing");
            assert_eq!(event(&mut child)["event"], "recording");
            stop_voice(child, eof);
        });
    }
}

#[test]
fn explicitly_finishing_an_empty_recording_never_reopens_the_mic() {
    use fixture::*;
    let blank = (FINISH.0, 200, "blank");
    let room = (LEVELS.0, 200, "room");
    with_capture_source(
        "Flow Voice follow-up",
        &[HEALTH, CAPS, START, room, blank],
        |dir, _| {
            let mut child = start(
                dir,
                json!({"op":"record","autoFinish":true,"afterPlayback":true}),
            );
            assert_eq!(event(&mut child)["event"], "recording");
            send(&mut child, json!({"op":"finish"}));
            wait_for_voice_exit(&mut child);
            assert_eq!(event(&mut child)["event"], "transcribing");
            assert_eq!(finish(child), json!({"event":"transcript","text":""}));
        },
    );
    with_host(&[HEALTH, CAPS, START, blank], |dir, _| {
        let mut child = start(dir, json!({"op":"record"}));
        assert_eq!(event(&mut child)["event"], "recording");
        send(&mut child, json!({"op":"finish"}));
        assert_eq!(event(&mut child)["event"], "transcribing");
        assert_eq!(
            finish(child),
            json!({"event":"error","text":"No words received"})
        );
    });
}

#[test]
fn after_playback_requires_voice_chat_before_contacting_the_engine() {
    let tmp = fixture_home();
    for request in [
        json!({"op":"record","afterPlayback":true}),
        json!({"op":"record","afterPlayback":true,"autoFinish":false}),
    ] {
        assert_eq!(
            finish(start(tmp.path(), request)),
            json!({"event":"error","text":"Playback follow-ups require voice chat."})
        );
    }
}

// A parallel fork can briefly inherit the writable descriptor of a fixture
// copy before exec closes it. Retry only a refused spawn, never a child that
// started, and propagate a persistent error with its original OS details.
fn spawn_bundle_fixture(command: &mut Command) -> Child {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match command.spawn() {
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            result => return result.unwrap(),
        }
    }
}

// The fixture runs under the engine's bundle filename. No installed app or
// personal discovery document participates in this test.
#[test]
fn bundled_capture_checks_the_sibling_process_before_authentication() {
    use fixture::*;
    let executable = std::env::current_exe().unwrap();
    if executable.ends_with(executable_path(Path::new(""), "FlowVoice")) {
        let bin = executable.parent().unwrap();
        with_host(&[HEALTH, CAPS, START, FINISH], |root, _| {
            let start = |path: &Path| {
                let mut command = Command::new(path);
                command
                    .arg("desktop")
                    .env_clear()
                    .env("HOME", root)
                    .envs(environment(root))
                    .env("FLOW_ENGINE_DIR", root)
                    .env("FLOW_ENGINE_PATH", &executable)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                let mut child = spawn_bundle_fixture(&mut command);
                send(&mut child, json!({"op":"record"}));
                child
            };
            let error = finish(start(&executable_path(
                bin,
                "Other.app/Contents/MacOS/flow",
            )));
            assert_eq!(error["event"], "error");
            assert!(error["text"].as_str().unwrap().contains("does not belong"));
            let mut own = start(&executable_path(bin, "flow"));
            assert_eq!(event(&mut own)["event"], "recording");
            send(&mut own, json!({"op":"finish"}));
            assert_eq!(event(&mut own)["event"], "transcribing");
            assert_eq!(finish(own)["text"], "Question");
        });
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("Flow.app/Contents/MacOS");
    let other = bin.join("Other.app/Contents/MacOS");
    fs::create_dir_all(&other).unwrap();
    for folder in [&bin, &other] {
        fs::copy(env!("CARGO_BIN_EXE_flow"), executable_path(folder, "flow")).unwrap();
    }
    script(&other, "FlowVoice", "exit 1");
    let engine = executable_path(&bin, "FlowVoice");
    fs::copy(executable, &engine).unwrap();
    let mut command = Command::new(engine);
    command
        .args([
            "--exact",
            "bundled_capture_checks_the_sibling_process_before_authentication",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let result = spawn_bundle_fixture(&mut command)
        .wait_with_output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
}

#[test]
fn rewrite_returns_only_a_preview_and_rejects_invalid_inputs() {
    let tmp = fixture_home();
    let dir = tmp.path();
    script(
        dir,
        "codex",
        r#"
test "$1 $2" = 'exec --ephemeral'
if command -v cygpath >/dev/null; then
    test "$PWD" -ef "$HOME/task"
else
    test "$PWD" = "$HOME/task"
fi
case "$*" in *'--sandbox read-only'*'--disable shell_tool'*'--disable apps'*) ;; *) exit 3 ;; esac
data=$(cat)
case "$data" in *'Make brief'*'Draft only'*) ;; *) exit 4 ;; esac
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"text":"Preview only"}' > "$2"
"#,
    );
    let run = |prompt: &str, text: &str| {
        finish(start(
            dir,
            json!({"op":"rewrite","prompt":prompt,"text":text}),
        ))
    };
    assert_eq!(
        run("Make brief", "Draft only"),
        json!({"event":"preview","text":"Preview only"})
    );
    for (prompt, text) in [("Make brief", "  "), ("", "Draft only"), ("x", "\0")] {
        assert_eq!(run(prompt, text)["event"], "error");
    }
    script(
        dir,
        "codex",
        r#"while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"text":"private","steps":[1]}' > "$2""#,
    );
    let malformed = run("Make brief", "Draft only");
    assert_eq!(malformed["event"], "error");
    assert!(!malformed.to_string().contains("private"));
    assert!(!dir.join("links").exists());
}

#[test]
fn discovery_is_passive_and_an_unavailable_choice_never_falls_back() {
    let tmp = fixture_home();
    let dir = tmp.path();
    let run = |request| finish(start(dir, request));
    let catalog = || run(json!({"op":"providers"}));
    let choose = |id| run(json!({"op":"providers","select":id}));
    for id in ["codex", "kiro-cli", "opencode", "kimi", "agy"] {
        script(dir, id, "touch \"$HOME/called\"; exit 1");
    }
    let local = dir.join(".local/bin");
    fs::create_dir_all(&local).unwrap();
    script(&local, "claude", "touch \"$HOME/called\"; exit 1");
    let discovered = catalog();
    let options = discovered["providers"].as_array().unwrap();
    assert_eq!(options.len(), 6);
    assert!(options.iter().all(|p| p["installed"] == true));
    assert_eq!(discovered["selected"], "codex");
    for provider in options {
        let id = provider["id"].as_str().unwrap();
        assert_eq!(choose(id)["selected"], id);
        assert_eq!(catalog()["selected"], id);
    }
    assert_eq!(choose("/bin/sh")["event"], "error");
    // The picker order can change. Remove the explicitly selected executable.
    assert_eq!(choose("agy")["selected"], "agy");
    fs::remove_file(executable_path(dir, "agy")).unwrap();
    assert_eq!(choose("agy")["event"], "error");
    let current = catalog();
    assert_eq!(current["selected"], "agy");
    assert!(
        current["providers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "agy" && p["installed"] == false)
    );
    let rewrite =
        |id| run(json!({"op":"rewrite","provider":id,"text":"A sample","prompt":"Make brief"}));
    assert_eq!(rewrite("codex")["event"], "error");
    assert_eq!(rewrite("agy")["event"], "error");
    fs::write(dir.join("ai-provider"), "unexpected").unwrap();
    assert_eq!(catalog()["selected"], "");
    assert_eq!(rewrite("codex")["event"], "error");
    assert_eq!(choose("claude")["selected"], "claude");
    assert!(!dir.join("called").exists());
}

#[test]
fn meetings_request_structured_fields_and_reject_plain_rewrites() {
    let tmp = fixture_home();
    let dir = tmp.path();
    let run = |kind: &str| {
        finish(start(
            dir,
            json!({
                "op":"rewrite","provider":"codex","meeting":kind,"prompt":"Make notes","text":"Sample meeting"
            }),
        ))
    };
    script(
        dir,
        "codex",
        r#"
while [ "$1" != --output-schema ]; do shift; done
schema=$(cat "$2")
case "$schema" in *title*summary*|*summary*title*) ;; *) exit 3;; esac
while [ "$1" != --output-last-message ]; do shift; done
printf '%s' '{"title":"Fixture","summary":"Meeting"}' > "$2"
"#,
    );
    let result = run("notes");
    assert_eq!(result["event"], "preview");
    let notes: Value = serde_json::from_str(result["text"].as_str().unwrap()).unwrap();
    assert_eq!(notes, json!({"title":"Fixture","summary":"Meeting"}));
    assert_eq!(run("chapter")["event"], "error");
    assert_eq!(run("unknown")["event"], "error");
    script(
        dir,
        "codex",
        r#"
while [ "$1" != --output-last-message ]; do shift; done
printf '%s' '{"text":"Wrong shape"}' > "$2"
"#,
    );
    assert_eq!(run("notes")["event"], "error");
}

#[test]
fn ask_keeps_the_live_count_current_after_a_burst_and_ignores_replays() {
    let tmp = fixture_home();
    let dir = tmp.path();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", dir)
            .envs(environment(dir))
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    let key = finish(start(dir, json!({"op":"list","repo":dir})))["key"].clone();
    script(
        dir,
        "codex",
        r#"
cat >/dev/null
while [ "$1" != --output-last-message ]; do shift; done
i=0
while [ "$i" -lt 90 ]; do
    printf '{"type":"item.completed","item":{"type":"command_execution","id":"%s","status":"completed","exit_code":0}}\n' "$i"
    i=$((i + 1))
done
echo '{"type":"item.completed","item":{"type":"command_execution","id":"ignored","status":"completed","exit_code":1}}'
echo '{"type":"item.completed","item":{"type":"web_search","id":"search"}}'
echo '{"type":"item.completed","item":{"type":"mcp_tool_call","id":"tool","status":"completed"}}'
echo '{"type":"item.completed","item":{"type":"command_execution","status":"completed","exit_code":0}}'
echo '{"type":"item.started","item":{"type":"command_execution","id":"next"}}'
echo '{"type":"item.completed","item":{"type":"mcp_tool_call","id":"tool","status":"completed"}}'
echo '{"type":"turn.completed"}'
printf 'Answer' > "$2"
"#,
    );
    let request = json!({"op":"ask","trust":true,"repo":dir,"key":key,"text":"Question","provider":"codex","progress":true});
    let mut child = start(dir, request);
    let mut last_live = Value::Null;
    loop {
        let update = event(&mut child);
        assert_eq!(update["event"], "progress");
        if update["stage"] == "finishing" {
            assert_eq!(last_live["stage"], "command");
            assert_eq!(last_live["activity"], update["activity"]);
            assert_eq!(
                update["activity"],
                json!({"command":90,"read":0,"search":1,"agent":0,"tool":1,"last":"tool"})
            );
            break;
        }
        last_live = update;
    }
    assert_eq!(finish(child), json!({"event":"answer","text":"Answer"}));
}

#[test]
fn ask_streams_safe_activity_before_the_answer_only_when_requested() {
    let tmp = fixture_home();
    let dir = tmp.path();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", dir)
            .envs(environment(dir))
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    let key = finish(start(dir, json!({"op":"list","repo":dir})))["key"].clone();
    script(
        dir,
        "codex",
        r#"
cat >/dev/null
while [ "$1" != --output-last-message ]; do shift; done
echo '{"type":"thread.started","thread_id":"01234567-0123-0123-0123-0123456789ab"}'
echo '{"type":"turn.started"}'
printf '{"type":"item.started","item":{"type":"command_'
sleep .05
echo 'execution","id":"private-id","command":"private command"}}'
echo '{"type":"item.completed","item":{"type":"command_execution","id":"private-id","status":"completed","exit_code":0,"aggregated_output":"private output"}}'
echo '{"type":"item.completed","item":{"type":"command_execution","id":"private-id","status":"completed","exit_code":0}}'
echo '{"type":"item.completed","item":{"type":"command_execution","id":"failed","status":"failed","exit_code":1}}'
echo '{"type":"item.completed","item":{"type":"command_execution","id":"another","status":"completed","exit_code":0}}'
echo '{"type":"item.completed","item":{"type":"collab_tool_call","id":"agent","status":"completed","tool":"spawn_agent"}}'
echo '{"type":"item.updated","item":{"type":"todo_list","items":[{"text":"private plan"}]}}'
echo '{"type":"progress","stage":"private spoof"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"private partial"}}'
echo '{"type":"turn.completed"}'
printf 'Only the final answer' > "$2"
"#,
    );
    let mut request = json!({"op":"ask","trust":true,"repo":dir,"key":key,"conversation":"test","text":"Question","provider":"codex","progress":true});
    let mut child = start(dir, request.clone());
    for stage in ["starting", "running", "command"] {
        assert_eq!(event(&mut child), json!({"event":"progress","stage":stage}));
    }
    for (stage, commands, agents, last) in [
        ("reviewing", 1, 0, "command"),
        ("working", 1, 0, "command"),
        ("reviewing", 2, 0, "command"),
        ("reviewing", 2, 1, "agent"),
        ("planning", 2, 1, "agent"),
        ("responding", 2, 1, "agent"),
        ("finishing", 2, 1, "agent"),
    ] {
        assert_eq!(
            event(&mut child),
            json!({"event":"progress","stage":stage,
                "activity":{"command":commands,"read":0,"search":0,"agent":agents,"tool":0,"last":last}
            })
        );
    }
    let result = finish(child);
    assert_eq!(
        result,
        json!({"event":"answer","text":"Only the final answer","thread":"01234567-0123-0123-0123-0123456789ab"})
    );
    request["expected"] = result["thread"].clone();
    request["progress"] = json!(false);
    assert_eq!(finish(start(dir, request)), result);
}

#[test]
fn ask_sends_only_append_only_final_speech_before_the_cli_exits() {
    let tmp = fixture_home();
    let dir = tmp.path();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", dir)
            .envs(environment(dir))
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    let key = finish(start(dir, json!({"op":"list","repo":dir})))["key"].clone();
    script(
        dir,
        "codex",
        r#"
cat >/dev/null
while [ "$1" != --output-last-message ]; do shift; done
echo '{"type":"item.completed","item":{"id":"a","type":"agent_message","phase":"commentary","text":"private update"}}'
echo '{"type":"item.completed","item":{"id":"b","type":"agent_message","text":"private partial"}}'
echo '{"type":"item.completed","item":{"id":"c","type":"reasoning","phase":"final_answer","text":"private reasoning"}}'
echo '{"type":"item.updated","item":{"id":"d","type":"agent_message","phase":"final_answer","text":"The first sentence."}}'
i=0
while ! test -e "$HOME/proceed"; do
    i=$((i+1))
    test "$i" -lt 100
    sleep .05
done
echo '{"type":"item.updated","item":{"id":"d","type":"agent_message","phase":"final_answer","text":"The first sentence."}}'
echo '{"type":"item.completed","item":{"id":"d","type":"agent_message","phase":"final_answer","text":"The first sentence. Hello!"}}'
echo '{"type":"item.updated","item":{"id":"d","type":"agent_message","phase":"final_answer","text":"private replacement"}}'
echo '{"type":"item.completed","item":{"id":"d","type":"agent_message","phase":"final_answer","text":"The first sentence. Hello! private gap"}}'
printf '%s' 'The first sentence. Hello!' > "$2"
"#,
    );
    let request = json!({"op":"ask","trust":true,"repo":dir,"key":key,"text":"Question",
                         "provider":"codex","progress":true,"streamSpeech":true});
    let mut child = start(dir, request);
    let mut deltas = Vec::new();
    loop {
        let e = event(&mut child);
        assert!(!e.to_string().contains("private"));
        match e["event"].as_str() {
            Some("speech") => {
                deltas.push(e["text"].clone());
                if deltas.len() == 1 {
                    fs::write(dir.join("proceed"), "").unwrap();
                }
            }
            Some("progress") => {}
            Some("answer") => {
                assert_eq!(e["text"], "The first sentence. Hello!");
                break;
            }
            _ => panic!("Unexpected event: {e}"),
        }
    }
    assert_eq!(deltas, ["The first sentence.", " Hello!"]);
    assert!(child.wait().unwrap().success());
}
