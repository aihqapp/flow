//! Ask runs on the single request thread of a disposable desktop helper.
//! Only subscribed desktop calls receive stages. Spoken text is a separate opt-in.
use crate::{isolated::cli_adapter, process::capture_active, provider::Cli};
use anyhow::Result;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, process::Command, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stage {
    Starting,
    Running,
    Working,
    Planning,
    Reviewing,
    Read,
    Agent,
    Command,
    Search,
    Tool,
    Responding,
    Finishing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Command,
    Read,
    Search,
    Agent,
    Tool,
}

impl Action {
    pub(crate) fn stage(self) -> Stage {
        match self {
            Self::Command => Stage::Command,
            Self::Read => Stage::Read,
            Self::Search => Stage::Search,
            Self::Agent => Stage::Agent,
            Self::Tool => Stage::Tool,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
struct Counts {
    command: u32,
    read: u32,
    search: u32,
    agent: u32,
    tool: u32,
    last: Option<Action>,
}

#[derive(Default)]
struct Actions {
    // A completed id stays in this turn's map as None to suppress replays.
    calls: HashMap<String, Option<Action>>,
    counts: Counts,
}

impl Actions {
    fn record(&mut self, id: &str, fallback: Action, completed: bool) -> Action {
        if id.len() > 512 || id.trim().is_empty() {
            return fallback;
        }
        let pending = self.calls.entry(id.to_owned()).or_insert(Some(fallback));
        let Some(action) = *pending else {
            return fallback;
        };
        let action = if action == Action::Tool {
            fallback
        } else {
            action
        };
        *pending = (!completed).then_some(action);
        if completed {
            self.counts.last = Some(action);
            match action {
                Action::Command => self.counts.command += 1,
                Action::Read => self.counts.read += 1,
                Action::Search => self.counts.search += 1,
                Action::Agent => self.counts.agent += 1,
                Action::Tool => self.counts.tool += 1,
            }
        }
        action
    }
}

struct Subscription {
    cli: Cli,
    actions: Actions,
    previous: Option<(Stage, Counts)>,
    speech: Option<Speech>,
}

thread_local! {
    static SUBSCRIPTION: RefCell<Option<Subscription>> = const { RefCell::new(None) };
}

pub(crate) fn subscribe(cli: Cli, speak: bool) {
    SUBSCRIPTION.replace(Some(Subscription {
        cli,
        actions: Actions::default(),
        previous: None,
        speech: speak.then(Speech::default),
    }));
    progress(cli, Stage::Starting);
}

fn record(cli: Cli, id: &str, action: Action, completed: bool) -> Action {
    SUBSCRIPTION.with_borrow_mut(|slot| match slot {
        Some(sub) if cli == sub.cli => sub.actions.record(id, action, completed),
        _ => action,
    })
}

pub(crate) fn tool_started(cli: Cli, id: &str, action: Action) -> Action {
    record(cli, id, action, false)
}

pub(crate) fn tool_completed(cli: Cli, id: &str, action: Action) {
    record(cli, id, action, true);
}

pub(crate) fn progress(cli: Cli, stage: Stage) {
    SUBSCRIPTION.with_borrow_mut(|slot| {
        let Some(sub) = slot else { return };
        let counts = sub.actions.counts;
        if sub.cli != cli
            || crate::interrupted()
            || sub.previous == Some((stage, counts))
            // A repeated result must not displace a newer in-flight action.
            || (stage == Stage::Reviewing && sub.previous.is_some_and(|(_, old)| old == counts))
            || matches!(sub.previous, Some((Stage::Finishing, _)))
        {
            return;
        }
        // Skip intermediate updates only under pipe backpressure. Every
        // snapshot includes all successes, even those we couldn't publish.
        let mut event = json!({"event":"progress","stage":stage});
        if counts.last.is_some() {
            event["activity"] = json!(counts);
        }
        if stage == Stage::Finishing {
            if crate::desktop::send(event).is_err() {
                *slot = None;
                return;
            }
        } else if !crate::desktop::try_progress(event) {
            return;
        }
        sub.previous = Some((stage, counts));
    })
}

// Best effort, strictly contiguous. A missed write or revised snapshot
// ends previews for this request. The validated answer always follows the
// original path and is authoritative for playback and saved conversations.
#[derive(Default)]
struct Speech {
    messages: usize,
    codex: Option<(String, String)>,
}

impl Speech {
    fn delta<'a>(&mut self, cli: Cli, event: &'a Value) -> Option<&'a str> {
        if !event.is_object()
            || !event["error"].is_null()
            || matches!(event["type"].as_str(), Some("error" | "turn.failed"))
            || event["is_error"] == true
        {
            return None;
        }
        if cli != Cli::Codex {
            let Some(part) = cli_adapter::answer_part(cli, event) else {
                return Some("");
            };
            if !part["error"].is_null() || (!part["type"].is_null() && part["type"] != "text") {
                return None;
            }
            return part["text"].as_str();
        }
        // A Codex agent_message can be commentary. Only a labelled final
        // answer is eligible, and its text is a snapshot, not a delta.
        let item = &event["item"];
        if !matches!(
            event["type"].as_str(),
            Some("item.started" | "item.updated" | "item.completed")
        ) || item["type"] != "agent_message"
            || item["phase"] != "final_answer"
        {
            return Some("");
        }
        let id = item["id"].as_str()?;
        if id.is_empty() || id.len() > 512 || !item["error"].is_null() {
            return None;
        }
        let text = item["text"].as_str()?;
        let (current, prefix) = self
            .codex
            .get_or_insert_with(|| (id.to_owned(), String::new()));
        if current != id || text.len() > 1024 * 1024 {
            return None;
        }
        let delta = text.strip_prefix(prefix.as_str())?;
        prefix.push_str(delta);
        Some(delta)
    }

    fn publish(&mut self, cli: Cli, event: &Value) -> Option<()> {
        let delta = self.delta(cli, event)?;
        if delta.is_empty() {
            return Some(());
        }
        if delta
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
        {
            return None;
        }
        let visible = crate::input::display_text(delta);
        let mut rest = visible.as_str();
        // Bound both queued UI callbacks and bytes per write. Even doubling
        // every byte for JSON escaping keeps the line below macOS PIPE_BUF.
        while !rest.is_empty() {
            if self.messages >= 256 || crate::interrupted() {
                return None;
            }
            let (text, next) = rest.split_at(rest.floor_char_boundary(192));
            if !crate::desktop::try_progress(json!({"event":"speech","text":text})) {
                return None;
            }
            self.messages += 1;
            rest = next;
        }
        Some(())
    }
}

pub(crate) fn speech(cli: Cli, event: &Value) {
    SUBSCRIPTION.with_borrow_mut(|slot| {
        if let Some(sub) = slot
            && sub.cli == cli
            && let Some(speech) = &mut sub.speech
            && speech.publish(cli, event).is_none()
        {
            sub.speech = None;
        }
    });
}

// Three minutes of silence still times out. Active turns may continue
// for up to ten minutes, including provider setup and response generation.
pub(crate) fn ceiling(idle: Duration) -> Duration {
    idle.saturating_mul(4).min(Duration::from_secs(600))
}

fn codex_stage(event: &Value) -> Option<Stage> {
    let kind = event["type"].as_str()?;
    match kind {
        "thread.started" | "turn.started" => return Some(Stage::Running),
        "turn.completed" => return Some(Stage::Finishing),
        "item.started" | "item.updated" | "item.completed" => (),
        _ => return None,
    }
    let item = &event["item"];
    let action = match item["type"].as_str()? {
        "agent_message" => return Some(Stage::Responding),
        "reasoning" => return Some(Stage::Working),
        "plan" | "todo_list" => return Some(Stage::Planning),
        "command_execution" => Action::Command,
        "mcp_tool_call" => Action::Tool,
        "collab_tool_call" => Action::Agent,
        "web_search" => Action::Search,
        _ => return None,
    };
    let id = item["id"].as_str().unwrap_or_default();
    if kind != "item.completed" {
        return Some(tool_started(Cli::Codex, id, action).stage());
    }
    let success = match action {
        Action::Command => item["status"] == "completed" && item["exit_code"] == 0,
        Action::Search => item["status"].is_null() || item["status"] == "completed",
        _ => item["status"] == "completed",
    };
    if !success || !item["error"].is_null() || !event["error"].is_null() || id.trim().is_empty() {
        return Some(Stage::Working);
    }
    tool_completed(Cli::Codex, id, action);
    Some(Stage::Reviewing)
}

pub(crate) fn capture_provider(
    command: Command,
    idle: Duration,
    name: &str,
    limit: u64,
    cli: Cli,
) -> Result<String> {
    progress(cli, Stage::Running);
    // A pipe read may end anywhere in a JSON line, including inside a
    // UTF-8 sequence. Keep the original bytes for the strict final parser.
    let mut partial = Vec::new();
    capture_active(command, idle, ceiling(idle), name, limit, |chunk| {
        let mut advanced = false;
        for bytes in chunk.split_inclusive(|&byte| byte == b'\n') {
            partial.extend_from_slice(bytes);
            if partial.last() != Some(&b'\n') {
                continue;
            }
            if partial.iter().all(u8::is_ascii_whitespace) {
                partial.clear();
                continue;
            }
            // A malformed line invalidates the speech prefix. Keep draining
            // so the original final parser can report the provider failure.
            let event = serde_json::from_slice::<Value>(&partial).unwrap_or_default();
            partial.clear();
            speech(cli, &event);
            let stage = if cli == Cli::Codex {
                codex_stage(&event)
            } else {
                cli_adapter::ask_stage(cli, &event)
            };
            if let Some(stage) = stage {
                // Send the terminal summary only after the helper validates
                // the answer and the provider has exited.
                if stage != Stage::Finishing {
                    progress(cli, stage);
                }
                advanced = true;
            }
        }
        advanced
    })
}
