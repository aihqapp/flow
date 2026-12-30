//! Reviewed, task-scoped browser automation for public pages.
mod command;
#[cfg(feature = "computer-plans")]
mod lifecycle;
mod page;
mod pipe;
#[cfg(feature = "computer-plans")]
mod planned;
#[cfg(feature = "computer-plans")]
pub(crate) use planned::Planned;

use super::{
    planner,
    runtime::{
        inbox::{Command, Inbox},
        nonce,
    },
};
use crate::{desktop::send, takeover::InputStamp};
use anyhow::{Context, Result, bail, ensure};
use command::{Step, parse, propose};
use page::{Browser, Page};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub(crate) fn valid_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    url.is_ascii()
        && url.len() <= 4096
        && !url.contains(['\\', ' '])
        && matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.host().is_some_and(|h| !h.is_empty())
        && uri.authority().is_some_and(|a| {
            !a.as_str().contains(['@', '%'])
                && (!a.as_str().contains(':')
                    || a.as_str().ends_with(']')
                    || uri.port_u16().is_some())
        })
        && !url.split(['?', '&', '#']).skip(1).any(|part| {
            let Some((key, _)) = part.split_once('=') else {
                return false;
            };
            matches!(
                key.to_ascii_lowercase().as_str(),
                "password"
                    | "token"
                    | "access_token"
                    | "auth"
                    | "authorization"
                    | "api_key"
                    | "key"
                    | "secret"
                    | "session"
                    | "sessionid"
                    | "code"
                    | "signature"
            )
        })
        && !crate::privacy::blocked("Browser", "", url)
}

fn commands(text: &str) -> VecDeque<String> {
    let mut queue = VecDeque::new();
    for mut line in text.lines() {
        while let Some(i) = line.to_ascii_lowercase().find(" then ") {
            queue.push_back(line[..i].trim_end_matches(',').trim().into());
            line = &line[i + 6..];
        }
        if !line.trim().is_empty() {
            queue.push_back(line.trim().into())
        }
    }
    queue
}

struct Restore {
    expected: Page,
    operation: Value,
}

fn reverse(before: &Page, after: &Page, op: &Value) -> Option<Restore> {
    let mut operation = op.clone();
    match op["op"].as_str()? {
        "fill" if before.loader == after.loader => {
            let r = op["ref"].as_str()?;
            let old = &before.resolve(r).ok()?["value"];
            if after.resolve(r).ok()?["value"] != op["value"] || old == &op["value"] {
                return None;
            }
            operation["value"] = old.clone();
            operation["label"] = old.clone();
        }
        "scroll"
            if before.loader == after.loader && before.dom["scroll"] != after.dom["scroll"] =>
        {
            operation["y"] = before.dom["scroll"].clone()
        }
        "switch"
            if after.tabs[after.current]["id"] == op["id"] && before.current != after.current =>
        {
            operation["id"] = before.tabs[before.current]["id"].clone();
            operation["tab"] = json!(before.current + 1);
            operation["url"] = json!(before.url());
        }
        "history" | "open" if before.url() != after.url() => {
            let e = if after.back["url"] == before.url() {
                &after.back
            } else if after.forward["url"] == before.url() {
                &after.forward
            } else {
                return None;
            };
            operation = json!({"op":"history","url":before.url(),"id":e["id"]});
        }
        _ => return None,
    }
    Some(Restore {
        expected: after.clone(),
        operation,
    })
}

struct Session<'a> {
    browser: Browser,
    inbox: Inbox,
    provider: &'a str,
    goal: String,
    queue: VecDeque<String>,
    history: Vec<String>,
    steps: Vec<String>,
    output: String,
    undo: Vec<Restore>,
    redo: Vec<Restore>,
    uncertain: Option<Value>,
    done: bool,
}

pub fn run(goal: &str, provider: &str) -> Result<Value> {
    crate::providers::check_planner(provider, false)?;
    check_text(goal)?;
    send(json!({"event":"progress","text":"Opening a temporary browser…","paused":false}))?;
    let inbox = Inbox::open(Some(Duration::from_secs(1800)));
    let mut session = Session {
        browser: Browser::open()?,
        inbox,
        provider,
        goal: String::new(),
        queue: VecDeque::new(),
        history: vec![],
        steps: vec![],
        output: String::new(),
        undo: vec![],
        redo: vec![],
        uncertain: None,
        done: false,
    };
    session.replace(goal)?;
    session.run()
}

