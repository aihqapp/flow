//! Parse the full command before opening a controller. Resolve each button
//! only when its turn arrives, since earlier presses can reveal controls.
use super::{Controller, Target, Window, inspect, label};
use anyhow::{Context, Result, ensure};
use std::path::Path;

const MAX_STEPS: usize = 12;

fn parse(text: &str, completed: usize) -> Result<Vec<String>> {
    ensure!(text.len() <= 4096, "Button command too long.");
    let text = text.trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    let mut names = Vec::new();
    // Only split "and" before another action. A button can be called Save and Close.
    let text = text.replace(". ", ";").replace(".\n", ";");
    for clause in text.split([',', ';', '\n']) {
        let mut words = clause.split_whitespace().peekable();
        if !names.is_empty() {
            words.next_if(|w| w.eq_ignore_ascii_case("and"));
            words.next_if(|w| w.eq_ignore_ascii_case("then"));
        }
        let mut action = Vec::new();
        while let Some(word) = words.next() {
            if word.eq_ignore_ascii_case("then") {
                append(&mut names, &action, completed)?;
                action.clear();
            } else if word.eq_ignore_ascii_case("and")
                && words.peek().is_some_and(|w| {
                    matches!(w.to_ascii_lowercase().as_str(), "then" | "press" | "click")
                })
            {
                words.next_if(|w| w.eq_ignore_ascii_case("then"));
                append(&mut names, &action, completed)?;
                action.clear();
            } else {
                action.push(word);
            }
        }
        append(&mut names, &action, completed)?;
    }
    Ok(names)
}

fn append(names: &mut Vec<String>, action: &[&str], completed: usize) -> Result<()> {
    let (action, count) = match action {
        [rest @ .., last] if last.eq_ignore_ascii_case("twice") => (rest, 2),
        [rest @ .., last] if last.eq_ignore_ascii_case("once") => (rest, 1),
        [rest @ .., number, last] if last.eq_ignore_ascii_case("times") => {
            let count = match number.to_ascii_lowercase().as_str() {
                "two" => 2,
                "three" => 3,
                "four" => 4,
                "five" => 5,
                "six" => 6,
                "seven" => 7,
                "eight" => 8,
                "nine" => 9,
                "ten" => 10,
                "eleven" => 11,
                "twelve" => 12,
                _ => number.parse().context("Invalid button press count.")?,
            };
            (rest, count)
        }
        _ => (action, 1),
    };
    ensure!(
        (1..=MAX_STEPS - completed - names.len()).contains(&count),
        "Use between 1 and {MAX_STEPS} presses per task."
    );
    let command = action.join(" ");
    let name = label(&command)?;
    names.extend(std::iter::repeat_n(name.to_owned(), count));
    Ok(())
}

pub struct Plan {
    controller: Controller,
    pid: u32,
    anchor: Option<(Window, String)>,
    names: Vec<String>,
    completed: usize,
}

// Dropping a review revokes it. While it exists the plan cannot be changed.
pub struct Review<'a> {
    plan: &'a mut Plan,
    target: Target,
}

impl Plan {
    pub fn new(controller: &Path, pid: u32, text: &str) -> Result<Self> {
        ensure!(pid > 0 && pid <= i32::MAX as u32, "Invalid PID.");
        let names = parse(text, 0)?;
        Ok(Self {
            controller: Controller::open(controller)?,
            pid,
            anchor: None,
            names,
            completed: 0,
        })
    }

    pub fn replan(&mut self, text: &str) -> Result<()> {
        let remaining = parse(text, self.completed)?;
        self.names.truncate(self.completed);
        self.names.extend(remaining);
        Ok(())
    }

    pub fn steps(&self) -> Vec<String> {
        self.names
            .iter()
            .map(|name| format!("Press {name}"))
            .collect()
    }

    pub fn completed(&self) -> usize {
        self.completed
    }

    pub fn review(&mut self) -> Result<Review<'_>> {
        let name = self.names.get(self.completed).context("No pending step.")?;
        let target = inspect(&mut self.controller, self.pid, name)?;
        if let Some((window, title)) = &self.anchor {
            ensure!(
                *window == target.window && *title == target.ax_title,
                "Window changed. Start a new task."
            );
        } else {
            self.anchor = Some((target.window.clone(), target.ax_title.clone()));
        }
        Ok(Review { plan: self, target })
    }
}

impl Review<'_> {
    pub fn preview(&self) -> String {
        self.target.preview()
    }

    pub fn approve(self) -> Result<()> {
        self.target.press(&mut self.plan.controller)?;
        self.plan.completed += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_speech_without_splitting_multiword_names() -> Result<()> {
        assert_eq!(
            parse(
                "Press Save and Close. Then click the blue button three times.",
                0
            )?,
            ["Save and Close", "blue", "blue", "blue"]
        );
        assert_eq!(
            parse("click 3.5; PRESS Green once\nClick Blue twice", 0)?,
            ["3.5", "Green", "Blue", "Blue"]
        );
        Ok(())
    }

    #[test]
    fn replacements_share_the_original_action_limit() -> Result<()> {
        assert_eq!(parse("Press Blue 12 times", 0)?.len(), MAX_STEPS);
        assert!(parse("Press Blue twelve times", 1).is_err());
        assert!(parse("Click Blue twice", MAX_STEPS - 1).is_err());
        assert!(parse("Press Green 18446744073709551615 times", 0).is_err());
        Ok(())
    }
}
