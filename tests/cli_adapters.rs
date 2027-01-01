//! Launch the real desktop helper, with only synthetic CLI executables on PATH.
#[cfg(windows)]
#[path = "../src/private_fs.rs"]
mod private_fs;
#[path = "fixtures/scripts.rs"]
mod scripts;
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn environment(home: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    let mut vars = scripts::environment(home);
    #[cfg(unix)]
    let path = format!("{}:/usr/bin:/bin", home.display()).into();
    #[cfg(windows)]
    let path =
        std::env::join_paths([home, &Path::new(env!("ProgramFiles")).join("Git/cmd")]).unwrap();
    vars.push(("PATH", path));
    vars
}

fn bin_path(home: &Path, id: &str) -> std::path::PathBuf {
    home.join(format!("{}{}", id, std::env::consts::EXE_SUFFIX))
}

fn request(home: &Path, message: Value) -> Value {
    let mut events = request_events(home, message);
    assert_eq!(events.len(), 1);
    events.pop().unwrap()
}

fn request_events(home: &Path, message: Value) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("CODEX_HOME", home)
        .env("FLOW_ENGINE_DIR", home)
        .env("FLOW_DATA_DIR", home.join("links"))
        .envs(environment(home))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{message}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

// The label in the answer comes from the executable, never from the request.
fn reply(id: &str, text: &str) -> String {
    let result = match id {
        "codex" => return format!(r#"printf '%s' '{text}' > "$answer""#),
        "opencode" => json!({"type":"text","part":{"text":text}}),
        "kiro-cli" => json!({"sessionUpdate":"agent_message_chunk","content":{"text":text}}),
        "kimi" => json!({"method":"session/update","params":{"sessionId":"test","update":{
            "sessionUpdate":"agent_message_chunk","content":{"type":"text","text":text}
        }}}),
        "agy" if text == id => {
            json!({"event":"result","result":{"status":"SUCCESS","response":text}})
        }
        "agy" => json!({"response":text}),
        "claude" => json!({"type":"result","subtype":"success","result":text,"is_error":false}),
        _ => unreachable!(),
    };
    format!("printf '%s\\n' '{result}'")
}

fn install(home: &Path, id: &str) {
    install_with_route_flags(
        home,
        id,
        "",
        if id == "codex" {
            "--model chosen-by-user"
        } else {
            ""
        },
    )
}

fn install_with_flags(home: &Path, id: &str, expected: &str) {
    install_with_route_flags(home, id, expected, expected);
}

fn install_with_route_flags(home: &Path, id: &str, ask_flags: &str, structured_flags: &str) {
    let bin = bin_path(home, id);
    let script = r#"#!/bin/sh
set -eu
echo private-trace >&2
case "$*" in *synthetic*) exit 1;; esac
collect_flags() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --model|--effort) printf '%s %s ' "$1" "$2"; shift;;
            -c) case "$2" in model_reasoning_effort=*) printf '%s %s ' "$1" "$2";; esac; shift;;
        esac
        shift
    done
}
flags=$(collect_flags "$@")
if test -d .git; then
    test "${flags% }" = 'ASK_FLAGS'
    test -z "${OPENCODE_PERMISSION+x}"
    # Project Ask gets the native CLI policy, with neither lockdown nor blanket approval.
    for arg in "$@"; do
        case "$arg" in
            --permission*|--sandbox*|--agent|--mode|--safe-mode|--restricted|--tools|--trust*|--disable*) exit 2 ;;
            --strict-*|--standalone|--ignore-user-config|--setting-sources|--auto*|--dangerously*|--yolo) exit 2 ;;
            approval_policy=*|sandbox_mode=*) exit 2 ;;
        esac
    done
else
    test "${flags% }" = 'STRUCTURED_FLAGS'
    if [ "${0##*/}" = opencode ]; then test "$OPENCODE_PERMISSION" = '{"*":"deny"}'; fi
fi
if [ "${0##*/}" = codex ]; then
    while [ "$1" != '--output-last-message' ]; do shift; done
    answer=$2
fi
if [ "$1" = acp ]; then
    read -r line; echo '{"id":1,"result":{"protocolVersion":1}}'
    read -r line; echo '{"id":2,"result":{"sessionId":"test"}}'
    if ! test -d .git; then
        read -r line
        case "$line" in *session/set_mode*plan*) ;; *) exit 3;; esac
        echo '{"id":3,"result":{}}'
    fi
    read -r content
    case "$content" in *session/prompt*) ;; *) exit 3;; esac
else
    content=$(cat)
