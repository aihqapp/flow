//! Ask runs on the single request thread of a disposable desktop helper.
//! Only subscribed desktop calls receive stages. Provider data stays here.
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
}

thread_local! {
    static SUBSCRIPTION: RefCell<Option<Subscription>> = const { RefCell::new(None) };
}

pub(crate) fn subscribe(cli: Cli) {
    SUBSCRIPTION.replace(Some(Subscription {
        cli,
        actions: Actions::default(),
        previous: None,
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
        if stage != Stage::Finishing && !crate::desktop::progress_ready() {
            return;
        }
        let mut event = json!({"event":"progress","stage":stage});
        if counts.last.is_some() {
            event["activity"] = json!(counts);
        }
        sub.previous = Some((stage, counts));
        if crate::desktop::send(event).is_err() {
            *slot = None;
        }
    })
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
            let stage = serde_json::from_slice::<Value>(&partial)
                .ok()
                .and_then(|event| {
                    if cli == Cli::Codex {
                        codex_stage(&event)
                    } else {
                        cli_adapter::ask_stage(cli, &event)
                    }
                });
            partial.clear();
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
