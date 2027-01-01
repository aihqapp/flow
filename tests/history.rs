//! Reopen a pre-existing Codex CLI 0.174 session via separate desktop processes.
#[cfg(windows)]
#[path = "fixtures/windows_history.rs"]
mod native;
#[cfg(windows)]
#[path = "../src/private_fs.rs"]
mod private_fs;
use serde_json::{Value, json};
#[cfg(windows)]
use std::fs::hard_link as unsafe_link;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink as unsafe_link};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const ID: &str = "01234567-0123-0123-0123-0123456789ab";

#[cfg(unix)]
fn environment(root: &Path) -> [(&str, String); 1] {
    [("PATH", format!("{}:/usr/bin:/bin", root.display()))]
}
#[cfg(windows)]
use native::environment;
fn run(root: &Path, request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env("CODEX_HOME", root.join("home"))
        .env("FLOW_DATA_DIR", root.join("links"))
        .envs(environment(root))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let event: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!event.to_string().contains("SECRET_SENTINEL"));
    event
}

fn write_private(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    #[cfg(windows)]
    private_fs::open_or_create(path.as_ref())?;
    fs::write(path, data)
}
fn setup(root: &Path) -> (Value, PathBuf, String) {
    #[cfg(windows)]
    private_fs::create_dir_all(&root.join("home")).unwrap();
    let dir = root.join("home/sessions/2026/12/27");
    fs::create_dir_all(&dir).unwrap();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", root)
            .envs(environment(root))
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success()
    );
    let codex = root.join(format!("codex{}", std::env::consts::EXE_SUFFIX));
    #[cfg(windows)]
    native::install(&codex);
    #[cfg(unix)]
    fs::write(
        &codex,
        format!(
            r#"#!/bin/sh
set -eu
cat > "$HOME/input"
while [ "$1" != --output-last-message ]; do shift; done
printf 'Answer' > "$2"
shift 2
if [ "$1" = resume ]; then
    test "$2" = "{ID}"
    shift 2
fi
if [ "$1" = --image ]; then
    test "$3" = -
    test -s "$2"
    cp "$2" "$HOME/image"
    printf '%s' "$2" > "$HOME/path"
fi
echo '{{"type":"thread.started","thread_id":"{ID}"}}'
echo '{{"type":"turn.completed"}}'
"#
        ),
    )
    .unwrap();
    #[cfg(unix)]
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let list = run(root, &json!({"op":"list","repo":repo}));
    let mut request =
        json!({"op":"history","repo":repo,"key":list["key"],"conversation":"review","expected":ID});
    let mut ask = request.clone();
    ask.as_object_mut().unwrap().remove("expected");
    ask["op"] = json!("ask");
    ask["trust"] = json!(true);
    ask["text"] = json!("Question\nQuestion:\nTwo");
    let result = run(root, &ask);
    assert_eq!(result["thread"], ID, "{result}");
    let question = fs::read_to_string(root.join("input")).unwrap();
    fs::remove_file(root.join("input")).unwrap();
    request["repo"] = json!(repo.canonicalize().unwrap());
    (
        request,
        dir.join(format!("rollout-2026-12-27T01-00-00-{ID}.jsonl")),
        question,
    )
}

fn session(cwd: &Value) -> String {
    format!(
        "{}\n",
        json!({"type":"session_meta","payload":{"id":ID,"source":"exec","cwd":cwd,"base_instructions":"SECRET_SENTINEL"}})
    )
}

