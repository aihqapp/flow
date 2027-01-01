//! Text-only CLI requests. The helper passes content over stdin and consumes
//! only the final answer and recognized Ask stages. Each CLI supplies its own
//! defaults unless overridden.
use super::check;
use crate::{
    ask::{Action, Stage, tool_completed, tool_started},
    process::{capture_cancellable, command},
    provider::Cli,
    providers::Options,
};
use anyhow::{Result, bail, ensure};
use serde_json::Value;
use std::{
    io::{Seek, Write},
    path::Path,
    process::Command,
    sync::atomic::AtomicBool,
    time::Duration,
};

#[path = "kimi_acp.rs"]
mod kimi_acp;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKind {
    Ask,
    Structured,
}

pub(crate) fn ask(
    cli: Cli,
    executable: &Path,
    directory: &Path,
    question: &str,
    timeout: Duration,
) -> Result<String> {
    let cmd = command(executable, directory);
    execute(
        cli,
        cmd,
        &Options::load(cli)?,
        question,
        RequestKind::Ask,
        &AtomicBool::new(false),
        timeout,
    )
}

pub(super) fn structured(
    cli: Cli,
    work: &Path,
    instructions: &str,
    data: &str,
    schema: &Value,
    cancelled: &AtomicBool,
) -> Result<String> {
    let input = format!(
        "{instructions}\nDo not use tools. Return one JSON object only, without Markdown.\nRequired JSON schema: {schema}\nInput data: {data}"
    );
    let result = execute(
        cli,
        command(&cli.executable()?, work),
        &Options::load(cli)?,
        &input,
        RequestKind::Structured,
        cancelled,
        Duration::from_secs(90),
    )?;
    // Callers parse the original response with their deny_unknown_fields
    // schema. Never reserialize here: that would swallow duplicate keys.
    ensure!(result.len() <= 64 * 1024, "CLI reply is too large");
    Ok(result)
}