fi
printf '%s' "$content" > "$HOME/last-input"
case "$content" in
  *synthetic-failure*) exit 1 ;;
  *synthetic-activity*)
    cat synthetic-updates
    ASK_RESULT ;;
  *synthetic-question*)
    test -d .git
    case "${0##*/}" in
      claude)
        case "$*" in *--print*"--output-format stream-json"*--verbose*) ;; *) exit 5;; esac
        echo '{"type":"assistant","message":{"content":[{"type":"tool_use","input":{"path":"private-trace"}}]}}'
        echo '{"type":"user","message":{"content":[{"type":"tool_result","content":"private-trace"}]}}'
        echo '{"type":"assistant","message":{"content":[{"type":"text","text":"private-trace"}]}}'
        ;;
      agy)
        case "$*" in *--print*"--output-format stream-json"*) ;; *) exit 6;; esac
        echo '{"event":"step_update","step_update":{"state":"ACTIVE","step_type":"tool","tool_name":"private-trace"}}'
        echo '{"event":"step_update","step_update":{"state":"DONE","step_type":"tool","tool_info":{"output":"private-trace"}}}'
        echo '{"event":"step_update","step_update":{"state":"ACTIVE","step_type":"agent_response","text_delta":"private-trace"}}'
        ;;
      opencode)
        echo '{"event":"progress","stage":"private-trace"}'
        echo '{"type":"reasoning","part":{"text":"private-trace"}}'
        ;;
      kiro-cli)
        echo '{"update":{"type":"agent_message_chunk","sessionUpdate":"agent_thought_chunk","content":{"text":"private-trace"}}}'
        ;;
      kimi)
        echo '{"method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_thought_chunk","content":{"text":"private-trace"}}}}'
        echo '{"method":"session/update","params":{"sessionId":"test","update":{"sessionUpdate":"tool_call_update","status":"in_progress","title":"private-trace"}}}'
        ;;
    esac
    ASK_RESULT ;;
  *synthetic-draft*)
    test ! -e .git
    case "${0##*/}" in
      agy|claude) case "$*" in *--verbose*|*stream-json*) exit 7;; *"--output-format json"*) ;; *) exit 8;; esac ;;
    esac
    REWRITE_RESULT ;;
  *) exit 4 ;;
esac
if [ "$1" = acp ]; then
    echo '{"id":4,"result":{"stopReason":"end_turn"}}'
fi
"#
    .replace("ASK_FLAGS", ask_flags)
    .replace("STRUCTURED_FLAGS", structured_flags)
    .replace("ASK_RESULT", &reply(id, id))
    .replace(
        "REWRITE_RESULT",
        &reply(id, &json!({"text":id}).to_string()),
    );
    #[cfg(windows)]
    let script = script.replace("${0##*/}", "${fixture_id}").replace(
        "set -eu",
        "set -eu\nfixture_id=${0##*/}\nfixture_id=${fixture_id%.sh}",
    );
    fs::write(&bin, script).unwrap();
    scripts::install(&bin);
}

fn worktree() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", home)
            .envs(environment(home))
            .current_dir(home)
            .args(["init", "--quiet"])
            .status()
            .unwrap()
            .success()
    );
    tmp
}

fn ask_activity(id: &str, stream: &str) -> Vec<Value> {
    let tmp = worktree();
    let home = tmp.path();
    install(home, id);
    fs::write(
        home.join("synthetic-updates"),
        format!("{}\n", stream.trim()),
    )
    .unwrap();
    let workspace = request(home, json!({"op":"list","repo":home}));
    let selected = request(home, json!({"op":"providers","select":id}));
    assert_eq!(selected["selected"], id);
    let mut ask = json!({
        "op":"ask","repo":home,"key":workspace["key"],
        "trust":true,"text":"synthetic-activity","provider":id
    });
    let answer = json!({"event":"answer","text":id});
    assert_eq!(request(home, ask.clone()), answer);
    ask["progress"] = json!(true);
    let mut events = request_events(home, ask);
    assert_eq!(events.pop(), Some(answer));
    assert!(
        !events
            .iter()
            .any(|event| event.to_string().contains("private"))
    );
    events
}

#[test]
fn opencode_counts_only_distinct_successful_tool_calls() {
    let events = ask_activity(
        "opencode",
        r#"
{"type":"tool_use","part":{"tool":"read","callID":"private-1","state":{"status":"running"}}}
{"type":"tool_use","part":{"tool":"read","callID":"private-1","state":{"status":"completed","output":"private"}}}
{"type":"tool_use","part":{"tool":"read","callID":"private-1","state":{"status":"completed"}}}
{"type":"tool_use","part":{"tool":"grep","callID":"private-2","state":{"status":"running"}}}
{"type":"tool_use","part":{"tool":"grep","callID":"private-2","state":{"status":"error","error":"private"}}}
{"type":"tool_use","part":{"tool":"grep","callID":42,"state":{"status":"completed"}}}
{"type":"tool_use","part":{"type":"text","tool":"grep","callID":"private-type","state":{"status":"completed"}}}
{"type":"tool_use","part":{"tool":"grep","callID":"private-error","error":"private","state":{"status":"completed"}}}
{"type":"tool_use","part":{"tool":"grep","callID":"private-3","state":{"status":"other"}}}
{"type":"tool_use","part":{"tool":"bash","callID":"private-failed","state":{"status":"running"}}}
{"type":"tool_use","part":{"tool":"bash","callID":"private-failed","state":{"status":"completed","metadata":{"exit":1}}}}
{"type":"tool_use","part":{"tool":"glob","callID":"private-4","state":{"status":"completed"}}}
"#,
    );
    let read = json!({"command":0,"read":1,"search":0,"agent":0,"tool":0,"last":"read"});
    let both = json!({"command":0,"read":1,"search":1,"agent":0,"tool":0,"last":"search"});
    assert_eq!(
        events,
        vec![
            json!({"event":"progress","stage":"starting"}),
            json!({"event":"progress","stage":"running"}),
            json!({"event":"progress","stage":"read"}),
            json!({"event":"progress","stage":"reviewing","activity":read}),
            json!({"event":"progress","stage":"search","activity":read}),
            json!({"event":"progress","stage":"working","activity":read}),
            json!({"event":"progress","stage":"command","activity":read}),
            json!({"event":"progress","stage":"working","activity":read}),
            json!({"event":"progress","stage":"reviewing","activity":both}),
            json!({"event":"progress","stage":"responding","activity":both}),
            json!({"event":"progress","stage":"finishing","activity":both}),
        ]
    );
}