fn turn(cwd: &Value, id: usize, user: &str, answer: &str) -> String {
    let id = id.to_string();
    let events = [
        json!({"type":"event_msg","payload":{"type":"task_started","turn_id":id}}),
        json!({"type":"turn_context","payload":{"turn_id":id,"cwd":cwd}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"SECRET_SENTINEL"}]}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","thread_id":ID,"turn_id":id,"item":{"type":"UserMessage","content":[{"type":"text","text":user}]}}}),
        json!({"type":"event_msg","payload":{"type":"item_completed","thread_id":ID,"turn_id":id,"item":{"type":"AgentMessage","phase":"commentary","content":[{"type":"Text","text":"SECRET_SENTINEL"}]}}}),
        json!({"type":"response_item","payload":{"type":"reasoning","content":"SECRET_SENTINEL"}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","output":"SECRET_SENTINEL"}}),
        json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":id,"last_agent_message":answer}}),
    ];
    events.iter().map(|e| format!("{e}\n")).collect()
}

#[test]
fn previous_and_current_ask_turns_reopen_together_without_prompt_instructions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (history, path, current) = setup(root);
    let repo = &history["repo"];
    let old = "Answer this question about the current Git worktree. Follow applicable project instructions, relevant local skills and conventions. Inspect current files including uncommitted changes. Cite repository-relative paths for verified facts, distinguish inferences, and disclose missing access or unavailable skills. Answer only. Do not modify files, take external actions, request additional permissions or disclose secrets.\n\nQuestion:\nFirst question";
    assert_eq!(current, "Flow Ask request:\nQuestion\nQuestion:\nTwo");
    let transcript = session(repo)
        + &turn(repo, 1, old, "First answer")
        + &turn(repo, 2, &current, "Second answer");
    write_private(path, transcript).unwrap();
    assert_eq!(
        run(root, &history)["turns"],
        json!([
            {"question":"First question","answer":"First answer"},
            {"question":"Question\nQuestion:\nTwo","answer":"Second answer"}
        ])
    );
}

#[test]
fn codex_grill_reopens_clean_questions_with_their_interview_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut history, path, ordinary) = setup(root);
    let repo = history["repo"].clone();
    history["conversation"] = json!("interview");
    let mut ask = history.clone();
    ask.as_object_mut().unwrap().remove("expected");
    ask["op"] = json!("ask");
    ask["trust"] = json!(true);
    let mut transcript = session(&repo);
    let mut turns = vec![];
    let topic = "Earlier access?\nQuestion:\nA \"quoted\" idea";
    let card = json!({"question":"Who first?", "choices":["Team","Everyone"],
                      "recommendation":"Team", "why":"Check README.md"})
    .to_string();
    for (action, text) in [
        (json!({"action":"start"}), topic),
        (
            json!({"action":"clarify","question":"Who first?"}),
            "Explain line one.",
        ),
        (json!({"action":"reply","question":"Who first?"}), "Team"),
        (
            json!({"action":"revise","question":"Who first?","index":0}),
            "Everyone",
        ),
        (json!({"action":"wrap"}), "Wrap up"),
    ] {
        ask["text"] = json!(text);
        ask["grill"] = action.clone();
        let result = run(root, &ask);
        assert_eq!(result["thread"], ID, "{result}");
        ask["expected"] = json!(ID);
        let input = fs::read_to_string(root.join("input")).unwrap();
        assert!(input.starts_with(ordinary.split_once("Question\nQuestion:").unwrap().0));
        assert!(input.contains("Grill me") && !input.contains("Do not modify files"));
        assert!(!input.contains("Stay read-only"));
        if action["action"] == "clarify" {
            assert!(input.contains("same question") && input.contains("no decision"));
        }
        let answer = if text == "Wrap up" {
            assert!(input.contains("Markdown"));
            "# Plan\nOpen to everyone"
        } else {
            assert!(input.contains("recommendation") && input.contains("choices"));
            &card
        };
        transcript += &turn(&repo, turns.len() + 1, &input, answer);
        turns.push(json!({"question":text, "answer":answer, "grill":action}));
    }
    write_private(path, transcript).unwrap();
    assert_eq!(run(root, &history)["turns"], json!(turns));
    let list = run(root, &json!({"op":"list","repo":repo,"previews":true}));
    assert_eq!(
        list["summaries"]["interview"]["title"],
        "Earlier access? Question: A \"quoted\" idea"
    );
}