fn execute(
    cli: Cli,
    mut cmd: Command,
    options: &Options,
    input: &str,
    kind: RequestKind,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<String> {
    check(cancelled)?;
    // Ask delegates tools and permissions to the user's CLI. Automated
    // tasks use their existing isolated settings. Neither path grants
    // approvals or retries with a different set of permissions.
    match (cli, kind) {
        (Cli::Claude, RequestKind::Ask) => {
            cmd.args([
                "--print",
                "--output-format",
                "stream-json",
                "--verbose",
                "--no-session-persistence",
            ]);
        }
        (Cli::Claude, RequestKind::Structured) => {
            cmd.args([
                "--print",
                "--output-format",
                "json",
                "--safe-mode",
                "--restricted",
                "--no-session-persistence",
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--permission-mode",
                "dontAsk",
                "--tools",
                "",
            ]);
        }
        (Cli::Kiro, _) => {
            cmd.args([
                "chat",
                "--no-interactive",
                "--wrap",
                "never",
                "--output-format",
                "stream-json",
            ]);
            if kind == RequestKind::Structured {
                cmd.arg("--trust-tools=");
            }
        }
        (Cli::OpenCode, RequestKind::Ask) => {
            cmd.args(["run", "--format", "json"]);
        }
        (Cli::OpenCode, RequestKind::Structured) => {
            cmd.args([
                "run",
                "--standalone",
                "--archived",
                "--agent",
                "plan",
                "--format",
                "json",
            ]);
            cmd.env("OPENCODE_PERMISSION", r#"{"*":"deny"}"#);
        }
        (Cli::Antigravity, RequestKind::Ask) => {
            cmd.args(["--print", "--output-format", "stream-json"]);
        }
        (Cli::Antigravity, RequestKind::Structured) => {
            cmd.args([
                "--print",
                "--mode",
                "plan",
                "--sandbox",
                "--no-server",
                "--disable-slash-commands",
                "--output-format",
                "json",
            ]);
        }
        (Cli::Kimi, _) => return kimi_acp::run(cmd, input, kind, cancelled, timeout),
        (Cli::Codex, _) => bail!("Use the Codex adapter."),
    }
    options.apply(&mut cmd);
    let mut stdin = tempfile::tempfile()?;
    writeln!(stdin, "{input}")?;
    stdin.rewind()?;
    cmd.stdin(stdin).env("NO_COLOR", "1");
    const LIMIT: u64 = 4 * 1024 * 1024;
    let output = if kind == RequestKind::Ask {
        crate::ask::capture_provider(cmd, timeout, cli.label(), LIMIT, cli)?
    } else {
        capture_cancellable(cmd, timeout, cli.label(), LIMIT, || check(cancelled))?
    };
    if kind == RequestKind::Ask && matches!(cli, Cli::Claude | Cli::Antigravity) {
        return stream_result(cli, &output);
    }
    answer(cli, &output)
}

fn kiro_update(item: &Value) -> (&Value, Option<&str>) {
    let update = item
        .pointer("/params/update")
        .or_else(|| item.get("update"))
        .unwrap_or(item);
    let kind = update
        .get("sessionUpdate")
        .unwrap_or(&update["type"])
        .as_str();
    (update, kind)
}

fn nonempty(field: &Value) -> Option<&str> {
    field.as_str().filter(|s| !s.trim().is_empty())
}

fn no_error(value: &Value) -> bool {
    value["error"].is_null() && matches!(value.get("is_error"), None | Some(Value::Bool(false)))
}

fn opencode_tool(part: &Value) -> Option<Stage> {
    if part.get("type").is_some_and(|kind| kind != "tool") {
        return None;
    }
    let id = nonempty(&part["callID"])?;
    let action = match nonempty(&part["tool"])? {
        "read" => Action::Read,
        "glob" | "grep" | "websearch" => Action::Search,
        "bash" | "shell" => Action::Command,
        "task" => Action::Agent,
        _ => Action::Tool,
    };
    let state = &part["state"];
    match state["status"].as_str()? {
        "pending" | "running" if no_error(part) && no_error(state) => {
            Some(tool_started(Cli::OpenCode, id, action).stage())
        }
        "completed" if no_error(part) && no_error(state) => {
            // The shell tool can finish normally with a failed command.
            if action == Action::Command && state["metadata"]["exit"] != 0 {
                return Some(Stage::Working);
            }
            tool_completed(Cli::OpenCode, id, action);
            Some(Stage::Reviewing)
        }
        "error" | "completed" => Some(Stage::Working),
        _ => None,
    }
}

fn acp_tool(cli: Cli, update: &Value) -> Option<Stage> {
    if update["status"] == "failed" {
        return Some(Stage::Working);
    }
    if !no_error(update) || !(update["kind"].is_null() || update["kind"].is_string()) {
        return None;
    }
    // ACP updates are patches. In particular a completion often has only
    // the call ID and status. Titles, input and output are free-form text.
    let action = match update["kind"].as_str() {
        Some("read") => Action::Read,
        Some("search") => Action::Search,
        Some("execute") => Action::Command,
        _ => Action::Tool,
    };
    let id = update["toolCallId"].as_str().unwrap_or_default();
    match update["status"].as_str() {
        Some("completed") => {
            tool_completed(cli, id, action);
            Some(Stage::Reviewing)
        }
        Some("pending" | "in_progress") => Some(tool_started(cli, id, action).stage()),
        None if update["status"].is_null() => Some(tool_started(cli, id, action).stage()),
        _ => None,
    }
}

fn claude_tool(id: &Value, name: &Value) -> Stage {
    let action = match name.as_str() {
        Some("Read") => Action::Read,
        Some("Glob" | "Grep" | "WebSearch") => Action::Search,
        Some("Bash") => Action::Command,
        Some("Agent" | "Task") => Action::Agent,
        _ => Action::Tool,
    };
    tool_started(Cli::Claude, id.as_str().unwrap_or_default(), action).stage()
}

fn claude_stage(event: &Value) -> Option<Stage> {
    let kind = event["type"].as_str()?;
    match kind {
        "system" if event["subtype"] == "init" => Some(Stage::Running),
        "tool_progress" => Some(claude_tool(&event["tool_use_id"], &event["tool_name"])),
        "assistant" | "user" => {
            // One message can contain several parallel calls or results.
            // Record every block, emitting just the last recognized stage.
            let mut stage = None;
            for block in event["message"]["content"].as_array()? {
                stage = Some(match (kind, block["type"].as_str()) {
                    ("assistant", Some("tool_use")) => claude_tool(&block["id"], &block["name"]),
                    ("assistant", Some("thinking")) => Stage::Working,
                    ("assistant", Some("text")) if block["text"].is_string() => Stage::Responding,
                    ("user", Some("tool_result")) => {
                        if let Some(id) = nonempty(&block["tool_use_id"])
                            && no_error(block)
                        {
                            tool_completed(Cli::Claude, id, Action::Tool);
                            Stage::Reviewing
                        } else {
                            Stage::Working
                        }
                    }
                    _ => continue,
                });
            }
            stage
        }
        _ => None,
    }
}

fn antigravity_tool(step: &Value, state: &str) -> Stage {
    let info = &step["tool_info"];
    let subagents = &step["subagent_info"];
    let spawned = subagents["subagents"].as_array().is_some_and(|agents| {
        !agents.is_empty()
            && agents
                .iter()
                .all(|agent| nonempty(&agent["conversation_id"]).is_some() && no_error(agent))
    });
    let name = nonempty(&step["tool_name"]).or_else(|| nonempty(&info["name"]));
    let action = match name {
        _ if spawned => Action::Agent,
        Some("invoke_subagent") => Action::Agent,
        Some("run_command") => Action::Command,
        Some("read_file" | "view_file") => Action::Read,
        Some("grep_search" | "find_by_name" | "search_web") => Action::Search,
        _ => Action::Tool,
    };
    // Step numbers are unique only within their conversation.
    let (Some(conversation), Some(index)) = (
        nonempty(&step["conversation_id"]),
        step["step_index"].as_u64(),
    ) else {
        return if state == "ACTIVE" {
            action.stage()
        } else {
            Stage::Working
        };
    };
    let id = format!("{conversation}:{index}");
    if state == "ACTIVE" {
        return tool_started(Cli::Antigravity, &id, action).stage();
    }
    // A failed invocation is also DONE, with the error inside tool_info.
    let valid = if action == Action::Agent || !subagents.is_null() {
        spawned
    } else {
        name.is_some() && info.is_object()
    };
    if valid && no_error(step) && no_error(info) && no_error(subagents) {
        tool_completed(Cli::Antigravity, &id, action);
        Stage::Reviewing
    } else {
        Stage::Working
    }
}

// Never forward provider text, tool arguments, or even provider-supplied
// status labels. Kimi calls this only for the active ACP session and turn.
pub(crate) fn ask_stage(cli: Cli, event: &Value) -> Option<Stage> {
    if !no_error(event) || event["type"] == "error" {
        return None;
    }
    match cli {
        Cli::Claude => claude_stage(event),
        Cli::Antigravity if event["event"] == "step_update" => {
            let step = &event["step_update"];
            match (step["step_type"].as_str()?, step["state"].as_str()?) {
                ("tool", state @ ("ACTIVE" | "DONE")) => Some(antigravity_tool(step, state)),
                ("user_input", "DONE") => Some(Stage::Working),
                ("agent_response", "ACTIVE" | "DONE") if step["text_delta"].is_string() => {
                    Some(Stage::Responding)
                }
                _ => None,
            }
        }
        Cli::OpenCode => match event["type"].as_str()? {
            "step_start" | "reasoning" => Some(Stage::Working),
            "tool_use" => opencode_tool(&event["part"]),
            "text" if event["part"]["text"].is_string() => Some(Stage::Responding),
            _ => None,
        },
        Cli::Kiro | Cli::Kimi => {
            let (update, kind) = if cli == Cli::Kiro {
                kiro_update(event)
            } else {
                let update = &event["params"]["update"];
                (update, update["sessionUpdate"].as_str())
            };
            match kind? {
                "agent_thought_chunk" if update["content"]["text"].is_string() => {
                    Some(Stage::Working)
                }
                "plan" => Some(Stage::Planning),
                "tool_call" | "tool_call_update" => acp_tool(cli, update),
                "agent_message_chunk" if update["content"]["text"].is_string() => {
                    Some(Stage::Responding)
                }
                _ => None,
            }
        }
        Cli::Antigravity | Cli::Codex => None,
    }
}

// Neither intermediate messages nor tool output are an answer. Accept one
// successful terminal result, and never expose provider error details.
fn stream_result(cli: Cli, output: &str) -> Result<String> {
    let invalid = || anyhow::anyhow!("{} did not return a valid answer", cli.label());
    let mut result = None;
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        let item: Value = serde_json::from_str(line).map_err(|_| invalid())?;
        let kind = if cli == Cli::Claude {
            &item["type"]
        } else {
            &item["event"]
        };
        ensure!(
            result.is_none()
                && kind.is_string()
                && kind != "error"
                && item["error"].is_null()
                && item["is_error"] != true,
            "{}",
            invalid()
        );
        if kind == "result" {
            let text = if cli == Cli::Claude {
                ensure!(
                    item["subtype"] == "success" && item["is_error"] == false,
                    "{}",
                    invalid()
                );
                &item["result"]
            } else {
                ensure!(
                    item["result"]["status"] == "SUCCESS" && item["result"]["error"].is_null(),
                    "{}",
                    invalid()
                );
                &item["result"]["response"]
            };
            result = Some(text.as_str().ok_or_else(invalid)?.to_owned());
        }
    }
    checked_answer(result.ok_or_else(invalid)?)
}

// The same parts form the final answer and its optional spoken prefix.
// Kimi also checks the prompt and session before calling this helper.
pub(crate) fn answer_part(cli: Cli, item: &Value) -> Option<&Value> {
    match cli {
        Cli::OpenCode if item["type"] == "text" => Some(&item["part"]),
        Cli::Kiro => {
            let (update, kind) = kiro_update(item);
            (kind == Some("agent_message_chunk")).then_some(&update["content"])
        }
        Cli::Kimi => {
            let update = &item["params"]["update"];
            (update["sessionUpdate"] == "agent_message_chunk").then_some(&update["content"])
        }
        _ => None,
    }
}

fn answer(cli: Cli, output: &str) -> Result<String> {
    let mut answer = String::new();
    let invalid = || anyhow::anyhow!("{} did not return a valid answer", cli.label());
    match cli {
        Cli::Claude | Cli::Antigravity => {
            let item: Value = serde_json::from_str(output).map_err(|_| invalid())?;
            ensure!(
                item["is_error"] != true && item["error"].is_null(),
                "{}",
                invalid()
            );
            answer.push_str(
                item["result"]
                    .as_str()
                    .or_else(|| item["response"].as_str())
                    .ok_or_else(invalid)?,
            );
        }
        Cli::Kiro | Cli::OpenCode => {
            for line in output.lines().filter(|s| !s.trim().is_empty()) {
                let item: Value = serde_json::from_str(line).map_err(|_| invalid())?;
                ensure!(
                    item["type"] != "error" && item["error"].is_null(),
                    "{}",
                    invalid()
                );
                if let Some(part) = answer_part(cli, &item) {
                    answer.push_str(part["text"].as_str().ok_or_else(invalid)?);
                }
            }
        }
        _ => bail!("Unexpected CLI output"),
    }
    checked_answer(answer)
}

fn checked_answer(answer: String) -> Result<String> {
    ensure!(
        !answer.trim().is_empty() && !answer.contains('\0') && answer.len() <= 1024 * 1024,
        "Missing or invalid CLI answer"
    );
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn fixture(directory: &Path, script: &str) -> Result<Command> {
        let bin = directory.join("fixture cli");
        fs::write(&bin, format!("#!/bin/sh\nset -eu\n{script}\n"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o700))?;
            Ok(command(&bin, directory))
        }
        #[cfg(windows)]
        {
            let mut cmd = crate::process::test_shell();
            cmd.current_dir(directory).arg("fixture cli");
            Ok(cmd)
        }
    }

    #[test]
    fn structured_adapters_keep_isolation_use_stdin_and_filter_results() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let dir = tempdir()?;
        for (cli, flags, response) in [
            (
                Cli::Claude,
                "--safe-mode*--restricted*--strict-mcp-config*--tools",
                r#"{"is_error":false,"result":"visible","trace":"hidden"}"#,
            ),
            (
                Cli::OpenCode,
                "--standalone*--agent*plan*--format*json",
                r#"{"type":"reasoning","part":{"text":"hidden"}}
{"type":"text","part":{"text":"visible"}}"#,
            ),
            (
                Cli::Kiro,
                "--no-interactive*--output-format*stream-json*--trust-tools=",
                r#"{"type":"agent_thought_chunk","content":{"text":"hidden"}}
{"type":"agent_message_chunk","content":{"text":"vis"}}
{"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"ible"}}}}"#,
            ),
            (
                Cli::Antigravity,
                "--mode*plan*--sandbox*--no-server",
                r#"{"response":"visible","trace":"hidden"}"#,
            ),
        ] {
            let script = format!(
                r#"
case "$*" in *--model*|*private*|*--auto*|*--trust-all-tools*) exit 1;; esac
case "$*" in *{flags}*) ;; *) exit 2;; esac
test "$(cat)" = "private input"
echo hidden >&2
echo '{response}'
"#
            );
            let cmd = fixture(dir.path(), &script)?;
            assert_eq!(
                execute(
                    cli,
                    cmd,
                    &Options::default(),
                    "private input",
                    RequestKind::Structured,
                    &AtomicBool::new(false),
                    Duration::from_secs(3)
                )?,
                "visible"
            );
        }
        Ok(())
    }

    #[test]
    fn ask_requires_one_successful_terminal_result() {
        for (cli, intermediate, failed, success) in [
            (
                Cli::Claude,
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"private"}]}}"#,
                r#"{"type":"result","subtype":"success","is_error":true,"result":"private"}"#,
                r#"{"type":"result","subtype":"success","is_error":false,"result":"answer"}"#,
            ),
            (
                Cli::Antigravity,
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"private"}}"#,
                r#"{"event":"result","result":{"status":"ERROR","response":"private"}}"#,
                r#"{"event":"result","result":{"status":"SUCCESS","response":"answer"}}"#,
            ),
        ] {
            for stream in [
                intermediate.to_owned(),
                format!("{intermediate}\n{failed}"),
                format!("{success}\n{success}"),
                format!("private\n{success}"),
                format!("{success}\n{failed}"),
            ] {
                let error = stream_result(cli, &stream).unwrap_err();
                assert!(!format!("{error:#}").contains("private"));
            }
        }
    }

    #[test]
    fn no_private_output_or_partial_failure_rendered() {
        for (cli, error) in [
            (
                Cli::Claude,
                r#"{"is_error":true,"result":"private details"}"#,
            ),
            (
                Cli::OpenCode,
                r#"{"type":"text","part":{"text":"private"}}
{"type":"error","text":"private details"}"#,
            ),
            (Cli::Antigravity, "private details"),
            (
                Cli::Kiro,
                r#"{"type":"agent_thought_chunk","content":{"text":"private"}}"#,
            ),
        ] {
            assert!(!format!("{:#}", answer(cli, error).unwrap_err()).contains("private"));
        }
    }

    const KIMI_HANDSHAKE: &str = r#"
