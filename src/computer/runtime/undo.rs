//! The desktop keeps session receipts in memory. Separate consent enables a bounded private file.
mod store;
use super::{
    Action, Command, Controller, Inbox, Kind, View, Window, nonce, observe, send, target::Field,
};
use crate::computer::history;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    id: String,
    task: Option<String>,
    created: u64,
    window: Window,
    change: Change,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum Change {
    Field {
        key: Field,
        previous: String,
        updated: String,
    },
    Focus {
        from: Window,
    },
    Scroll {
        x: i32,
        y: i32,
    },
    Shortcut {
        original: String,
        inverse: String,
    },
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn forget(task: Option<&str>) -> Result<()> {
    store::forget(task)
}

pub(super) fn record(
    previous: &Window,
    before: &View,
    after: &View,
    action: &Action,
    event: &mut Value,
) -> Result<()> {
    let edit = match action.kind {
        Kind::SetValue | Kind::Type | Kind::Key => before.edit(after, action),
        _ => None,
    };
    let change = match action.kind {
        _ if edit.is_some() => {
            let (key, previous, updated) = edit.context("Missing field")?;
            Change::Field {
                key,
                previous,
                updated,
            }
        }
        Kind::Focus if !previous.matches(&after.window) => Change::Focus {
            from: previous.clone(),
        },
        Kind::Scroll => Change::Scroll {
            x: action.x,
            y: action.y,
        },
        Kind::Key => {
            let inverse = match action.text.to_ascii_lowercase().as_str() {
                "cmd+z" => "cmd+shift+z",
                "cmd+shift+z" => "cmd+z",
                "cmd+[" => "cmd+]",
                "cmd+]" => "cmd+[",
                "cmd+=" => "cmd+-",
                "cmd+-" => "cmd+=",
                _ => return invalidate_redo(event),
            };
            Change::Shortcut {
                original: action.text.clone(),
                inverse: inverse.into(),
            }
        }
        Kind::Move => return Ok(()),
        _ => return invalidate_redo(event),
    };
    save(&after.window, change, event)
}

/// Plan mode reuses the private undo stack. The standalone Undo workflow
/// rebinds to the original window and requests a separate decision.
#[cfg(feature = "computer-plans")]
pub(crate) fn planned_focus(from: &Window, to: &Window, event: &mut Value) -> Result<()> {
    ensure!(
        from != to && from.launched > 0 && to.launched > 0,
        "Missing verified focus change."
    );
    save(to, Change::Focus { from: from.clone() }, event)
}

fn save(window: &Window, change: Change, event: &mut Value) -> Result<()> {
    let entry = Entry {
        id: nonce()?,
        task: history::current_id(),
        created: now(),
        window: window.clone(),
        change,
    };
    if entry.task.is_some() && history::remember_undo()? {
        store::push(entry)?;
        event["undoChange"] = json!("stored");
        return Ok(());
    }
    event["undoEntry"] = json!(serde_json::to_string(&entry)?);
    event["undoChange"] = json!("push");
    Ok(())
}

pub(crate) fn invalidate_redo(event: &mut Value) -> Result<()> {
    event["undoChange"] = json!("invalidate");
    if history::current_id().is_some() && history::remember_undo()? {
        store::clear_redo()?;
    }
    Ok(())
}

impl Entry {
    fn target(&self, redo: bool) -> &Window {
        if let Change::Focus { from } = &self.change
            && !redo
        {
            return from;
        }
        &self.window
    }
    fn proposal(&self, view: &View, redo: bool) -> Result<Action> {
        ensure!(
            view.window == *self.target(redo),
            "The original window changed. No undo was sent."
        );
        let mut action = match &self.change {
            Change::Field {
                key,
                previous,
                updated,
            } => {
                let (expected, next) = if redo {
                    (previous, updated)
                } else {
                    (updated, previous)
                };
                return view.restore(key, expected, next);
            }
            Change::Focus { .. } => {
                let mut a = Action::new(Kind::Focus);
                a.label = view.window.app_name.clone();
                a.pid = view.window.pid;
                a
            }
            Change::Scroll { x, y } => {
                ensure!(
                    crate::shortcut::valid_scroll(*x, *y),
                    "Invalid scroll receipt."
                );
                let mut a = Action::new(Kind::Scroll);
                a.x = if redo { *x } else { -x };
                a.y = if redo { *y } else { -y };
                a
            }
            Change::Shortcut { original, inverse } => {
                let mut a = Action::new(Kind::Key);
                a.text = if redo { original } else { inverse }.clone();
                ensure!(
                    matches!(
                        a.text.to_ascii_lowercase().as_str(),
                        "cmd+z" | "cmd+shift+z" | "cmd+[" | "cmd+]" | "cmd+=" | "cmd+-"
                    ),
                    "Invalid shortcut receipt."
                );
                a
            }
        };
        view.bind(&mut action)?;
        Ok(action)
    }
}

pub(crate) fn run(path: &Path, redo: bool, receipt: Option<&str>) -> Result<Value> {
    let persistent = history::current_id().is_some() && history::remember_undo()?;
    let entry = if persistent {
        store::top(redo)?
    } else {
        let raw = receipt.context(if redo {
            "Nothing to redo."
        } else {
            "No reversible Flow action yet."
        })?;
        ensure!(raw.len() <= 65536, "Invalid undo record.");
        serde_json::from_str::<Entry>(raw)
            .ok()
            .context("Invalid undo record.")?
    };
    let title = if redo { "Redo" } else { "Undo" };
    let target = entry.target(redo);
    let inbox = Inbox::open(Some(Duration::from_secs(300)));
    let mut ctrl = Controller::open(path)?;
    let preview = observe(&mut ctrl, target)?;
    let action = entry.proposal(&preview, redo)?;
    let token = nonce()?;
    let details = match entry.change {
        Change::Field { .. } => action.description(),
        Change::Focus { .. } => format!("Restore focus to {}.", target.app_name),
        _ => format!(
            "{}\nThis sends an inverse command. The exact previous state may not be recoverable.",
            action.description()
        ),
    };
    send(
        json!({"event":"approval","token":token,"text":target.describe(),
        "actions":[{"name":title,"details":details}]}),
    )?;
    match inbox.decision()? {
        Command::Approve { token: received } if token == received => {}
        Command::Cancel | Command::Deny { .. } | Command::Pause => {
            return Ok(json!({"event":"cancelled","text":"No change made."}));
        }
        _ => bail!("The review expired. No change made."),
    }
    let input = crate::takeover::InputStamp::now();
    let before = observe(&mut ctrl, target)?;
    preview.confirm(&before, &action)?;
    ensure!(
        entry.proposal(&before, redo)? == action,
        "The original target changed."
    );
    if inbox.poll(Duration::ZERO)?.is_some() {
        return Ok(json!({"event":"cancelled","text":"No change made."}));
    }
    ensure!(
        input.check().is_ok(),
        "Manual input detected. Review again."
    );
    // Consume before dispatch. An interrupted or uncertain dispatch must
    // never leave a live receipt for accidental replay.
    let reserved = if persistent {
        Some(store::reserve(&entry, redo)?)
    } else {
        None
    };
    let change = if redo { "redo" } else { "undo" };
    send(
        json!({"event":"progress","text":"Rechecking the original action…","paused":false,
        "undoChange":if persistent {"stored"}else if redo {"dropRedo"}else{"dropUndo"}}),
    )?;
    if inbox.poll(Duration::ZERO)?.is_some() {
        return Ok(json!({"event":"cancelled","text":"No change sent."}));
    }
    let reply = ctrl
        .request(
            json!({"cmd":"act","input":input,"pid":target.pid,"window_id":target.window_id,
        "activate":matches!(action.kind,Kind::Key|Kind::Scroll),"action":action}),
        )
        .context("Undo could not be confirmed. Inspect the original window before continuing.")?;
    ensure!(reply["dispatched"] == true, "Undo was not confirmed.");
    if inbox.poll(Duration::from_millis(175))?.is_some() {
        return Ok(
            json!({"event":"cancelled","text":"Stopped after dispatch. Check the original window."}),
        );
    }
    let after =
        observe(&mut ctrl, target).context("Action sent. Check the target before continuing.")?;
    let report = if action.kind == Kind::SetValue {
        ensure!(
            before.edit(&after, &action).is_some(),
            "The new value could not be verified. Check the field."
        );
        "Verified the restored field value"
    } else if action.kind == Kind::Focus {
        "Focus restored"
    } else {
        before.effect(&after, &action)
    };
    let mut result =
        json!({"event":"result","text":format!("{title} · {report}"),"steps":[report]});
    if let Some(reservation) = reserved {
        reservation.complete(entry, redo)?;
        return Ok(result);
    }
    result["undoChange"] = json!(change);
    result["undoEntry"] = json!(serde_json::to_string(&entry)?);
    Ok(result)
}