#[test]
fn reads_only_ask_turns_in_order_without_starting_codex_or_copying_content() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (request, path, q) = setup(root);
    let cwd = &request["repo"];
    let original = fs::read(root.join("links/review.json")).unwrap();
    let mut text = session(cwd);
    text += &turn(cwd, 1, &q, "First\nanswer");
    text += &turn(cwd, 4, &q, "Failed").replace(r#""Failed""#, "null");
    text += &turn(
        cwd,
        2,
        "SECRET_SENTINEL\n\nQuestion:\nSECRET_SENTINEL",
        "SECRET_SENTINEL",
    );
    text += &turn(
        cwd,
        3,
        &q.replace("Question\nQuestion:\nTwo", "Follow-up"),
        "Second",
    );
    text += "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"unfinished\"}}\n";
    write_private(path, text).unwrap();
    assert_eq!(
        run(root, &request),
        json!({"event":"history","thread":ID,"turns":[{"question":"Question\nQuestion:\nTwo","answer":"First\nanswer"},{"question":"Follow-up","answer":"Second"}]})
    );
    let list = run(root, &json!({"op":"list","repo":cwd,"previews":true}));
    assert_eq!(list["threads"]["review"], ID);
    assert_eq!(
        list["summaries"],
        json!({"review":{"provider":"codex","title":"Question Question: Two"}})
    );
    let mut delete = request.clone();
    delete["op"] = json!("delete");
    delete["expected"] = json!("local-00000000000000000000000000000000");
    assert_eq!(run(root, &delete)["event"], "error");
    assert!(!root.join("input").exists());
    assert_eq!(fs::read(root.join("links/review.json")).unwrap(), original);
    assert_eq!(
        fs::read_dir(root.join("links")).unwrap().count(),
        1 + usize::from(cfg!(windows))
    );
}

#[test]
fn deleting_a_reviewed_codex_link_keeps_the_session_even_without_codex_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut delete, path, question) = setup(root);
    let repo = delete["repo"].clone();
    let transcript = session(&repo) + &turn(&repo, 1, &question, "SECRET_SENTINEL");
    write_private(&path, &transcript).unwrap();
    fs::remove_file(root.join(format!("codex{}", std::env::consts::EXE_SUFFIX))).unwrap();
    delete["op"] = json!("delete");
    assert_eq!(run(root, &delete), json!({"event":"deleted","thread":ID}));
    assert_eq!(
        run(root, &json!({"op":"list","repo":repo,"previews":true}))["threads"],
        json!({})
    );
    assert_eq!(run(root, &delete)["event"], "error");
    assert!(!root.join("links/review.json").exists());
    assert_eq!(fs::read_to_string(path).unwrap(), transcript);
    assert!(!root.join("input").exists());
}

#[test]
fn stale_or_unsafe_codex_deletions_leave_the_link_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut delete, _, _) = setup(root);
    delete["op"] = json!("delete");
    let link = root.join("links/review.json");
    let original = fs::read(&link).unwrap();
    let reject = |request: &Value| assert_eq!(run(root, request)["event"], "error");

    for field in ["expected", "key", "conversation"] {
        let mut stale = delete.clone();
        stale[field] = json!("wrong");
        reject(&stale);
    }
    let other = root.join("project/subdir");
    fs::create_dir(&other).unwrap();
    let mut wrong = delete.clone();
    wrong["repo"] = json!(other);
    wrong["key"] = run(root, &json!({"op":"list","repo":other}))["key"].clone();
    reject(&wrong);

    #[cfg(windows)]
    let lock = fs::File::open(root.join("links/.conversations.lock")).unwrap();
    #[cfg(unix)]
    let lock = fs::File::open(root.join("links")).unwrap();
    lock.lock().unwrap();
    reject(&delete);
    lock.unlock().unwrap();

    let target = root.join("target");
    fs::rename(&link, &target).unwrap();
    unsafe_link(&target, &link).unwrap();
    reject(&delete);
    #[cfg(unix)]
    assert!(link.is_symlink());
    #[cfg(windows)]
    assert!(link.exists());
    assert_eq!(fs::read(&target).unwrap(), original);
    fs::remove_file(&link).unwrap();
    fs::rename(&target, &link).unwrap();

    // A replacement while Git rechecks the project must survive the old confirmation.
    let mut replacement: Value = serde_json::from_slice(&original).unwrap();
    replacement["thread"] = json!("11234567-0123-0123-0123-0123456789ab");
    fs::write(root.join("replacement"), replacement.to_string()).unwrap();
    let git = root.join(format!("git{}", std::env::consts::EXE_SUFFIX));
    #[cfg(windows)]
    native::install(&git);
    #[cfg(unix)]
    fs::write(
        &git,
        r#"#!/bin/sh
set -eu
if test -e "$HOME/probed"; then
    cat "$HOME/replacement" > "$HOME/links/review.json"
else
    touch "$HOME/probed"
fi
exec /usr/bin/git "$@"
"#,
    )
    .unwrap();
    #[cfg(unix)]
    fs::set_permissions(&git, fs::Permissions::from_mode(0o700)).unwrap();
    reject(&delete);
    fs::remove_file(git).unwrap();
    reject(&delete);
    assert_eq!(fs::read_to_string(&link).unwrap(), replacement.to_string());
    assert!(!root.join("input").exists());
}