#[test]
fn acp_tool_updates_keep_the_category_and_ignore_other_kimi_sessions() {
    for id in ["kiro-cli", "kimi"] {
        let mut stream = String::new();
        if id == "kimi" {
            stream.push_str(r#"{"method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"tool_call_update","kind":"search","toolCallId":"private-foreign","status":"completed"}}}
"#);
        }
        for update in [
            json!({"sessionUpdate":"plan","entries":[]}),
            json!({"sessionUpdate":"tool_call","toolCallId":"private-1","kind":"read","title":"private"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-1","status":"in_progress"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-1","status":"completed"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-1","status":"completed"}),
            json!({"sessionUpdate":"tool_call","toolCallId":"private-2","kind":"search","status":"in_progress"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-2","status":"failed"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-3","status":"other"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-type","kind":42,"status":"completed"}),
            json!({"sessionUpdate":"tool_call_update","toolCallId":"private-4","status":"completed","title":"Read private","kind":"other"}),
        ] {
            let event = if id == "kimi" {
                json!({"method":"session/update","params":{"sessionId":"test","update":update}})
            } else {
                json!({"update":update})
            };
            stream.push_str(&format!("{event}\n"));
        }
        let events = ask_activity(id, &stream);
        assert_eq!(events[2]["stage"], "planning", "{id}");
        assert_eq!(
            events[3],
            json!({"event":"progress","stage":"read"}),
            "{id}"
        );
        assert_eq!(events[4]["stage"], "reviewing", "{id}");
        assert_eq!(events[4]["activity"]["read"], 1, "{id}");
        assert_eq!(events[5]["stage"], "search", "{id}");
        assert_eq!(events[6]["stage"], "working", "{id}");
        assert_eq!(events[6]["activity"], events[4]["activity"], "{id}");
        assert_eq!(
            events.last().unwrap()["activity"],
            json!({"command":0,"read":1,"search":0,"agent":0,"tool":1,"last":"tool"}),
            "{id}"
        );
    }
}

#[test]
fn claude_matches_parallel_results_by_id_and_skips_failed_blocks() {
    let events = ask_activity(
        "claude",
        r#"
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"private-1","name":"Read","input":{"path":"private"}},{"type":"tool_use","id":"private-2","name":"Grep"}]}}
{"type":"tool_progress","tool_use_id":"private-2","tool_name":"Grep"}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"private-2","is_error":false},{"type":"tool_result","tool_use_id":"private-1","content":"private"}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"private-3","is_error":true},{"type":"tool_result","tool_use_id":"private-4","is_error":"false"},{"type":"tool_result","tool_use_id":"private-2"}]}}
"#,
    );
    assert_eq!(events[2], json!({"event":"progress","stage":"search"}));
    let both = json!({"command":0,"read":1,"search":1,"agent":0,"tool":0,"last":"read"});
    assert_eq!(
        events[3],
        json!({"event":"progress","stage":"reviewing","activity":both})
    );
    assert_eq!(events.last().unwrap()["activity"], both);
}

#[test]
fn antigravity_counts_done_steps_once_and_checks_nested_errors() {
    let events = ask_activity(
        "agy",
        r#"
{"event":"step_update","step_update":{"conversation_id":"private","step_index":1,"state":"ACTIVE","step_type":"tool","tool_name":"run_command"}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":1,"state":"DONE","step_type":"tool","tool_info":{"name":"run_command","output":"private"}}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":1,"state":"DONE","step_type":"tool","tool_info":{"name":"run_command","output":"private"}}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":2,"state":"DONE","step_type":"tool","tool_info":{"name":"read_file","error":{"message":"private"}}}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":4,"state":"DONE","step_type":"tool","subagent_info":{"subagents":[null]}}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":5,"state":"DONE","step_type":"tool","tool_name":"invoke_subagent","tool_info":{},"subagent_info":{"subagents":[{"conversation_id":"private-failed","error":{"message":"private"}}]}}}
{"event":"step_update","step_update":{"conversation_id":"private","step_index":3,"state":"DONE","step_type":"tool","tool_name":"invoke_subagent","subagent_info":{"subagents":[{"conversation_id":"private-child"}]}}}
"#,
    );
    assert_eq!(events[2], json!({"event":"progress","stage":"command"}));
    assert_eq!(events[3]["stage"], "reviewing");
    assert_eq!(events[3]["activity"]["command"], 1);
    assert_eq!(
        events.last().unwrap()["activity"],
        json!({"command":1,"read":0,"search":0,"agent":1,"tool":0,"last":"agent"})
    );
}

