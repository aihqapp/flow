//! Opt-in journal of desktop Computer Use tasks. Project events onto known,
//! reviewable fields before writing. Never persist bridge messages, nonces,
//! controller output, window readouts, screenshots or planner replies.
mod store;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::Write,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(unix)]
pub(crate) use store::private;
use store::{Catalog, Settings};
pub(crate) use store::{open as open_private, private_dir, remember_undo, retention_days};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Serialize, Deserialize)]
struct Summary {
    id: String,
    kind: String,
    goal: Option<String>,
    started: u64,
    updated: u64,
    status: String,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    at: u64,
    kind: String,
    text: String,
}

struct Journal {
    file: File,
    id: String,
    buttons: bool,
    steps: usize,
}

impl Journal {
    fn append(&mut self, kind: &str, text: &str) -> Result<()> {
        let entry = Entry {
            at: now(),
            kind: kind.into(),
            text: text.into(),
        };
        let mut bytes = serde_json::to_vec(&entry)?;
        bytes.push(b'\n');
        self.file.write_all(&bytes)?;
        self.file.sync_data()?;
        Ok(())
    }
}

// A desktop process runs one task. Its input reader and dispatcher can run
// concurrently. Serialize the journal before acknowledging either direction.
static ACTIVE: Mutex<Option<Journal>> = Mutex::new(None);

pub(crate) fn current_id() -> Option<String> {
    ACTIVE.lock().ok()?.as_ref().map(|log| log.id.clone())
}

fn goal(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty()
        || text.len() > 8192
        || crate::privacy::sensitive(text)
        || text.contains(['@', '?', '#', '=', '/', '\\'])
        || text.chars().any(|c| c.is_control() && !c.is_whitespace())
    {
        return None;
    }
    for word in text
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
    {
        if matches!(
            word,
            "password"
                | "passphrase"
                | "passcode"
                | "otp"
                | "pin"
                | "secret"
                | "token"
                | "bearer"
                | "api"
                | "authorization"
                | "cookie"
                | "type"
                | "write"
                | "set"
                | "fill"
                | "select"
                | "paste"
                | "enter"
                | "insert"
                | "submit"
                | "input"
                | "email"
                | "login"
                | "credential"
                | "card"
                | "clipboard"
        ) || word.len() >= 32
            || word.bytes().filter(u8::is_ascii_digit).count() >= 5
        {
            return None;
        }
    }
    Some(text.to_owned())
}

pub(crate) fn begin(kind: &str, text: &str) -> Result<()> {
    let catalog = Catalog::open()?;
    if !catalog.settings.enabled {
        catalog.prune()?;
        return Ok(());
    }
    let started = now();
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("Cannot allocate a task ID."))?;
    let id = format!("{started:016x}{:032x}", u128::from_ne_bytes(bytes));
    let head = Summary {
        id: id.clone(),
        kind: kind.into(),
        goal: if kind == "undo" { None } else { goal(text) },
        started,
        updated: started,
        status: "running".into(),
    };
    let file = catalog.create(&head)?;
    catalog.prune()?;
    *ACTIVE.lock().expect("task journal lock") = Some(Journal {
        file,
        id,
        buttons: kind == "computer",
        steps: 0,
    });
    Ok(())
}

pub(crate) fn input(line: &str) -> Result<()> {
    let mut active = ACTIVE.lock().expect("task journal lock");
    let Some(log) = active.as_mut() else {
        return Ok(());
    };
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Ok(());
    };
    let Some(op) = request["op"].as_str() else {
        return Ok(());
    };
    let label = match op {
        "approve" => "Approval submitted",
        "decide" if request["decision"] == "approve" => "Review accepted",
        "decide" if request["decision"] == "routine" => "Routine action requested",
        "decide" if request["decision"] == "authorized_text" => {
            "Authorized text planning requested"
        }
        "decide" => "Review denied",
        "deny" => "Skip requested",
        "pause" => "Pause requested",
        "resume" => "Resume requested",
        "replan" => "Plan change requested",
        "answer" => "Clarification submitted",
        "cancel" => "Stop requested",
        _ => return Ok(()),
    };
    if op == "cancel" {
        let _ = log.append(op, label);
        return Ok(());
    }
    log.append(op, label)
}