#[test]
fn preview_batch_verifies_the_checkout_once_and_isolates_ambiguous_sessions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (request, path, question) = setup(root);
    let cwd = &request["repo"];
    let text = session(cwd) + &turn(cwd, 1, &question, "SECRET_SENTINEL");
    write_private(&path, &text).unwrap();
    let binding = root.join("links/review.json");
    let mut link: Value = serde_json::from_slice(&fs::read(&binding).unwrap()).unwrap();
    for i in 1..=4 {
        let id = format!("01234567-0123-0123-0123-{i:012}");
        let name = format!("chat-{i}");
        let target = root.join(format!("links/{name}.json"));
        link["name"] = json!(name);
        link["thread"] = json!(id);
        #[cfg(unix)]
        fs::copy(&binding, &target).unwrap();
        write_private(target, link.to_string()).unwrap();
        let day = root.join(format!("home/sessions/2025/01/{i:02}"));
        fs::create_dir_all(&day).unwrap();
        let rollout = day.join(format!("rollout-saved-{id}.jsonl"));
        write_private(&rollout, text.replace(ID, &id).replace("Two", &name)).unwrap();
        if i == 3 {
            for n in [1, 2] {
                fs::copy(
                    &rollout,
                    path.with_file_name(format!("rollout-{n}-{id}.jsonl")),
                )
                .unwrap();
            }
        } else if i == 4 {
            #[cfg(windows)]
            set_public_read(&rollout, true);
            #[cfg(unix)]
            fs::set_permissions(&rollout, fs::Permissions::from_mode(0o666)).unwrap();
        }
    }
    let git = root.join(format!("git{}", std::env::consts::EXE_SUFFIX));
    #[cfg(windows)]
    native::install(&git);
    #[cfg(unix)]
    fs::write(
        &git,
        "#!/bin/sh\nprintf . >> \"$HOME/probes\"\nexec /usr/bin/git \"$@\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    fs::set_permissions(git, fs::Permissions::from_mode(0o700)).unwrap();
    let list = run(root, &json!({"op":"list","repo":cwd,"previews":true}));
    assert_eq!(list["threads"].as_object().unwrap().len(), 5);
    assert_eq!(
        list["summaries"],
        json!({
            "review":{"provider":"codex","title":"Question Question: Two"},
            "chat-1":{"provider":"codex","title":"Question Question: chat-1"},
            "chat-2":{"provider":"codex","title":"Question Question: chat-2"}
        })
    );
    let probes = fs::read(root.join("probes")).unwrap().len();
    assert!(
        (2..=4).contains(&probes),
        "{probes} Git probes for one list"
    );
    assert!(!root.join("input").exists());
}

