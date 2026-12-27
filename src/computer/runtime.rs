//! One reviewed task per desktop process. Planners never own the controller.
mod action;
pub(super) mod inbox;
mod launch;
mod target;
pub(crate) mod undo;

use super::{
    native::{Window, controller::Controller},
    planner,
};
use crate::desktop::send;
use action::{Action, Kind};
use anyhow::{Context, Result, bail, ensure};
use inbox::{Command, Inbox};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};
use target::{View, choose, observe};

pub struct Options {
    pub provider: String,
    pub vision: bool,
    pub allow_switch: bool,
}

pub fn controls(path: &Path, pid: u32) -> Result<Value> {
    let mut controller = Controller::open(path)?;
    let target = choose(&mut controller, pid, "")?;
    Ok(observe(&mut controller, &target)?.controls())
}

/// A watch is scoped to one live window and this pipe's lifetime. No model,
/// screenshots, persistent transcript, launch, or action dispatch is involved.
pub fn watch(path: &Path, pid: u32, condition: &str) -> Result<Value> {
    ensure!(
        !condition.is_empty() && condition.len() <= 512 && action::valid_text(condition),
        "Choose a short phrase to watch."
    );
    let inbox = Inbox::open(None);
    let mut ctrl = Controller::open(path)?;
    let locked = choose(&mut ctrl, pid, "")?;
    let initial = observe(&mut ctrl, &locked)?;
    let changes = condition.eq_ignore_ascii_case("changes");
    send(json!({"event":"progress","paused":false,"text":"Watching the selected window."}))?;
    let mut matched = !changes && initial.shows(condition);
    while !matched {
        if inbox.poll(Duration::from_millis(1500))?.is_some() {
            return Ok(json!({"event":"cancelled","text":"Watch stopped."}));
        }
        let current = observe(&mut ctrl, &locked)?;
        matched = if changes {
            initial.text_changed(&current)
        } else {
            current.shows(condition)
        };
    }
    Ok(
        json!({"event":"result","text":if changes {"Window content changed."}else{"The phrase appeared."}}),
    )
}

pub fn run(path: &Path, pid: u32, goal: &str, options: Options) -> Result<Value> {
    ensure!(action::valid_text(goal), "Invalid or oversized goal.");
    let offline = options.provider == "offline";
    ensure!(
        !offline || !options.vision,
        "Offline commands do not require screen capture."
    );
    ensure!(
        offline || options.provider == "codex" || options.provider.starts_with("local:"),
        "Unknown planner."
    );
    let remaining = if offline {
        action::parse(goal)?
    } else {
        VecDeque::new()
    };
    let inbox = Inbox::open(Some(Duration::from_secs(1800)));
    let mut ctrl = Controller::open(path)?;
    let locked = choose(&mut ctrl, pid, "")?;
    let mut task = Task {
        ctrl,
        locked,
        inbox,
        options,
        goal: goal.to_owned(),
        remaining,
        history: vec![],
        steps: vec![],
        dispatched: 0,
        skipped: 0,
        last_unverified: None,
        readout: None,
    };
    task.run()
}

struct Task {
    ctrl: Controller,
    locked: Window,
    inbox: Inbox,
    options: Options,
    goal: String,
    remaining: VecDeque<Action>,
    history: Vec<String>,
    steps: Vec<String>,
    dispatched: usize,
    skipped: usize,
    last_unverified: Option<Action>,
    readout: Option<String>,
}

pub(super) fn nonce() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("Could not generate an approval token."))?;
    Ok(format!("{:032x}", u128::from_ne_bytes(bytes)))
}

impl Task {
    fn offline(&self) -> bool {
        self.options.provider == "offline"
    }

    fn progress(&self, text: &str, paused: bool) -> Result<()> {
        send(json!({"event":"progress","text":text,"steps":self.steps,"paused":paused}))
    }

    fn record(&mut self, line: String) {
        let short: String = line.chars().take(480).collect();
        self.history.push(short.clone());
        self.steps.push(short);
        self.remaining.pop_front();
    }

    fn stopped(&self) -> Value {
        json!({"event":"cancelled","text":format!("Stopped. {} actions dispatched. Check the target before trying again.",self.dispatched)})
    }

    fn finish(&self, summary: Option<&str>) -> Value {
        let mut text = format!(
            "{} actions dispatched · {} skipped",
            self.dispatched, self.skipped
        );
        if let Some(readout) = &self.readout {
            text.push_str(&format!("\n\n{readout}"))
        }
        if let Some(summary) = summary {
            text.push_str(&format!("\n\nPlanner report\n{summary}"))
        }
        json!({"event":"result","text":text,"steps":self.steps})
    }