// Only retain known progress messages. Unknown strings may contain values
// from the screen or the model, even when the task goal itself was innocuous.
fn progress(text: &str) -> &str {
    match text {
        "Checking access to the selected window…"
        | "Checking the window and planning the next step…"
        | "Checking the window before continuing…"
        | "Rechecking the approved target…"
        | "Checking the effect…"
        | "Open requested."
        | "Opening a temporary browser…"
        | "Planning from the temporary browser…"
        | "Rechecking the tab and page…"
        | "Waiting for browser content…"
        | "Ready for another browser command."
        | "Rechecking the original action…"
        | "Step reviewed."
        | "Watching the selected window."
        | "Wait briefly"
        | "Manual input detected. Review the target again before resuming." => text,
        _ => "Working",
    }
}

fn review(value: &Value) -> &'static str {
    let action = &value["actions"][0];
    match action["name"].as_str() {
        Some("Undo" | "Undo last") => return "Review undo",
        Some("Redo") => return "Review redo",
        Some("Switch apps") => return "Review app switch",
        _ => {}
    }
    let details = action["details"].as_str().unwrap_or_default();
    let description = details.lines().next_back().unwrap_or_default();
    match description.split_whitespace().next().unwrap_or_default() {
        "Click" => "Review click",
        "Right-click" => "Review right click",
        "Double-click" => "Review double click",
        "Move" => "Review pointer movement",
        "Drag" => "Review drag",
        "Scroll" => "Review scroll",
        "Press" if description.starts_with("Press key") => "Review shortcut",
        "Press" => "Review button press",
        "Set" => "Review field change",
        "Type" => "Review typing",
        "Open" => "Review opening a destination",
        "Switch" => "Review tab switch",
        "Return" => "Review navigation",
        "Close" => "Review tab closure",
        "Reload" => "Review page reload",
        "Submit" => "Review form submission",
        _ => "Review requested",
    }
}

fn outcome(step: &str) -> &str {
    if step.starts_with("Skipped by the user") {
        return "Skipped by the user";
    }
    match step.rsplit(" · ").next() {
        Some(
            value @ ("Verified the new field value"
            | "Observed a window change"
            | "Verified change"
            | "Page changed"
            | "Effect unverified"
            | "Read browser content"
            | "Waited for page"
            | "Found requested text"
            | "Skipped. Remaining browser steps discarded."
            | "Read the selected window"
            | "Waited for the window to update"
            | "Verified the restored field value"
            | "Focus restored"
            | "Dispatch confirmed, visible effect unverified"
            | "Open requested"),
        ) => value,
        _ => "Step recorded",
    }
}