#[test]
fn each_selected_cli_handles_both_one_off_ask_and_transforms_after_restart() {
    let tmp = worktree();
    let home = tmp.path();
    fs::write(home.join("config.toml"), "model = 'chosen-by-user'\n").unwrap();
    let ids = ["claude", "kiro-cli", "opencode", "agy", "kimi", "codex"];
    for id in ids {
        install(home, id);
    }
    let workspace = request(home, json!({"op":"list","repo":home}));
    for id in ids {
        let selected = request(home, json!({"op":"providers","select":id}));
        assert_eq!(selected["selected"], id);
        let mut ask = json!({
            "op":"ask","repo":home,"key":workspace["key"],
            "trust":true,"text":"synthetic-question","provider":id
        });
        let answer = json!({"event":"answer","text":id});
        assert_eq!(request(home, ask.clone()), answer);
        ask["progress"] = json!(true);
        let mut events = request_events(home, ask);
        assert_eq!(events.pop(), Some(answer));
        let stages = match id {
            "claude" | "agy" => vec![
                "starting",
                "running",
                "tool",
                "working",
                "responding",
                "finishing",
            ],
            "opencode" | "kiro-cli" => {
                vec!["starting", "running", "working", "responding", "finishing"]
            }
            "kimi" => vec!["starting", "running", "tool", "responding", "finishing"],
            _ => vec!["starting", "running", "finishing"],
        };
        let expected: Vec<_> = stages
            .into_iter()
            .map(|stage| json!({"event":"progress","stage":stage}))
            .collect();
        assert_eq!(events, expected, "{id}");
        let rewrite = request(
            home,
            json!({
                "op":"rewrite","text":"synthetic-draft","prompt":"Jira draft"
            }),
        );
        assert_eq!(rewrite, json!({"event":"preview","text":id}));
    }
}

fn row<'a>(catalog: &'a Value, id: &str) -> &'a Value {
    catalog["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
}

fn configure(home: &Path, id: &str, model: &str, effort: &str) -> Value {
    request(
        home,
        json!({"op":"providers","configure":id,"model":model,"effort":effort}),
    )
}

#[test]
fn changing_one_row_preserves_the_default_and_applies_after_relaunch() {
    let tmp = worktree();
    let home = tmp.path();
    let config = "model = 'original'\nmodel_reasoning_effort = 'high'\n";
    fs::write(home.join("config.toml"), config).unwrap();
    let ask = |id| {
        let workspace = request(home, json!({"op":"list", "repo":home}));
        request(
            home,
            json!({
                "op":"ask", "repo":home, "key":workspace["key"],
                "trust":true, "text":"synthetic-question", "provider":id
            }),
        )
    };
    let rewrite = |id| {
        request(
            home,
            json!({
                "op":"rewrite","text":"synthetic-draft","provider":id,"prompt":"Jira draft"
            }),
        )
    };

    // A fresh helper process must use these exact flags on both routes.
    let options = [
        ("claude", "sonnet", "low", "--model sonnet --effort low"),
        ("kiro-cli", "auto", "", "--model auto"),
        ("agy", "Gemini Test (Low)", "", "--model Gemini Test (Low)"),
        (
            "opencode",
            "client/mock#high",
            "",
            "--model client/mock#high",
        ),
        (
            "codex",
            "override",
            "medium",
            "--model override -c model_reasoning_effort=medium",
        ),
    ];
    for (id, model, effort, flags) in options {
        install_with_flags(home, id, flags);
        let catalog = configure(home, id, model, effort);
        assert_eq!(catalog["selected"], "codex");
        assert_eq!(row(&catalog, id)["model"], model);
        assert_eq!(row(&catalog, id)["effort"], effort);
    }
    for (id, model, effort, _) in options {
        let selected = request(home, json!({"op":"providers", "select":id}));
        assert_eq!(row(&selected, id)["model"], model);
        assert_eq!(row(&selected, id)["effort"], effort);
        assert_eq!(rewrite(id), json!({"event":"preview","text":id}));
        assert_eq!(ask(id), json!({"event":"answer","text":id}));
    }

    // An effort-only override must not pin the configured model in Ask.
    assert_eq!(configure(home, "codex", "", "low")["event"], "providers");
    install_with_route_flags(
        home,
        "codex",
        "-c model_reasoning_effort=low",
        "--model original -c model_reasoning_effort=low",
    );
    assert_eq!(ask("codex"), json!({"event":"answer","text":"codex"}));
    assert_eq!(rewrite("codex"), json!({"event":"preview","text":"codex"}));

    assert_eq!(row(&configure(home, "codex", "", ""), "codex")["model"], "");
    assert_eq!(
        fs::read_to_string(home.join("config.toml")).unwrap(),
        config
    );
    install_with_route_flags(
        home,
        "codex",
        "",
        "--model original -c model_reasoning_effort=high",
    );
    assert_eq!(ask("codex"), json!({"event":"answer","text":"codex"}));
    assert_eq!(rewrite("codex"), json!({"event":"preview","text":"codex"}));
}

#[test]
fn invalid_or_damaged_options_fail_closed_and_can_be_reset() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    for id in ["codex", "claude", "opencode", "kiro-cli", "agy", "kimi"] {
        install(home, id);
    }
    assert_eq!(
        configure(home, "codex", "safe", "low")["event"],
        "providers"
    );
    for (id, model, effort) in [
        ("codex", "--profile", "low"),
        ("codex", "bad\noption", ""),
        ("codex", "bad", "low --flag"),
        ("codex", "test/../other", ""),
        ("claude", "alias", "level"),
        ("opencode", "no-provider", ""),
        ("agy", "Gemini $(touch)", ""),
        ("kiro-cli", "auto", "low"),
        ("kimi", "unused", ""),
    ] {
        assert_eq!(configure(home, id, model, effort)["event"], "error");
    }
    for request_body in [
        json!({"op":"providers","select":"claude","configure":"codex","model":"other","effort":""}),
        json!({"op":"providers","select":"claude","refresh":"agy"}),
        json!({"op":"providers","configure":"codex","model":"partial"}),
    ] {
        assert_eq!(request(home, request_body)["event"], "error");
    }
    let catalog = || request(home, json!({"op":"providers"}));
    assert_eq!(catalog()["selected"], "codex");
    assert_eq!(row(&catalog(), "codex")["model"], "safe");
    let path = home.join("ai-options-codex.json");
    fs::write(&path, r#"{"model":"--flag","effort":""}"#).unwrap();
    assert_eq!(row(&catalog(), "codex")["optionsInvalid"], true);
    let send = || {
        request(
            home,
            json!({"op":"rewrite","text":"synthetic-draft","prompt":"Jira draft"}),
        )
    };
    fs::write(home.join("config.toml"), "model = 'chosen-by-user'").unwrap();
    assert_eq!(send()["event"], "error");
    assert_eq!(
        row(&configure(home, "codex", "", ""), "codex")["optionsInvalid"],
        false
    );
    assert_eq!(send()["event"], "preview");
}