fn check_text(text: &str) -> Result<()> {
    ensure!(
        !text.trim().is_empty() && text.len() <= 8192 && !crate::privacy::sensitive(text),
        "Invalid or sensitive browser request."
    );
    Ok(())
}

impl Session<'_> {
    fn replace(&mut self, text: &str) -> Result<()> {
        check_text(text)?;
        self.goal = text.trim().to_owned();
        self.done = false;
        self.output.clear();
        self.queue.clear();
        self.history.clear();
        if self.provider == "offline"
            || matches!(
                self.goal.to_ascii_lowercase().as_str(),
                "undo" | "undo last" | "redo"
            )
        {
            self.queue = commands(text);
        }
        Ok(())
    }

    fn progress(&self, text: &str, paused: bool) -> Result<()> {
        send(json!({"event":"progress","text":text,"steps":self.steps,"paused":paused}))
    }

    fn record(&mut self, line: String) {
        self.steps.push(line.chars().take(480).collect());
        self.history.push(line);
        if self.queue.pop_front().is_some() && self.queue.is_empty() {
            self.done = true
        }
    }

    fn steer(&mut self, cmd: Command) -> Result<bool> {
        match cmd {
            Command::Cancel => return Ok(false),
            Command::Pause => {
                self.progress("Paused. Check the temporary browser before resuming.", true)?;
                match self.inbox.decision()? {
                    Command::Resume { text } => {
                        if !text.trim().is_empty() {
                            self.replace(&text)?
                        }
                    }
                    Command::Cancel => return Ok(false),
                    _ => bail!("Expired browser decision."),
                }
            }
            Command::Replan { text } => self.replace(&text)?,
            _ => bail!("Expired browser approval. No retry."),
        }
        self.progress("Checking the browser…", false)?;
        Ok(true)
    }

    fn question(&mut self, text: &str, followup: bool) -> Result<Option<Value>> {
        let token = nonce()?;
        send(json!({"event":"question","text":text,"token":token,"steps":self.steps}))?;
        match self.inbox.decision()? {
            Command::Answer {
                token: reply,
                text: answer,
            } if reply == token => {
                if answer.trim().eq_ignore_ascii_case("finish") {
                    return Ok(Some(
                        json!({"event":"result","text":format!("Temporary browser closed.\n{}",self.output),"steps":self.steps}),
                    ));
                }
                check_text(&answer)?;
                if followup {
                    self.replace(&answer)?
                } else {
                    self.history
                        .push(format!("Question: {text}\nUser: {answer}"))
                }
            }
            cmd => {
                if !self.steer(cmd)? {
                    return Ok(Some(self.stop()));
                }
            }
        }
        Ok(None)
    }

    fn stop(&self) -> Value {
        json!({"event":"cancelled","text":"Browser stopped. Website actions may persist.","steps":self.steps})
    }

    fn next(&self, page: &Page) -> Result<Result<Step, Command>> {
        if let Some(cmd) = self.queue.front() {
            return Ok(Ok(parse(page, cmd)?));
        }
        self.progress("Planning from the temporary browser…", false)?;
        // Form values are for local verification and undo. The planner can
        // use control labels and a filled flag without receiving their contents.
        let mut outline = page.controls().to_vec();
        for control in &mut outline {
            let filled = control["value"] != "";
            control.as_object_mut().unwrap().remove("value");
            control["filled"] = json!(filled);
            for key in ["href", "form"] {
                if !control[key].as_str().is_some_and(valid_url) {
                    control[key] = Value::Null;
                }
            }
        }
        let context = json!({
            "browser":true, "commands":command::COMMANDS, "tabs":page.tab_list(),
            "text":page.dom["text"], "truncated":page.dom["truncated"],
            "outline":outline, "history":self.history, "scroll":page.dom["scroll"]
        });
        let (provider, goal) = (self.provider, &self.goal);
        self.inbox.during(|cancelled| {
            let reply = planner::plan(provider, goal, &context, None, cancelled)?;
            propose(page, &reply)
        })
    }

    fn review(&mut self, page: Page, op: Value, restore: Option<bool>) -> Result<bool> {
        ensure!(
            page.dom["visible"] == true || op["op"] == "switch",
            "Selected tab is hidden. Switch tabs first."
        );
        ensure!(
            self.provider == "offline" || self.uncertain.as_ref() != Some(&op),
            "Repeated unverified action blocked."
        );
        let name = match restore {
            Some(true) => "Redo",
            Some(false) => "Undo last",
            None => "Browser action",
        };
        let details = describe(&op);
        let token = nonce()?;
        send(
            json!({"event":"approval","text":page.caption(),"token":token,"actions":[{"name":name,"details":details}]}),
        )?;
        match self.inbox.decision()? {
            Command::Approve { token: reply } if reply == token => {}
            Command::Deny { token: reply } if reply == token => {
                self.record("Skipped. Remaining browser steps discarded.".into());
                self.done = true;
                return Ok(true);
            }
            cmd => return self.steer(cmd),
        }
        let stamp = InputStamp::now();
        self.progress("Rechecking the tab and page…", false)?;
        ensure!(
            page == self.browser.observe()?,
            "Browser target changed after review. No action sent."
        );
        if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
            return self.steer(cmd);
        }
        if stamp.check().is_err() {
            return self.steer(Command::Pause);
        }
        self.browser
            .perform(&page, &op)
            .context("Browser action unconfirmed. No retry.")?;
        let pending = self.inbox.poll(Duration::from_millis(300))?;
        if matches!(pending, Some(Command::Cancel)) {
            return Ok(false);
        }
        let after = self
            .browser
            .observe()
            .context("Browser action sent. Could not verify the resulting page.")?;
        let inverse = reverse(&page, &after, &op);
        let effect = if inverse.is_some() {
            "Verified change"
        } else if page != after {
            "Page changed"
        } else {
            "Effect unverified"
        };
        self.uncertain = (page == after).then(|| op.clone());
        match restore {
            Some(true) => {
                self.redo.pop();
            }
            Some(false) => {
                self.undo.pop();
            }
            None => self.redo.clear(),
        }
        if let Some(change) = inverse {
            if restore == Some(false) {
                self.redo.push(change)
            } else {
                self.undo.push(change)
            }
        } else {
            self.undo.clear();
            self.redo.clear();
        }
        self.record(format!(
            "{name} · {} · {effect}",
            op["op"].as_str().unwrap()
        ));
        self.progress(effect, false)?;
        if let Some(cmd) = pending {
            return self.steer(cmd);
        }
        Ok(true)
    }

    fn wait(&mut self, phrase: &str) -> Result<bool> {
        self.progress("Waiting for browser content…", false)?;
        let start = Instant::now();
        loop {
            if let Some(cmd) = self
                .inbox
                .poll(Duration::from_millis(if phrase.is_empty() {
                    750
                } else {
                    300
                }))?
            {
                return self.steer(cmd);
            }
            if phrase.is_empty()
                || self.browser.observe()?.dom["text"]
                    .as_str()
                    .unwrap()
                    .to_lowercase()
                    .contains(&phrase.to_lowercase())
            {
                self.record(if phrase.is_empty() {
                    "Waited for page".into()
                } else {
                    "Found requested text".into()
                });
                return Ok(true);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(300),
                "Browser wait timed out."
            );
        }
    }

    fn run(&mut self) -> Result<Value> {
        for _ in 0..120 {
            if let Some(cmd) = self.inbox.poll(Duration::ZERO)? {
                if !self.steer(cmd)? {
                    return Ok(self.stop());
                }
                continue;
            }
            if self.done {
                self.progress("Ready for another browser command.", false)?;
                let text = format!(
                    "Browser session · Give another instruction or answer Finish to close all temporary tabs.\n\n{}",
                    self.output
                );
                if let Some(event) = self.question(&text, true)? {
                    return Ok(event);
                }
                continue;
            }
            ensure!(
                self.steps.len() < 32 && self.history.len() < 48,
                "Browser step limit reached."
            );
            let page = self.browser.observe()?;
            let proposal = match self.next(&page) {
                Ok(proposal) => proposal,
                Err(error) if self.provider == "offline" => {
                    // A mistyped label should not cost the whole tab session.
                    self.output = format!("{error} Remaining commands discarded.");
                    self.queue.clear();
                    self.done = true;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let step = match proposal {
                Ok(step) => step,
                Err(cmd) => {
                    if !self.steer(cmd)? {
                        return Ok(self.stop());
                    }
                    continue;
                }
            };
            let keep = match step {
                Step::Read(text) => {
                    let result = format!(
                        "{}\n{}\n",
                        page.caption(),
                        if text.is_empty() {
                            "No content."
                        } else {
                            &text
                        }
                    );
                    self.output.push_str(&result);
                    ensure!(
                        self.output.len() <= 300_000,
                        "Too much browser output. Read fewer pages."
                    );
                    self.history.push(result.chars().take(8192).collect());
                    self.record("Read browser content".into());
                    true
                }
                Step::Change(action) => self.review(page, action, None)?,
                Step::Undo(redo) => {
                    let stack = if redo { &self.redo } else { &self.undo };
                    if let Some(change) = stack.last().filter(|c| c.expected == page) {
                        self.review(page, change.operation.clone(), Some(redo))?
                    } else {
                        self.output = "No matching reversible action in this browser state.".into();
                        self.done = true;
                        true
                    }
                }
                Step::Done(text) => {
                    self.output = format!("Planner report\n{text}");
                    self.done = true;
                    true
                }
                Step::Wait(phrase) => self.wait(&phrase)?,
                Step::Ask(text) => {
                    if let Some(event) =
                        self.question(&format!("Planner question\n{text}"), false)?
                    {
                        return Ok(event);
                    }
                    true
                }
            };
            if !keep {
                return Ok(self.stop());
            }
        }
        bail!("Browser transition limit reached.")
    }
}

fn describe(op: &Value) -> String {
    match op["op"].as_str().unwrap() {
        "open" => format!("Open {}", op["url"]),
        "history" => format!("Return to {}", op["url"]),
        "new" => format!("Open a new tab at {}", op["url"]),
        "close" => "Close this tab".into(),
        "reload" => "Reload this page".into(),
        "switch" => format!("Switch to tab {} · {}", op["tab"], op["url"]),
        "scroll" => format!("Scroll to {} px", op["y"]),
        "fill" => format!(
            "Set {} {} to {} (value {})",
            op["ref"], op["name"], op["label"], op["value"]
        ),
        _ => format!(
            "{} {} {} · {}",
            if op["op"] == "submit" {
                "Submit form from"
            } else {
                "Click"
            },
            op["ref"],
            op["name"],
            op["url"]
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Page {
        Page {
            current: 0,
            context: 1,
            loader: "a".into(),
            tabs: vec![json!({"id":"x","url":"about:blank"})],
            back: Value::Null,
            forward: Value::Null,
            dom: json!({"url":"about:blank","scroll":0,"outline":[
                {"ref":"#1","name":"City","editable":true,"enabled":true,"value":"Lima","options":[]},
                {"ref":"#2","name":"Go","enabled":true,"href":"javascript:alert(1)"},
                {"ref":"#3","name":"Go","enabled":true,"href":"https://example.org"},
                {"ref":"#4","name":"Disabled","enabled":false},
            ]}),
        }
    }

    #[test]
    fn rejects_unsafe_and_ambiguous_browser_commands() {
        let page = page();
        for command in [
            "open file:///tmp/file",
            "open https://user@invalid.example",
            "open javascript:void(0)",
            "open https://example.org/login",
            "open https://example.org/?access_token=test",
            "open http://example.org:99999",
            "click #2",
            "click Go",
            "click Disabled",
            "click #0",
            "fill with City",
            "fill  with City",
            "select City with Paris",
            "switch tab 2",
            "switch tab 0",
            "switch tab something 1",
            "close tab",
            "back",
            "fill City with value\nclick Go",
            "open https://example.org\\@evil.org",
        ] {
            assert!(parse(&page, command).is_err(), "{command}");
        }
        assert!(parse(&page, "click #3").is_ok());
        for goal in ["Open example.org", "https://example.org"] {
            let Step::Change(op) = parse(&page, goal).unwrap() else {
                panic!()
            };
            assert_eq!(op["url"], "https://example.org");
        }
        assert!(propose(&page, &json!({"kind":"key","text":"cmd+v"})).is_err());
        assert!(propose(&page, &json!({"kind":"browser","text":"read selection"})).is_err());
        assert!(
            propose(
                &page,
                &json!({"kind":"browser","text":"Click #3 then click Go"})
            )
            .is_err()
        );
    }

    #[test]
    fn inverse_requires_a_verified_field_and_document() {
        let before = page();
        let Step::Change(op) = parse(&before, "fill City with Rome").unwrap() else {
            panic!()
        };
        assert!(reverse(&before, &before, &op).is_none());
        let mut after = before.clone();
        after.dom["outline"][0]["value"] = json!("Rome");
        let undo = reverse(&before, &after, &op).unwrap();
        assert_eq!(undo.operation["value"], "Lima");
        after.loader = "another".into();
        assert!(reverse(&before, &after, &op).is_none());
        assert!(undo.expected != after);
    }
}
