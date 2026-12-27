//! The two planners share a closed set of actions. Only the session can dispatch.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Press,
    SetValue,
    Type,
    Key,
    Scroll,
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Move,
    Focus,
    Wait,
    Question,
    Done,
    Read,
    Watch,
    #[serde(skip)]
    Launch,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Action {
    pub kind: Kind,
    #[serde(default)]
    pub text: String,
    #[serde(default, rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub x2: i32,
    #[serde(default)]
    pub y2: i32,
    #[serde(default)]
    pub pid: u32,
    #[serde(skip)]
    pub label: String,
    #[serde(skip)]
    pub launch: Option<super::launch::Launch>,
}

impl Action {
    pub(super) fn new(kind: Kind) -> Self {
        Self {
            kind,
            text: String::new(),
            reference: String::new(),
            x: 0,
            y: 0,
            x2: 0,
            y2: 0,
            pid: 0,
            label: String::new(),
            launch: None,
        }
    }

    pub fn description(&self) -> String {
        match self.kind {
            Kind::Press => format!("Press {:?} ({})", self.label, self.reference),
            Kind::SetValue => format!(
                "Set {:?} ({}) to {:?}",
                self.label, self.reference, self.text
            ),
            Kind::Key => format!("Press key combination {:?}", self.text),
            Kind::Type => format!("Type {:?}", self.text),
            Kind::Focus => format!("Switch to {:?} (PID {})", self.label, self.pid),
            Kind::Scroll => format!(
                "Scroll horizontally by {}, vertically by {}",
                self.x, self.y
            ),
            Kind::Click | Kind::DoubleClick | Kind::RightClick | Kind::Move | Kind::Drag => {
                let verb = match self.kind {
                    Kind::DoubleClick => "Double-click",
                    Kind::RightClick => "Right-click",
                    Kind::Move => "Move pointer",
                    Kind::Drag => "Drag",
                    _ => "Click",
                };
                let mut desc = format!("{verb} at ({}, {})", self.x, self.y);
                if self.kind == Kind::Drag {
                    desc.push_str(&format!(" to ({}, {})", self.x2, self.y2));
                }
                desc.push_str(" relative to the window’s top left");
                desc
            }
            Kind::Wait => "Wait briefly".to_owned(),
            Kind::Watch => format!("Watch for {:?}", self.label),
            Kind::Launch => self
                .launch
                .as_ref()
                .map_or_else(String::new, |launch| launch.description()),
            Kind::Read => "Read the selected window".to_owned(),
            Kind::Question | Kind::Done => self.text.clone(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        use Kind::*;
        ensure!(
            valid_text(&self.text) && valid_text(&self.label) && self.reference.len() <= 48,
            "Invalid action arguments."
        );
        match self.kind {
            Type | SetValue | Question | Done => {
                ensure!(!self.text.trim().is_empty(), "Empty action text.")
            }
            Key => ensure!(
                crate::shortcut::key(&self.text).is_ok(),
                "Invalid key combination."
            ),
            Scroll => ensure!(
                crate::shortcut::valid_scroll(self.x, self.y),
                "Scroll outside supported range."
            ),
            Press => ensure!(
                !self.label.is_empty() || !self.reference.is_empty(),
                "No control selected."
            ),
            Focus => ensure!(
                self.pid > 0 || !self.label.is_empty(),
                "Choose a running app."
            ),
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn valid_text(text: &str) -> bool {
    text.len() <= 8192
        && text.chars().all(|c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}

fn key_name(name: &str) -> Option<String> {
    let lower = name.trim().to_ascii_lowercase();
    let simple = matches!(
        lower.as_str(),
        "enter"
            | "return"
            | "tab"
            | "escape"
            | "space"
            | "delete"
            | "backspace"
            | "left"
            | "right"
            | "up"
            | "down"
            | "home"
            | "end"
            | "page up"
            | "page down"
    );
    if simple {
        return Some(lower.replace(' ', ""));
    }
    if ![
        "cmd", "command", "option", "alt", "shift", "ctrl", "control",
    ]
    .iter()
    .any(|k| lower.starts_with(&format!("{k}+")) || lower.starts_with(&format!("{k} ")))
    {
        return None;
    }
    Some(
        lower
            .replace("command", "cmd")
            .replace("control", "ctrl")
            .replace("option", "alt")
            .replace(" + ", "+")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("+"),
    )
}

fn clean_name(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("the ") && lower.ends_with(" button") && name.len() > 11 {
        name[4..name.len() - 7].trim()
    } else {
        name
    }
}

fn number(word: &str) -> Option<usize> {
    [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ]
    .iter()
    .position(|n| word == *n)
    .or_else(|| word.parse().ok())
}

fn clause(s: &str) -> Result<(Action, usize)> {
    use Kind::*;
    let original = s.trim();
    let s = original.trim_end_matches('.').trim();
    let lower = s.to_ascii_lowercase();
    if let Some(launch) = super::launch::Launch::parse(if lower.starts_with("open http") {
        original
    } else {
        s
    })? {
        let mut a = Action::new(Launch);
        a.launch = Some(launch);
        return Ok((a, 1));
    }
    let mut count = 1;
    for (verb, kind) in [
        ("double click at ", DoubleClick),
        ("double-click at ", DoubleClick),
        ("click at ", Click),
        ("right click at ", RightClick),
        ("right-click at ", RightClick),
        ("move to ", Move),
        ("drag from ", Drag),
    ] {
        if let Some(points) = lower.strip_prefix(verb) {
            let mut action = Action::new(kind);
            let values = points
                .replace(',', " ")
                .replace(" to ", " ")
                .split_whitespace()
                .map(str::parse::<i32>)
                .collect::<Result<Vec<_>, _>>()
                .context("Use window-relative coordinates.")?;
            ensure!(
                values.len() == if kind == Drag { 4 } else { 2 },
                "Incomplete coordinates."
            );
            action.x = values[0];
            action.y = values[1];
            if kind == Drag {
                action.x2 = values[2];
                action.y2 = values[3];
            }
            return Ok((action, 1));
        }
    }
    let action = if lower.starts_with("type ") || lower.starts_with("write ") {
        let mut a = Action::new(Type);
        a.text = original.split_once(' ').unwrap().1.trim().to_owned();
        a
    } else if lower == "undo" || lower == "redo" {
        let mut a = Action::new(Key);
        a.text = if lower == "undo" {
            "cmd+z"
        } else {
            "cmd+shift+z"
        }
        .into();
        a
    } else if lower.starts_with("set ") {
        let at = lower
            .find(" to ")
            .filter(|at| *at > 4)
            .context("Say Set field name to value.")?;
        let mut a = Action::new(SetValue);
        a.label = s[4..at].trim().to_owned();
        a.text = original[at + 4..].trim().to_owned();
        ensure!(!a.label.is_empty(), "Name the field.");
        a
    } else if let Some(direction) = lower.strip_prefix("scroll ") {
        let mut a = Action::new(Scroll);
        (a.x, a.y) = match direction {
            "up" => (0, 5),
            "down" => (0, -5),
            "left" => (5, 0),
            "right" => (-5, 0),
            _ => bail!("Say scroll up, down, left or right."),
        };
        a
    } else if lower == "wait" {
        Action::new(Wait)
    } else if lower.starts_with("wait for ") || lower.starts_with("watch for ") {
        let mut a = Action::new(Watch);
        a.label = clean_name(s.splitn(3, ' ').nth(2).unwrap().trim()).to_owned();
        a
    } else if matches!(
        lower.as_str(),
        "read"
            | "read window"
            | "read the window"
            | "read screen"
            | "show numbers"
            | "show controls"
    ) {
        Action::new(Read)
    } else if lower.starts_with("focus ")
        || lower.starts_with("switch to ")
        || lower.starts_with("activate ")
    {
        let mut a = Action::new(Focus);
        let start = if lower.starts_with("switch to ") {
            10
        } else {
            lower.find(' ').unwrap() + 1
        };
        a.label = s[start..].trim().to_owned();
        a
    } else if lower.starts_with("click ")
        || lower.starts_with("press ")
        || lower.starts_with("tap ")
        || lower.starts_with("key ")
    {
        let (verb, rest) = s.split_once(' ').unwrap();
        let mut rest = rest.trim();
        let mut a = Action::new(Press);
        let lower = rest.to_ascii_lowercase();
        if lower.ends_with(" twice") {
            count = 2;
            rest = rest[..rest.len() - 6].trim()
        } else if lower.ends_with(" once") {
            rest = rest[..rest.len() - 5].trim()
        } else if let Some(prefix) = lower.strip_suffix(" times") {
            let (name, n) = prefix.rsplit_once(' ').context("Missing repeat count.")?;
            count = number(n).context("Invalid repeat count.")?;
            rest = rest[..name.len()].trim()
        }
        if verb.eq_ignore_ascii_case("key")
            || (verb.eq_ignore_ascii_case("press") && key_name(rest).is_some())
        {
            a.kind = Key;
            a.text = key_name(rest).unwrap_or_else(|| rest.to_ascii_lowercase());
        } else if rest.to_ascii_lowercase().starts_with("control ") {
            let value = rest[8..].trim();
            let (id, label) = value.split_once(' ').unwrap_or((value, ""));
            a.reference = if id.bytes().all(|b| b.is_ascii_digit()) {
                format!("c{id}")
            } else {
                id.to_owned()
            };
            a.label = label.to_owned();
        } else {
            a.label = clean_name(rest).to_owned()
        }
        a
    } else {
        bail!(
            "Offline commands include Click, Press, Type, Set, Scroll, Wait for, Focus and Read window. Use a model for an open-ended goal."
        )
    };
    action.validate()?;
    Ok((action, count))
}

pub(super) fn parse(text: &str) -> Result<VecDeque<Action>> {
    ensure!(
        valid_text(text),
        "Task too long or contains unsafe control characters."
    );
    let mut actions = VecDeque::new();
    let lower = text.to_ascii_lowercase();
    let mut start = 0;
    while start < text.len() {
        let rest = &lower[start..];
        let split = [
            " and then ",
            ", then ",
            ". then ",
            " then ",
            "; ",
            "\n",
            " and click ",
            " and press ",
        ]
        .iter()
        .filter_map(|delim| rest.find(delim).map(|pos| (pos, *delim)))
        .min_by_key(|p| p.0);
        let (end, next) = match split {
            Some((i, d)) => (
                start + i,
                start
                    + i
                    + if d.starts_with(" and ") && d != " and then " {
                        5
                    } else {
                        d.len()
                    },
            ),
            None => (text.len(), text.len()),
        };
        let (action, n) = clause(&text[start..end])?;
        ensure!(
            (1..=32 - actions.len()).contains(&n),
            "A task supports up to 32 steps."
        );
        actions.extend(std::iter::repeat_n(action, n));
        start = next;
    }
    ensure!(!actions.is_empty(), "Enter a task.");
    Ok(actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_shortcuts_before_offline_review() {
        assert!(parse("Press command shift z, then Key option+return").is_ok());
        for goal in [
            "Press cmd+command+x",
            "Key ctrl+control+w",
            "Key cmd+unknown",
        ] {
            assert!(parse(goal).is_err(), "{goal}");
        }
    }
}