#[test]
fn refresh_is_explicit_scoped_and_keeps_only_displayable_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    #[cfg(windows)]
    private_fs::create_new(&home.join("models_cache.json")).unwrap();
    fs::write(
        home.join("models_cache.json"),
        r#"{"models":[
        {"slug":"mock","visibility":"list","private":"private-trace"},
        {"slug":"hidden","visibility":"hide"},
        {"slug":"--flag","visibility":"list"}
    ]}"#,
    )
    .unwrap();
    let fixtures = [
        (
            "agy",
            "models",
            "\x1b[32mexample\tGemini Test (Low)\x1b[0m",
            "example",
        ),
        (
            "kiro-cli",
            "chat --list-models --format json",
            r#"{"models":[{"model_name":"mock"},{"model_name":"--bad"}]}"#,
            "mock",
        ),
        (
            "opencode",
            "models --standalone",
            "client/mock\nmalformed",
            "client/mock",
        ),
    ];
    for (id, expected, output, _) in fixtures {
        let script = format!(
            r#"#!/bin/sh
set -eu
echo private-trace >&2
test "$*" = '{expected}'
echo '{id}' >> "$HOME/calls"
printf '%s\n' '{output}'
"#
        );
        let path = bin_path(home, id);
        fs::write(&path, script).unwrap();
        scripts::install(&path);
    }
    let catalog = || request(home, json!({"op":"providers"}));
    let refresh = |id| request(home, json!({"op":"providers","refresh":id}));
    let discovered = catalog();
    assert!(!discovered.to_string().contains("private-trace"));
    assert_eq!(row(&discovered, "codex")["models"], json!(["mock"]));
    assert_eq!(row(&discovered, "claude")["models"][0], "sonnet");
    assert!(!home.join("calls").exists());
    for (id, _, _, model) in fixtures {
        let updated = refresh(id);
        assert!(!updated.to_string().contains("private-trace"));
        assert_eq!(row(&updated, id)["models"], json!([model]));
        assert_eq!(row(&catalog(), id)["models"], json!([model]));
    }
    assert_eq!(
        fs::read_to_string(home.join("calls")).unwrap(),
        "agy\nkiro-cli\nopencode\n"
    );
    fs::write(
        home.join(if cfg!(windows) { "agy.sh" } else { "agy" }),
        "#!/bin/sh\necho private-trace\nexit 3",
    )
    .unwrap();
    let failed = refresh("agy");
    assert_eq!(failed["event"], "error");
    assert!(!failed.to_string().contains("private-trace"));
    assert_eq!(
        row(&catalog(), "agy")["modelLabels"]["example"],
        "Gemini Test (Low)"
    );
}

#[test]
fn effective_defaults_are_displayed_without_pinning_profile_values() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    install(home, "codex");
    let config = home.join("config.toml");
    fs::write(
        &config,
        r#"
        profile = "test"
        model = "base"
        model_reasoning_effort = "ultra"
        notify = ["private-trace"]
        [profiles.test]
        model = "profile"
    "#,
    )
    .unwrap();
    #[cfg(windows)]
    private_fs::create_new(&home.join("models_cache.json")).unwrap();
    fs::write(
        home.join("models_cache.json"),
        r#"{"models":[
        {"slug":"profile","visibility":"list","supported_reasoning_levels":[
            {"effort":"ultra"},{"effort":"persistent"},{"effort":"private-trace"}]},
        {"slug":"short","visibility":"list","supported_reasoning_levels":[{"effort":"low"}]}
    ]}"#,
    )
    .unwrap();
    let catalog = || request(home, json!({"op":"providers"}));
    let data = catalog();
    assert!(!data.to_string().contains("private-trace"));
    let codex = row(&data, "codex");
    assert_eq!(codex["defaultModel"], "profile");
    assert_eq!(codex["defaultEffort"], "ultra");
    assert_eq!(codex["efforts"], json!(["ultra", "persistent"]));
    assert_eq!(codex["modelEfforts"]["short"], json!(["low"]));
    assert_eq!(codex["model"], "");
    assert_eq!(codex["effort"], "");
    assert_eq!(
        configure(home, "codex", "", "persistent")["event"],
        "providers"
    );

    // A pending effort from the previous menu should clear when switching
    // to a model that has no such level, without forcing a new default.
    let switched = configure(home, "codex", "short", "persistent");
    assert_eq!(switched["effortReset"], true);
    let codex = row(&switched, "codex");
    assert_eq!(codex["model"], "short");
    assert_eq!(codex["effort"], "");
    assert!(codex["defaultEffort"].is_null());
    assert_eq!(codex["efforts"], json!(["low"]));
    assert_eq!(configure(home, "codex", "short", "ultra")["event"], "error");
    install_with_flags(home, "codex", "--model short");
    let rewrite = || {
        request(
            home,
            json!({"op":"rewrite","text":"synthetic-draft","prompt":"Preview"}),
        )
    };
    assert_eq!(rewrite()["event"], "preview");
    assert_eq!(
        configure(home, "codex", "", "persistent")["event"],
        "providers"
    );
    fs::write(&config, "model = 'short'").unwrap();
    assert_eq!(row(&catalog(), "codex")["optionsInvalid"], true);
    assert_eq!(rewrite()["event"], "error");
    assert_eq!(configure(home, "codex", "", "")["event"], "providers");
    fs::write(&config, "model = 'updated'\nmodel_reasoning_effort = 'low'").unwrap();
    assert_eq!(row(&catalog(), "codex")["defaultModel"], "updated");
    assert_eq!(row(&catalog(), "codex")["defaultEffort"], "low");
    fs::write(&config, "model_provider='other'\nmodel='private-trace'").unwrap();
    assert!(!catalog().to_string().contains("private-trace"));
    assert_eq!(rewrite()["event"], "error");
}

