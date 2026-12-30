//! Reviewed Accessibility presses through an external controller.
pub(super) mod controller;
#[cfg(feature = "computer-plans")]
mod interrupt;
mod plan;
#[cfg(feature = "computer-plans")]
mod planned;
pub use plan::Plan;
#[cfg(feature = "computer-plans")]
pub(crate) use planned::Planned;
#[cfg(test)]
mod tests;

use super::Reviewed;
use anyhow::{Context, Result, ensure};
use controller::Controller;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

const MAX_NODES: usize = 150;

pub fn check(controller: &Path) -> Result<()> {
    Controller::open(controller).map(drop)
}

fn label(text: &str) -> Result<&str> {
    let command = text.trim();
    let command = command.strip_suffix('.').unwrap_or(command);
    let (verb, name) = command
        .split_once(' ')
        .context("Specify a button to press.")?;
    ensure!(
        verb.eq_ignore_ascii_case("click") || verb.eq_ignore_ascii_case("press"),
        "Use Click or Press followed by the button name."
    );
    let name = name.trim();
    ensure!(
        name.len() <= 128 && name.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
        "Use a short ASCII button name."
    );
    let lower = name.to_ascii_lowercase();
    let name = if lower.starts_with("the ") && lower.ends_with(" button") && name.len() > 11 {
        name[4..name.len() - 7].trim()
    } else {
        name
    };
    ensure!(!name.is_empty(), "Specify a button name.");
    Ok(name)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct Window {
    pub pid: u32,
    pub window_id: u32,
    pub app_name: String,
    pub bundle_id: String,
    #[serde(default)]
    pub launched: u64,
    pub title: String,
    pub bounds: Bounds,
}

#[derive(Deserialize, PartialEq)]
struct Button {
    #[serde(rename = "ref")]
    reference: String,
    #[serde(default)]
    identity: String,
    name: String,
    enabled: bool,
    bounds: Bounds,
}

#[derive(PartialEq)]
struct Target {
    window: Window,
    ax_title: String,
    button: Button,
}

fn window(controller: &mut Controller, pid: u32) -> Result<Window> {
    let response = controller.request(json!({"cmd":"ax_windows"}))?;
    let roots = response["roots"]
        .as_array()
        .context("Missing window list.")?;
    let mut matches = roots.iter().filter(|root| root["pid"] == pid);
    let root = matches.next().context("No visible window for this PID.")?;
    ensure!(
        matches.next().is_none(),
        "Multiple visible windows for this PID."
    );
    let window = Window::deserialize(root)
        .ok()
        .context("Invalid window information.")?;
    ensure!(window.window_id != 0, "Missing window ID.");
    ensure!(
        !window.app_name.trim().is_empty() && window.app_name.len() <= 256,
        "Invalid application name."
    );
    Ok(window)
}

// The visible CG window and the focused/main AX window are selected
// independently. The controller emits a breadth-first outline without
// parent IDs. Require a single matching standard window at its head.
fn verify_root<'a>(nodes: &'a [Value], window: &Window) -> Result<&'a str> {
    let (root, rest) = nodes.split_first().context(
        "No Accessibility controls returned. Check that the Mac is unlocked and the target window is available.",
    )?;
    let title = root["name"]
        .as_str()
        .context("Missing Accessibility window name.")?;
    let matched = window.title.is_empty() || title == window.title;
    // The controller also requires the unique, focused, nonmodal main
    // window for an application-only Window Server title.
    #[cfg(feature = "computer-plans")]
    let matched = matched || crate::privacy::owner_title(&window.app_name, &window.title, title);
    ensure!(
        root["role"] == "AXWindow"
            && root["subrole"] == "AXStandardWindow"
            && root["ref"] == "c1"
            && Bounds::deserialize(&root["bounds"]).ok().as_ref() == Some(&window.bounds)
            && matched,
        "Cannot match Accessibility window to the visible window."
    );
    for (index, node) in rest.iter().enumerate() {
        let role = node["role"]
            .as_str()
            .context("Missing Accessibility role.")?;
        ensure!(
            !matches!(
                role,
                "AXApplication"
                    | "AXWindow"
                    | "AXSheet"
                    | "AXDialog"
                    | "AXSystemDialog"
                    | "AXDrawer"
                    | "AXPopover"
            ) && !matches!(
                node["subrole"].as_str(),
                Some("AXDialog" | "AXSystemDialog" | "AXFloatingWindow" | "AXStandardWindow")
            ),
            "Ambiguous Accessibility window."
        );
        ensure!(
            node["ref"] == format!("c{}", index + 2),
            "Invalid Accessibility reference."
        );
    }
    Ok(title)
}