pub(crate) fn event(value: &Value) -> Result<()> {
    let result = record(value);
    if matches!(
        value["event"].as_str(),
        Some("result" | "cancelled" | "error")
    ) {
        return Ok(());
    }
    result
}
fn record(value: &Value) -> Result<()> {
    let mut active = ACTIVE.lock().expect("task journal lock");
    let Some(log) = active.as_mut() else {
        return Ok(());
    };
    let kind = value["event"].as_str().unwrap_or_default();
    let text = value["text"].as_str().unwrap_or_default();
    if let Some(steps) = value["steps"].as_array() {
        // Buttons sends the whole prospective plan, including unexecuted
        // steps. Only its index describes confirmed presses before completion.
        let count = value["index"]
            .as_u64()
            .map_or(steps.len(), |i| i as usize)
            .min(steps.len());
        for step in steps.iter().take(count).skip(log.steps) {
            let label = if log.buttons {
                "Button press confirmed"
            } else {
                outcome(step.as_str().unwrap_or_default())
            };
            log.append("step", &format!("Step {} · {label}", log.steps + 1))?;
            log.steps += 1;
        }
    }
    // Protocol 2 receipts are projected onto fixed labels. Never persist
    // the decision token, review rows, arguments, readout or evidence.
    if let Some(receipts) = value["receipts"].as_array() {
        for entry in receipts.iter().take(32).skip(log.steps) {
            if entry["ordinal"] != log.steps + 1 {
                break;
            }
            let label = match entry["outcome"].as_str() {
                Some("verified") => "Verified result",
                Some("satisfied") => "Already satisfied",
                Some("sent") => "Sent to app",
                Some("uncertain") => "Action unconfirmed",
                _ => "Stopped",
            };
            log.append("step", &format!("Step {} · {label}", log.steps + 1))?;
            log.steps += 1;
        }
    }
    let message = match kind {
        "review" => "Review requested",
        "approval" => review(value),
        "question" => "Clarification requested",
        "preview" => "Button review requested",
        "paused" => "Paused",
        "progress" if value["paused"] == true => "Paused",
        "progress" => progress(text),
        "result" if matches!(text, "Window content changed." | "The phrase appeared.") => text,
        "result" => "Task finished",
        "cancelled" => "Task stopped",
        "error" => "Task failed. Check the target before trying again.",
        _ => return Ok(()),
    };
    let result = log.append(kind, message);
    if matches!(kind, "result" | "cancelled" | "error") {
        *active = None;
    }
    result
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Query {
    Configure {
        enabled: bool,
        #[serde(default)]
        remember_undo: bool,
        days: u32,
        expected: Option<Value>,
    },
    List {
        #[serde(default)]
        search: String,
        before: Option<String>,
    },
    Detail {
        id: String,
        #[serde(default)]
        offset: usize,
    },
    Delete {
        id: String,
    },
    Clear,
}

pub(crate) fn query(query: Query) -> Result<Value> {
    let mut catalog = Catalog::open()?;
    let mut response = json!({});
    let mut search = String::new();
    let mut before = None;
    match query {
        Query::Configure {
            enabled,
            days,
            remember_undo,
            expected,
        } => {
            // Compare under the catalog lock. Older clients omit the precondition.
            if let Some(previous) = expected {
                ensure!(
                    previous == json!(catalog.settings),
                    "Task history preferences changed. Refresh before editing."
                );
            }
            catalog.configure(Settings {
                enabled,
                days,
                remember_undo: enabled && remember_undo,
            })?;
        }
        Query::Delete { id } => catalog.delete(Some(&id))?,
        Query::Clear => catalog.delete(None)?,
        Query::List {
            search: term,
            before: cursor,
        } => {
            ensure!(term.len() <= 8192, "Search term too long.");
            search = term.trim().to_lowercase();
            before = cursor;
        }
        Query::Detail { id, offset } => {
            catalog.prune()?;
            let (item, timeline) = catalog.read(&id)?;
            let tail = timeline
                .get(offset..)
                .context("Invalid timeline position.")?;
            let end = tail.len().min(100);
            response["task"] = json!(item);
            response["timeline"] = json!(&tail[..end]);
            if end < tail.len() {
                response["offset"] = json!(offset + end);
            }
        }
    }
    if response["task"].is_null() {
        let mut tasks = Vec::<Summary>::new();
        for id in catalog.prune()? {
            if before.as_ref().is_some_and(|cursor| &id >= cursor) {
                continue;
            }
            let (item, _) = catalog.read(&id)?;
            let category = match item.kind.as_str() {
                "computer" => "buttons",
                "start" => "flow tasks",
                _ => &item.kind,
            };
            if !category.contains(&search)
                && !item.kind.contains(&search)
                && !item.status.contains(&search)
                && !item
                    .goal
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&search)
            {
                continue;
            }
            if tasks.len() == 25 {
                response["before"] = json!(tasks.last().unwrap().id);
                break;
            }
            tasks.push(item);
        }
        response["tasks"] = json!(tasks);
    }
    response["settings"] = json!(catalog.settings);
    Ok(json!({"event":"result","text":serde_json::to_string(&response)?}))
}