fn project(home: &Path) -> Value {
    let repo = home.join("checkout");
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", home)
            .envs(environment(home))
            .args(["init", "--quiet"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    let workspace = request(home, json!({"op":"list","repo":repo}));
    json!({"op":"ask","repo":repo,"key":workspace["key"],"trust":true,
           "text":"synthetic-question","localChat":true})
}

#[test]
fn grill_replays_clean_decisions_in_saved_chats_with_each_local_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    let mut ask = project(home);
    for id in ["claude", "kiro-cli", "opencode", "agy", "kimi"] {
        install(home, id);
        request(home, json!({"op":"providers","select":id}));
        ask["provider"] = json!(id);
        ask["conversation"] = json!(id);
        ask["expected"] = Value::Null;
        let mut turns = vec![];
        for (action, text) in [
            (json!({"action":"start"}), "synthetic-question topic"),
            (
                json!({"action":"clarify","question":"Which team?"}),
                "Explain the teams",
            ),
            (json!({"action":"reply","question":"Which team?"}), "Blue"),
            (
                json!({"action":"clarify","question":"When?"}),
                "Explain the dates",
            ),
            (json!({"action":"reply","question":"When?"}), "Friday"),
            (
                json!({"action":"revise","index":0,"question":"Which team?"}),
                "Red",
            ),
            (json!({"action":"wrap"}), "Wrap up"),
        ] {
            ask["grill"] = action.clone();
            ask["text"] = json!(text);
            let answer = request(home, ask.clone());
            assert_eq!(answer["text"], id);
            ask["expected"] = answer["thread"].clone();
            let input = fs::read_to_string(home.join("last-input")).unwrap();
            assert_eq!(input.matches("Flow Ask · Grill me v1").count(), 1);
            assert!(input.contains(text) && input.contains("synthetic-question topic"));
            if text == "Blue" {
                assert!(input.contains("Explain the teams"));
            }
            if text == "Friday" {
                assert!(input.contains("Explain the dates") && input.contains("Blue"));
            }
            if matches!(text, "Red" | "Wrap up") {
                // Decision zero is Blue. Keep the clarification that preceded
                // it and discard the clarification from the later question.
                assert!(input.contains("Explain the teams"));
                assert!(!input.contains("Blue") && !input.contains("Friday"));
                assert!(!input.contains("Explain the dates"));
            }
            if text == "Wrap up" {
                assert!(input.contains("Markdown") && input.contains("Red"));
            } else {
                assert!(input.contains("recommendation") && input.contains("choices"));
            }
            turns.push(json!({"question":text,"answer":id,"grill":action}));
        }
        let list = request(
            home,
            json!({"op":"list","repo":ask["repo"],"previews":true}),
        );
        assert_eq!(list["summaries"][id]["title"], "synthetic-question topic");
        let history = request(
            home,
            json!({
                "op":"history","repo":ask["repo"],"key":ask["key"],
                "conversation":id,"expected":ask["expected"]
            }),
        );
        assert_eq!(history["turns"], json!(turns));

        // An ordinary follow-up must not inherit the interview instructions.
        ask["grill"] = Value::Null;
        ask["text"] = json!("synthetic-question normal");
        assert_eq!(request(home, ask.clone())["text"], id);
        let input = fs::read_to_string(home.join("last-input")).unwrap();
        assert!(!input.contains("Flow Ask · Grill me v1"));
    }
}

#[test]
fn grill_requires_a_reviewed_chat_and_valid_interview_action_before_calling_the_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    let mut ask = project(home);
    install(home, "claude");
    request(home, json!({"op":"providers","select":"claude"}));
    ask["provider"] = json!("claude");
    ask["grill"] = json!({"action":"start"});
    ask["localChat"] = json!(false);
    assert_eq!(request(home, ask.clone())["event"], "error");
    ask["conversation"] = json!("planning");
    ask["localChat"] = json!(true);
    for action in [
        json!({"action":"reply","question":"First?"}),
        json!({"action":"clarify","question":"First?"}),
        json!({"action":"revise","index":0,"question":"First?"}),
        json!({"action":"wrap"}),
        json!({"action":"start","index":0}),
        json!({"action":"execute"}),
    ] {
        ask["grill"] = action;
        assert_eq!(request(home, ask.clone())["event"], "error");
    }
    let input = home.join("last-input");
    assert!(!input.exists());
    ask["grill"] = json!({"action":"start"});
    ask["expected"] = request(home, ask.clone())["thread"].clone();
    fs::remove_file(&input).unwrap();
    for action in [
        json!({"action":"wrap"}),
        json!({"action":"reply","question":"  "}),
        json!({"action":"clarify","question":"  "}),
        json!({"action":"clarify","question":"Who?","index":0}),
        json!({"action":"reply","question":"x".repeat(16 * 1024 + 1)}),
        json!({"action":"revise","index":-1,"question":"First?"}),
        json!({"action":"revise","index":1,"question":"First?"}),
    ] {
        ask["grill"] = action;
        assert_eq!(request(home, ask.clone())["event"], "error");
    }
    assert!(!input.exists());
}

