//! The simulated target is the default. Native operation requires an explicit helper and PID.

pub mod browser;
#[cfg(feature = "computer-plans")]
pub(crate) mod byok;
pub(crate) mod history;
pub mod listen;
pub mod native;
#[cfg(feature = "computer-plans")]
pub(crate) mod plan;
pub(crate) use runtime::undo;
pub mod planner;
pub mod runtime;

use anyhow::{Context, Result, ensure};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: u64,
    button: u64,
}

struct SimulatedDesktop {
    active: Target,
    clicks: usize,
}

impl SimulatedDesktop {
    fn click(&mut self, expected: Target) -> Result<String> {
        ensure!(
            self.active == expected,
            "The simulated target changed. Start a new task."
        );
        self.clicks += 1;
        Ok(format!(
            "Simulation complete. Blue button click count in window {} is {}.",
            self.active.window, self.clicks
        ))
    }
}

/// Each task owns its request. There is no shared "latest" task that a
/// delayed approval could accidentally execute.
pub struct Task {
    desktop: SimulatedDesktop,
    pending: Option<Target>,
}

impl Task {
    pub fn propose(text: &str) -> Result<Self> {
        let command = text.trim();
        let command = command.strip_suffix('.').unwrap_or(command);
        ensure!(
            command.eq_ignore_ascii_case("click the blue button"),
            "The simulation only supports “click the blue button”."
        );
        let desktop = SimulatedDesktop {
            active: Target {
                window: 1,
                button: 1,
            },
            clicks: 0,
        };
        Ok(Self {
            pending: Some(desktop.active),
            desktop,
        })
    }
}

impl Reviewed for Task {
    fn preview(&self) -> String {
        match self.pending {
            Some(target) => format!(
                "Simulation only. Click the blue button (#{}) once in window {}?",
                target.button, target.window
            ),
            None => "No simulated action pending.".into(),
        }
    }

    /// Call only on explicit consent. Even a failed target check consumes
    /// this approval so a retry must start with a new proposal.
    fn approve(&mut self) -> Result<String> {
        let target = self
            .pending
            .take()
            .context("No simulated action pending.")?;
        self.desktop.click(target)
    }

    /// Denial and cancellation both revoke the pending action.
    fn stop(&mut self) {
        self.pending = None;
    }
}

/// A proposal can be approved once or discarded. The caller chooses
/// the executor before preview, with no fallback to another target.
pub trait Reviewed {
    fn preview(&self) -> String;
    fn approve(&mut self) -> Result<String>;
    fn stop(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposal() -> Task {
        Task::propose(" Click the blue button.\n").unwrap()
    }

    #[test]
    fn requires_the_entire_command() {
        for text in [
            "",
            "click",
            "don't click the blue button",
            "click the blue button twice",
            "click the red button",
        ] {
            assert!(Task::propose(text).is_err());
        }
    }

    #[test]
    fn preview_has_no_effect_and_approval_is_single_use() {
        let mut task = proposal();
        assert!(task.preview().contains("blue button"));
        assert_eq!(task.desktop.clicks, 0);
        assert!(
            task.approve()
                .unwrap()
                .contains("click count in window 1 is 1")
        );
        assert!(task.approve().is_err());
        assert_eq!(task.desktop.clicks, 1);
    }

    #[test]
    fn denial_revokes_approval() {
        let mut task = proposal();
        task.stop();
        assert!(task.approve().is_err());
        assert_eq!(task.desktop.clicks, 0);
    }

    #[test]
    fn late_approval_after_stop_cannot_execute_a_new_request() {
        let mut cancelled = proposal();
        cancelled.stop();
        let mut next = proposal();
        cancelled.stop();
        assert!(cancelled.approve().is_err());
        assert_eq!(cancelled.desktop.clicks, 0);
        assert_eq!(next.desktop.clicks, 0);
        next.approve().unwrap();
        assert_eq!(next.desktop.clicks, 1);
    }

    #[test]
    fn replacing_the_window_or_button_invalidates_the_proposal() {
        for replacement in [
            Target {
                window: 2,
                button: 1,
            },
            Target {
                window: 1,
                button: 2,
            },
        ] {
            let mut task = proposal();
            let original = task.desktop.active;
            task.desktop.active = replacement;
            assert!(task.approve().is_err());
            task.desktop.active = original;
            assert!(task.approve().is_err());
            assert_eq!(task.desktop.clicks, 0);
        }
    }
}