fn inspect(controller: &mut Controller, pid: u32, name: &str) -> Result<Target> {
    let expected = window(controller, pid)?;
    // A missing PID can silently return the frontmost window. Verify both
    // the returned scope and a fresh window listing before using any ref.
    let snapshot =
        controller.request(json!({"cmd":"ax_snapshot", "pid":pid,"max_nodes":MAX_NODES}))?;
    ensure!(
        Window::deserialize(&snapshot["front_window"]).ok().as_ref() == Some(&expected),
        "Snapshot target changed."
    );
    let nodes = snapshot["outline"]
        .as_array()
        .context("Missing Accessibility outline.")?;
    ensure!(
        nodes.len() < MAX_NODES && snapshot["truncated"] != true,
        "Accessibility outline may be truncated."
    );
    let ax_title = verify_root(nodes, &expected)?.to_owned();
    let mut matches = nodes.iter().filter(|n| {
        n["role"] == "AXButton"
            && n["name"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
    });
    let node = matches
        .next()
        .context("No matching button in this window.")?;
    ensure!(
        matches.next().is_none(),
        "Multiple buttons match that name."
    );
    let button = Button::deserialize(node)
        .ok()
        .context("Invalid button information.")?;
    // The controller walks the app's focused or main AX window. Reject a
    // button outside the reported visible window even when the PID matches.
    let outer = &expected.bounds;
    let inner = &button.bounds;
    ensure!(
        button.enabled
            && inner.width > 0.0
            && inner.height > 0.0
            && inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height,
        "Button unavailable."
    );
    ensure!(window(controller, pid)? == expected, "Window changed.");
    Ok(Target {
        window: expected,
        ax_title,
        button,
    })
}

pub struct Task {
    pending: Option<(Controller, Target)>,
}

impl Task {
    pub fn propose(controller: &Path, pid: u32, text: &str) -> Result<Self> {
        ensure!(pid > 0 && pid <= i32::MAX as u32, "Invalid PID.");
        let name = label(text)?;
        let mut session = Controller::open(controller)?;
        let target = inspect(&mut session, pid, name)?;
        Ok(Self {
            pending: Some((session, target)),
        })
    }
}

impl Target {
    fn preview(&self) -> String {
        format!(
            "Press {:?} once in {:?} (PID {}, window {})?",
            self.button.name, self.window.app_name, self.window.pid, self.window.window_id
        )
    }

    fn press(&self, controller: &mut Controller) -> Result<String> {
        let input = crate::takeover::InputStamp::now();
        let current = inspect(controller, self.window.pid, &self.button.name)?;
        ensure!(current == *self, "Target changed. Start a new task.");
        ensure!(
            input.check().is_ok(),
            "Manual input detected. Review the target again."
        );
        let response = controller
            .request(json!({"cmd":"ax_press","ref": current.button.reference}))
            .context("Press unconfirmed. Check the app before trying again.")?;
        ensure!(
            response["dispatched"] == true && !crate::interrupted(),
            "Press unconfirmed. Check the app before trying again."
        );
        Ok("Controller confirmed one button press.".into())
    }
}

impl Reviewed for Task {
    fn preview(&self) -> String {
        let Some((_, target)) = &self.pending else {
            return "No native action pending.".into();
        };
        target.preview()
    }

    fn approve(&mut self) -> Result<String> {
        let (mut controller, target) = self.pending.take().context("No native action pending.")?;
        target.press(&mut controller)
    }

    fn stop(&mut self) {
        self.pending = None;
    }
}