#[test]
fn opt_in_text_chats_reopen_with_only_their_own_completed_pairs_for_each_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    let mut ask = project(home);
    let list = json!({"op":"list","repo":ask["repo"],"previews":true});
    let input = home.join("last-input");
    for id in ["claude", "kiro-cli", "opencode", "agy", "kimi"] {
        install(home, id);
        request(home, json!({"op":"providers","select":id}));
        ask["provider"] = json!(id);
        let a = format!("{id}-a");
        let b = format!("{id}-b");
        ask["conversation"] = json!(&a);
        ask["text"] = json!("synthetic-question-first");
        let mut one_off = ask.clone();
        one_off.as_object_mut().unwrap().remove("localChat");
        assert_eq!(request(home, one_off.clone())["event"], "error");
        one_off.as_object_mut().unwrap().remove("conversation");
        assert_eq!(request(home, one_off), json!({"event":"answer","text":id}));
        let first = request(home, ask.clone());
        assert_eq!(first["text"], id);
        assert!(first["thread"].is_string());
        ask["conversation"] = json!(&b);
        ask["text"] = json!("synthetic-question-unrelated");
        let other = request(home, ask.clone());
        assert!(other["thread"].is_string());
        assert_ne!(first["thread"], other["thread"]);
        assert!(!fs::read_to_string(&input).unwrap().contains("first"));
        let saved = request(home, list.clone());
        assert_eq!(saved["threads"][&a], first["thread"]);
        assert_eq!(saved["threads"][&b], other["thread"]);
        assert_eq!(
            saved["summaries"][&a],
            json!({"title":"synthetic-question-first","provider":id})
        );
        assert_eq!(saved["summaries"][&b]["provider"], id);
        let mut follow = ask.clone();
        follow["conversation"] = json!(&a);
        follow["expected"] = first["thread"].clone();
        follow["text"] = json!("synthetic-question-follow");
        let next = request(home, follow);
        assert_eq!(next["text"], id);
        assert_ne!(next["thread"], first["thread"]);
        let prompt = fs::read_to_string(&input).unwrap();
        assert!(
            prompt.contains("synthetic-question-first")
                && prompt.contains("synthetic-question-follow")
        );
        assert!(prompt.contains("historical data") && prompt.contains(id));
        assert!(!prompt.contains("unrelated") && !prompt.contains("private-trace"));
        let history = request(
            home,
            json!({"op":"history","repo":ask["repo"],"key":ask["key"],
            "conversation":a,"expected":next["thread"]}),
        );
        assert_eq!(
            history["turns"],
            json!([
                {"question":"synthetic-question-first","answer":id},
                {"question":"synthetic-question-follow","answer":id}
            ])
        );
    }
    let legacy = request(home, json!({"op":"list","repo":ask["repo"]}));
    assert_eq!(legacy["threads"], json!({}));
    assert!(legacy.get("summaries").is_none());
    for item in fs::read_dir(home.join("links")).unwrap() {
        let item = item.unwrap();
        #[cfg(windows)]
        private_fs::read(&item.path()).unwrap();
        #[cfg(unix)]
        assert_eq!(item.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert!(
            !fs::read_to_string(item.path())
                .unwrap()
                .contains("private-trace")
        );
    }
}