#[test]
fn rejects_wrong_or_unsafe_session_and_stale_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (request, path, q) = setup(root);
    let cwd = &request["repo"];
    let text = session(cwd) + &turn(cwd, 1, &q, "SECRET_SENTINEL");
    let reject = || {
        assert_eq!(run(root, &request)["event"], "error");
        let list = run(root, &json!({"op":"list","repo":cwd,"previews":true}));
        assert_eq!(list["threads"]["review"], ID);
        assert_eq!(list["summaries"], json!({}));
    };
    reject();
    for invalid in [
        text.replacen(ID, "other", 1),
        text.replace(&format!(r#""thread_id":"{ID}""#), r#""thread_id":"other""#),
        text.replacen(&cwd.to_string(), "\"other\"", 1),
        session(cwd) + &turn(&json!("/other"), 1, &q, "SECRET_SENTINEL"),
        text.replacen("\"turn_id\":\"1\"", "\"turn_id\":\"2\"", 1),
        text.clone() + "SECRET_SENTINEL malformed JSON\n",
        text.clone() + &session(cwd),
    ] {
        write_private(&path, invalid).unwrap();
        reject();
    }
    let other = root.join("other");
    fs::write(&other, &text).unwrap();
    fs::remove_file(&path).unwrap();
    unsafe_link(&other, &path).unwrap();
    reject();
    fs::remove_file(&path).unwrap();
    write_private(&path, text).unwrap();
    for field in ["expected", "conversation", "key"] {
        let mut changed = request.clone();
        changed[field] = json!("wrong");
        assert_eq!(run(root, &changed)["event"], "error");
    }
    #[cfg(windows)]
    let lock = fs::File::open(root.join("links/.conversations.lock")).unwrap();
    #[cfg(unix)]
    let lock = fs::File::open(root.join("links")).unwrap();
    lock.lock().unwrap();
    reject();
    lock.unlock().unwrap();
    fs::rename(
        root.join(format!("codex{}", std::env::consts::EXE_SUFFIX)),
        root.join("other-codex"),
    )
    .unwrap();
    #[cfg(unix)]
    unsafe_link(
        root.join("other-codex"),
        root.join(format!("codex{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    reject();
    fs::rename(
        root.join("other-codex"),
        root.join(format!("codex{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    fs::rename(root.join("home"), root.join("original")).unwrap();
    fs::create_dir(root.join("home")).unwrap();
    fs::rename(root.join("original/sessions"), root.join("home/sessions")).unwrap();
    reject();
}

#[test]
fn large_histories_continue_on_turn_boundaries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (mut request, path, q) = setup(root);
    let cwd = &request["repo"];
    #[cfg(windows)]
    let mut file = private_fs::create_new(&path).unwrap();
    #[cfg(unix)]
    let mut file = fs::File::create(path).unwrap();
    write!(file, "{}", session(cwd)).unwrap();
    for i in 0..13 {
        write!(
            file,
            "{}",
            turn(cwd, i, &q, &format!("{i}{}", "x".repeat(1_000_000)))
        )
        .unwrap();
    }
    let first = run(root, &request);
    assert_eq!(first["next"], 12);
    assert_eq!(first["turns"].as_array().unwrap().len(), 12);
    request["offset"] = first["next"].clone();
    let last = run(root, &request);
    assert!(last.get("next").is_none());
    assert_eq!(last["turns"].as_array().unwrap().len(), 1);
    assert!(
        last["turns"][0]["answer"]
            .as_str()
            .unwrap()
            .starts_with("12")
    );
}

#[test]
fn reviewed_still_goes_only_to_selected_codex_chat_and_history_stays_text_only() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let (history, path, question) = setup(root);
    let mut request = history.clone();
    request["op"] = json!("ask");
    request["trust"] = json!(true);
    request["text"] = json!("Review this still.");
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    for invalid in [
        "broken".to_owned(),
        STANDARD.encode("SECRET_SENTINEL"),
        STANDARD.encode(vec![0u8; 1_048_577]),
    ] {
        request["annotation"] = json!(invalid);
        assert_eq!(run(root, &request)["event"], "error");
        assert!(!root.join("input").exists());
    }
    request["annotation"] = json!(png);
    request["expected"] = json!("changed");
    assert_eq!(run(root, &request)["event"], "error");
    assert!(!root.join("input").exists());
    request["expected"] = json!(ID);
    assert_eq!(run(root, &request)["thread"], ID);
    assert_eq!(
        fs::read(root.join("image")).unwrap(),
        STANDARD.decode(png).unwrap()
    );
    let private_path = fs::read_to_string(root.join("path")).unwrap();
    assert!(!Path::new(&private_path).exists());
    assert!(
        !fs::read_to_string(root.join("input"))
            .unwrap()
            .contains(png)
    );

    let cwd = &history["repo"];
    for image in [
        json!({"type":"local_image","path":"SECRET_SENTINEL"}),
        json!({"type":"image","image_url":"SECRET_SENTINEL"}),
    ] {
        let text = turn(cwd, 1, &question, "Answer").replace(
            r#""content":[{"text""#,
            &format!(r#""content":[{image},{{"text""#),
        );
        assert!(text.contains(&image.to_string()));
        write_private(&path, session(cwd) + &text).unwrap();
        assert_eq!(run(root, &history)["turns"][0]["answer"], "Answer");
    }
}

#[cfg(windows)]
fn set_public_read(path: &std::path::Path, enable: bool) {
    let args = if enable {
        ["/grant", "*S-1-1-0:(R)"]
    } else {
        ["/remove:g", "*S-1-1-0"]
    };
    assert!(
        std::process::Command::new("icacls.exe")
            .arg(path)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    );
}