    fn resume(&mut self, cmd: Command) -> Result<bool> {
        match cmd {
            Command::Resume { text } if text.trim().is_empty() => Ok(true),
            Command::Resume { text } => self.steer(Command::Replan { text }),
            Command::Cancel => Ok(false),
            _ => bail!("Expired decision. The task stopped without retrying."),
        }
    }

    fn steer(&mut self, cmd: Command) -> Result<bool> {
        if matches!(cmd, Command::Pause) {
            self.progress(
                "Paused. Resume within five minutes or change the remaining plan.",
                true,
            )?;
            let cmd = self.inbox.decision()?;
            return self.resume(cmd);
        } else if matches!(cmd, Command::Resume { .. }) {
            bail!("This task is not paused.");
        }
        match cmd {
            Command::Replan { text } => {
                ensure!(
                    !text.trim().is_empty() && action::valid_text(&text),
                    "Invalid update."
                );
                if self.offline() {
                    self.remaining = action::parse(&text)?;
                } else {
                    self.history
                        .push(format!("User updated the remaining goal: {text}"));
                }
                self.progress("Checking the window before continuing…", false)?;
                Ok(true)
            }
            Command::Cancel => Ok(false),
            _ => bail!("Expired decision. The task stopped without retrying."),
        }
    }

    fn propose(&mut self, view: &View) -> Result<Result<Action, Command>> {
        if let Some(step) = self.remaining.front() {
            return Ok(Ok(step.clone()));
        }
        ensure!(
            !crate::privacy::sensitive(&self.goal),
            "Privacy Shield blocked a sensitive task. Take over manually."
        );
        self.progress("Checking the window and planning the next step…", false)?;
        let context = view.context(&mut self.ctrl, self.options.allow_switch, &self.history)?;
        if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
            return Ok(Err(cmd));
        }
        let png = if self.options.vision {
            Some(view.capture(&mut self.ctrl)?)
        } else {
            None
        };
        self.inbox.during(|cancelled| {
            let reply = planner::plan(
                &self.options.provider,
                &self.goal,
                &context,
                png.as_deref(),
                cancelled,
            )?;
            let action: Action =
                serde_json::from_value(reply).context("Invalid proposal from planner.")?;
            action.validate()?;
            Ok(action)
        })
    }

    fn reply(&mut self, question: &str) -> Result<bool> {
        let token = nonce()?;
        send(json!({"event":"question","token":token,"text":question}))?;
        match self.inbox.decision()? {
            Command::Answer { token: reply, text } if reply == token => {
                ensure!(
                    action::valid_text(&text) && !text.trim().is_empty(),
                    "Invalid clarification."
                );
                self.history
                    .push(format!("Planner asked: {question}\nUser replied: {text}"));
                Ok(true)
            }
            other => self.steer(other),
        }
    }

    fn wait(&mut self, action: &Action) -> Result<bool> {
        let watching = action.kind == Kind::Watch;
        self.progress(&action.description(), false)?;
        let started = Instant::now();
        loop {
            if let Some(cmd) =
                self.inbox
                    .poll(Duration::from_millis(if watching { 350 } else { 750 }))?
            {
                return self.steer(cmd);
            }
            if !watching || observe(&mut self.ctrl, &self.locked)?.contains(&action.label) {
                break;
            }
            ensure!(
                started.elapsed() < Duration::from_secs(300),
                "The requested control did not appear within five minutes."
            );
        }
        self.record(if watching {
            format!("Found {:?}", action.label)
        } else {
            "Waited for the window to update".into()
        });
        Ok(true)
    }

    fn review(&mut self, view: View, mut action: Action) -> Result<bool> {
        use Kind::*;
        if action.kind == Launch {
            ensure!(
                self.offline() && self.options.allow_switch,
                "Enable app switching to open an application, folder or URL."
            );
        }
        let switching = action.kind == Focus;
        let target = if switching {
            ensure!(
                self.options.allow_switch,
                "Enable app switching before starting a task across apps."
            );
            let dest = choose(&mut self.ctrl, action.pid, &action.label)?;
            action.pid = dest.pid;
            action.label = dest.app_name.clone();
            dest
        } else {
            view.bind(&mut action)?;
            view.window.clone()
        };
        ensure!(
            self.offline() || self.last_unverified.as_ref() != Some(&action),
            "The previous effect could not be verified. Repeating that action was blocked."
        );
        let activate = matches!(
            action.kind,
            Key | Scroll | Click | DoubleClick | RightClick | Move | Drag
        );
        let description = action.description();
        let details = if activate {
            format!("Bring this window forward, then perform the action.\n{description}")
        } else {
            description.clone()
        };
        let token = nonce()?;
        let caption = if action.kind == Launch {
            "Open a destination on this Mac".to_string()
        } else {
            target.describe()
        };
        send(json!({"event":"approval","token":token,"text":caption,
            "actions":[{"name":if switching{"Switch apps"}else{"Review action"},"details":details}]}))?;
        match self.inbox.decision()? {
            Command::Approve { token: reply } if reply == token => {}
            Command::Deny { token: reply } if reply == token => {
                self.skipped += 1;
                self.record(format!("Skipped by the user · {description}"));
                if switching || action.kind == Launch {
                    // The rest of the plan depends on reaching this destination.
                    // Never reinterpret it in the previously selected app.
                    self.remaining.clear();
                    return Ok(false);
                }
                return Ok(true);
            }
            other => return self.steer(other),
        }

        let input = crate::takeover::InputStamp::now();
        self.progress("Rechecking the approved target…", false)?;
        let before = observe(&mut self.ctrl, &target)?;
        if switching {
            ensure!(
                target == before.window,
                "The destination changed. No action was sent."
            );
        } else {
            view.confirm(&before, &action)?;
        }
        if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
            return self.steer(cmd);
        }
        if input.check().is_err() {
            self.progress(
                "Manual input detected. Review the target again before resuming.",
                true,
            )?;
            let cmd = self.inbox.decision()?;
            return self.resume(cmd);
        }
        if let Some(launch) = &action.launch {
            let pid = launch.execute()?;
            self.dispatched += 1;
            self.record(format!("{description} · Open requested"));
            if !self.remaining.is_empty() {
                ensure!(
                    pid > 0,
                    "Opened the destination. Select its window before continuing."
                );
                // A launch completion can precede the first visible window.
                // Only repeat the lookup, never issue a second Open.
                let started = Instant::now();
                loop {
                    if let Ok(window) = choose(&mut self.ctrl, pid, "") {
                        self.locked = window;
                        break;
                    }
                    ensure!(
                        started.elapsed() < Duration::from_secs(5),
                        "Opened the application. Choose its visible window before continuing."
                    );
                    if self.inbox.poll(Duration::from_millis(150))?.is_some() {
                        return Ok(false);
                    }
                }
            }
            self.progress("Open requested.", false)?;
            return Ok(true);
        }
        let request = json!({"cmd":"act","input":input,"pid":target.pid,"window_id":target.window_id,"activate":activate,"action":action});
        let result = self
            .ctrl
            .request(request)
            .context("Action unconfirmed. Check the app. Flow will not retry.")?;
        ensure!(
            result["dispatched"] == true,
            "Action unconfirmed. Check the app. Flow will not retry."
        );
        self.dispatched += 1;
        let previous = self.locked.clone();
        self.locked = target;
        self.progress("Checking the effect…", false)?;
        let pending = self.inbox.poll(Duration::from_millis(170))?;
        if matches!(pending, Some(Command::Cancel)) {
            return Ok(false);
        }
        let after = observe(&mut self.ctrl, &self.locked).context(
            "Action sent, but the window can no longer be verified. Check the target before continuing.",
        )?;
        self.last_unverified = if before == after {
            Some(action.clone())
        } else {
            None
        };
        self.record(format!(
            "{description} · {}",
            before.effect(&after, &action)
        ));
        let mut event =
            json!({"event":"progress","paused":false,"text":"Step reviewed.","steps":self.steps});
        if undo::record(&previous, &before, &after, &action, &mut event).is_err() {
            event["text"] = json!("Action sent. Undo could not be saved.");
        }
        send(event)?;
        if let Some(cmd) = pending {
            return self.steer(cmd);
        }
        Ok(true)
    }

    fn run(&mut self) -> Result<Value> {
        self.progress("Checking access to the selected window…", false)?;
        for _ in 0..80 {
            if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
                if !self.steer(cmd)? {
                    return Ok(self.stopped());
                }
                continue;
            }
            if self.offline() && self.remaining.is_empty() {
                return Ok(self.finish(None));
            }
            ensure!(
                self.steps.len() < 32 && self.history.len() < 48,
                "Task step limit reached. Inspect the app before continuing."
            );
            let view = observe(&mut self.ctrl, &self.locked)?;
            if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
                if !self.steer(cmd)? {
                    return Ok(self.stopped());
                }
                continue;
            }
            let step = match self.propose(&view)? {
                Ok(action) => action,
                Err(cmd) => {
                    if !self.steer(cmd)? {
                        return Ok(self.stopped());
                    }
                    continue;
                }
            };
            if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
                if !self.steer(cmd)? {
                    return Ok(self.stopped());
                }
                continue;
            }
            let keep = match step.kind {
                Kind::Done => return Ok(self.finish(Some(&step.text))),
                Kind::Read => {
                    self.readout = Some(view.read());
                    self.record(step.description());
                    true
                }
                Kind::Watch | Kind::Wait => self.wait(&step)?,
                Kind::Question => self.reply(&step.text)?,
                _ => self.review(view, step)?,
            };
            if !keep {
                return Ok(self.stopped());
            }
        }
        bail!("Too many task transitions. Review the window before continuing.")
    }
}