#[test]
fn only_the_reviewed_chat_provider_checkout_and_revision_can_send_or_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    let mut ask = project(home);
    for id in ["codex", "claude", "agy"] {
        install(home, id);
    }
    let select = |id| request(home, json!({"op":"providers","select":id}));
    select("claude");
    ask["provider"] = json!("claude");
    ask["conversation"] = json!("review");
    let first = request(home, ask.clone());
    let input = home.join("last-input");
    fs::remove_file(&input).unwrap();
    let reject = |msg| {
        assert_eq!(request(home, msg)["event"], "error");
        assert!(!input.exists());
    };
    reject(ask.clone());
    ask["expected"] = first["thread"].clone();
    let mut delete = json!({"op":"delete","repo":ask["repo"],"key":ask["key"],
        "conversation":"review","expected":ask["expected"]});
    for (key, invalid) in [
        ("provider", Value::Null),
        ("trust", json!(false)),
        ("localChat", json!(false)),
        ("conversation", json!("other")),
        ("expected", json!("stale")),
        ("annotation", json!("image")),
    ] {
        let mut attempt = ask.clone();
        attempt[key] = invalid;
        reject(attempt);
    }
    let wrong = home.join("checkout/other");
    fs::create_dir(&wrong).unwrap();
    let list = request(home, json!({"op":"list","repo":wrong,"previews":true}));
    assert_eq!(list["summaries"], json!({}));
    for mut attempt in [ask.clone(), delete.clone()] {
        attempt["repo"] = json!(wrong);
        attempt["key"] = list["key"].clone();
        reject(attempt);
    }
    #[cfg(windows)]
    let lock = fs::File::open(home.join("links/.conversations.lock")).unwrap();
    #[cfg(unix)]
    let lock = fs::File::open(home.join("links")).unwrap();
    lock.lock().unwrap();
    reject(ask.clone());
    reject(delete.clone());
    lock.unlock().unwrap();
    select("agy");
    reject(ask.clone());
    let mut other = ask.clone();
    other["provider"] = json!("agy");
    reject(other);
    select("codex");
    let mut collision = ask.clone();
    collision["provider"] = json!("codex");
    collision["expected"] = Value::Null;
    reject(collision.clone());
    collision["localChat"] = json!(false);
    reject(collision);
    select("claude");
    let file = home.join("links/review.chat");
    let original = fs::read(&file).unwrap();
    let backup = home.join("fixture");
    fs::rename(&file, &backup).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&backup, &file).unwrap();
    #[cfg(windows)]
    fs::hard_link(&backup, &file).unwrap();
    reject(ask.clone());
    reject(delete.clone());
    fs::remove_file(&file).unwrap();
    fs::rename(&backup, &file).unwrap();
    #[cfg(windows)]
    set_public_read(&file, true);
    #[cfg(unix)]
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    reject(ask.clone());
    let unsafe_list = request(
        home,
        json!({"op":"list","repo":ask["repo"],"previews":true}),
    );
    assert_eq!(unsafe_list["threads"], json!({}));
    assert_eq!(unsafe_list["summaries"], json!({}));
    #[cfg(windows)]
    set_public_read(&file, false);
    #[cfg(unix)]
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let mut failed = ask.clone();
    failed["text"] = json!("synthetic-failure");
    assert_eq!(request(home, failed)["event"], "error");
    assert_eq!(fs::read(&file).unwrap(), original);
    let answer = request(home, ask.clone());
    assert!(answer["thread"].is_string());
    fs::remove_file(&input).unwrap();
    reject(ask.clone());
    reject(delete.clone());
    ask["expected"] = answer["thread"].clone();
    delete["expected"] = answer["thread"].clone();
    fs::rename(bin_path(home, "claude"), home.join("original")).unwrap();
    install(home, "claude");
    reject(ask.clone());
    fs::remove_file(bin_path(home, "claude")).unwrap();
    assert_eq!(
        request(home, delete.clone()),
        json!({"event":"deleted","thread":answer["thread"]})
    );
    assert!(!file.exists());
    reject(delete);
    install(home, "claude");
    reject(ask);
    assert!(!file.exists());
}

#[test]
fn only_subscribed_answers_stream_speech_and_private_stages_never_do() {
    let tmp = worktree();
    let home = tmp.path();
    let workspace = request(home, json!({"op":"list","repo":home}));
    for id in ["kiro-cli", "opencode", "kimi", "claude", "agy"] {
        install(home, id);
        let selected = request(home, json!({"op":"providers","select":id}));
        assert_eq!(selected["selected"], id);
        let mut ask = json!({"op":"ask","repo":home,"key":workspace["key"],
            "trust":true,"text":"synthetic-question","provider":id,"streamSpeech":true});
        let answer = json!({"event":"answer","text":id});
        assert_eq!(request(home, ask.clone()), answer);
        ask["progress"] = json!(true);
        let mut events = request_events(home, ask);
        assert_eq!(events.pop(), Some(answer));
        assert!(events.iter().all(|e| !e.to_string().contains("private")));
        events.retain(|e| e["event"] != "progress");
        if matches!(id, "kimi" | "kiro-cli" | "opencode") {
            assert_eq!(events, [json!({"event":"speech","text":id})]);
        } else {
            assert!(events.is_empty());
        }
    }
}

#[test]
fn speech_stops_on_bad_streams_and_interview_cards_stay_private_until_validated() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    #[cfg(windows)]
    private_fs::protect(home).unwrap();
    let mut ask = project(home);
    install(home, "opencode");
    request(home, json!({"op":"providers","select":"opencode"}));
    ask["provider"] = json!("opencode");
    ask["progress"] = json!(true);
    ask["streamSpeech"] = json!(true);
    ask["conversation"] = json!("private-card");
    ask["grill"] = json!({"action":"start"});
    let mut interview = request_events(home, ask.clone());
    assert_eq!(interview.pop().unwrap()["text"], "opencode");
    assert!(interview.iter().all(|e| e["event"] == "progress"));

    ask["conversation"] = json!("invalid-stream");
    ask["text"] = json!("synthetic-activity");
    ask.as_object_mut().unwrap().remove("grill");
    for invalid in ["not-json", r#"{"type":"error","error":"private-error"}"#] {
        fs::write(
            home.join("checkout/synthetic-updates"),
            format!(
                "{}\n{invalid}\n{}\n",
                json!({"type":"text","part":{"text":"A short phrase. "}}),
                json!({"type":"text","part":{"text":"private-gap"}})
            ),
        )
        .unwrap();
        let mut events = request_events(home, ask.clone());
        assert_eq!(events.pop().unwrap()["event"], "error");
        events.retain(|e| e["event"] != "progress");
        assert_eq!(
            events,
            [json!({"event":"speech","text":"A short phrase. "})]
        );
    }
    let list = request(
        home,
        json!({"op":"list","repo":ask["repo"],"previews":true}),
    );
    assert!(list["threads"]["invalid-stream"].is_null());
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