test "$*" = acp
read -r line; echo '{"id":1,"result":{"protocolVersion":1}}'
read -r line; echo '{"id":2,"result":{"sessionId":"fixture"}}'
read -r line
"#;

    const KIMI_PLAN: &str = r#"
case "$line" in *session/set_mode*plan*) ;; *) exit 3;; esac
echo '{"id":3,"result":{}}'
read -r line
"#;

    const KIMI_PROMPT: &str = r#"
case "$line" in *session/prompt*private*) ;; *) exit 4;; esac
"#;

    #[test]
    fn only_current_session_updates_extend_kimi_ask() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let dir = tempdir()?;
        // Allow for process startup on busy builders. The 2.5s stream must
        // still exceed one idle interval, so only matching updates can save it.
        for session in ["fixture", "other"] {
            let updates = r#"
for i in 1 2 3 4 5 6 7 8 9 10; do
    echo '{"method":"session/update","params":{"sessionId":"SESSION","update":{"sessionUpdate":"agent_thought_chunk","content":{"text":"private"}}}}'
    sleep 0.25
done
echo '{"method":"session/update","params":{"sessionId":"fixture","update":{"sessionUpdate":"agent_message_chunk","content":{"text":"answer"}}}}'
echo '{"id":4,"result":{"stopReason":"end_turn"}}'
"#.replace("SESSION", session);
            let cmd = fixture(
                dir.path(),
                &format!("{KIMI_HANDSHAKE}{KIMI_PROMPT}{updates}"),
            )?;
            let result = kimi_acp::run(
                cmd,
                "private",
                RequestKind::Ask,
                &AtomicBool::new(false),
                Duration::from_secs(2),
            );
            if session == "fixture" {
                assert_eq!(result?, "answer");
            } else {
                assert!(result.unwrap_err().to_string().contains("inactivity"));
            }
        }
        Ok(())
    }

    #[test]
    fn kimi_keeps_default_mode_for_ask_and_never_grants_permissions() -> Result<()> {
        #[cfg(windows)]
        let _slot = crate::process::fixture_slot();
        let dir = tempdir()?;
        for (kind, denied) in [
            (RequestKind::Ask, false),
            (RequestKind::Ask, true),
            (RequestKind::Structured, false),
            (RequestKind::Structured, true),
        ] {
            let mut script = String::from(KIMI_HANDSHAKE);
            if kind == RequestKind::Structured {
                script.push_str(KIMI_PLAN);
            }
            script.push_str(KIMI_PROMPT);
            if denied {
                script.push_str(
                    r#"echo '{"id":9,"method":"session/request_permission"}'
"#,
                );
            }
            script.push_str(r#"
echo '{"method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"text":"private"}}}}'
echo '{"method":"session/update","params":{"sessionId":"fixture","update":{"sessionUpdate":"agent_message_chunk","content":{"text":"answer"}}}}'
echo '{"id":4,"result":{"stopReason":"end_turn"}}'
"#);
            let cmd = fixture(dir.path(), &script)?;
            let result = execute(
                Cli::Kimi,
                cmd,
                &Options::default(),
                "private",
                kind,
                &AtomicBool::new(false),
                Duration::from_secs(3),
            );
            if denied {
                assert!(result.unwrap_err().to_string().contains("permissions"));
            } else {
                assert_eq!(result?, "answer");
            }
        }
        Ok(())
    }
}
