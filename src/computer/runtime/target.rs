//! Bind approvals to the observed window and accessibility element.
use super::{
    Controller, Window,
    action::{Action, Kind, valid_text},
};
use crate::{computer::native::Bounds, privacy};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

impl Window {
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.pid == other.pid
            && self.launched == other.launched
            && self.window_id == other.window_id
            && self.bundle_id == other.bundle_id
            && self.app_name == other.app_name
    }

    pub(super) fn describe(&self) -> String {
        format!(
            "{} · PID {} · window {}",
            self.app_name, self.pid, self.window_id
        )
    }
}

#[derive(Debug, Deserialize, PartialEq)]
struct Node {
    #[serde(rename = "ref")]
    reference: String,
    #[serde(default)]
    identity: String,
    #[serde(default)]
    identifier: String,
    #[serde(default)]
    incomplete_text: bool,
    role: String,
    #[serde(default)]
    subrole: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    secure: bool,
    bounds: Option<Bounds>,
}

impl Node {
    fn protected(&self) -> bool {
        self.secure
            || self.role.contains("Secure")
            || self.subrole.contains("Secure")
            || self.subrole.contains("Password")
    }
    fn label(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            &self.role
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct View {
    pub window: Window,
    nodes: Vec<Node>,
}

fn windows(ctrl: &mut Controller, pid: u32) -> Result<Vec<Window>> {
    let mut request = json!({"cmd":"ax_windows"});
    if pid != 0 {
        request["pid"] = json!(pid)
    }
    let mut info = ctrl.request(request)?;
    let windows: Vec<Window> =
        serde_json::from_value(info["roots"].take()).context("Invalid window list.")?;
    Ok(windows
        .into_iter()
        .filter(|w| {
            w.pid > 0
                && w.pid <= i32::MAX as u32
                && w.window_id > 0
                && !w.app_name.trim().is_empty()
                && valid_text(&w.app_name)
                && w.app_name.len() <= 256
                && w.bounds.width > 0.
                && w.bounds.height > 0.
                && w.bundle_id != "app.aihq.flow.voice"
                && w.app_name != "Flow Voice"
        })
        .collect())
}

pub(super) fn choose(ctrl: &mut Controller, pid: u32, name: &str) -> Result<Window> {
    ensure!(pid != 0 || !name.is_empty(), "Select a target app.");
    let mut choices = windows(ctrl, pid)?.into_iter().filter(|w| {
        (pid != 0 && w.pid == pid) || (pid == 0 && w.app_name.eq_ignore_ascii_case(name))
    });
    let first = choices
        .next()
        .context("Make the target window visible, then select it again.")?;
    ensure!(
        choices.next().is_none(),
        "Keep one visible window open for this app."
    );
    ensure!(
        !privacy::blocked(&first.app_name, &first.bundle_id, &first.title),
        "Privacy Shield blocked this window. Take over manually."
    );
    Ok(first)
}

pub(super) fn observe(ctrl: &mut Controller, locked: &Window) -> Result<View> {
    let window = choose(ctrl, locked.pid, "")?;
    ensure!(
        window.matches(locked),
        "The selected window was replaced. Start a new task."
    );
    let mut reply = ctrl.request(
        json!({"cmd":"ax_snapshot","pid":window.pid,"window_id":window.window_id,"max_nodes":512}),
    )?;
    ensure!(
        reply["truncated"] != true,
        "The control list is incomplete. Choose a simpler window."
    );
    let front: Window =
        serde_json::from_value(reply["front_window"].take()).context("Invalid window identity.")?;
    ensure!(
        front == window,
        "The selected window changed during inspection."
    );
    let mut nodes: Vec<Node> = serde_json::from_value(reply["outline"].take())
        .context("Invalid Accessibility outline.")?;
    let first = nodes
        .first()
        .context("No visible controls. Check Accessibility access and unlock your Mac.")?;
    ensure!(
        first.role == "AXWindow"
            && first.subrole == "AXStandardWindow"
            && first.bounds.as_ref() == Some(&window.bounds)
            && (window.title.is_empty() || first.name == window.title),
        "Cannot match the selected window."
    );
    ensure!(
        !privacy::blocked(&window.app_name, &window.bundle_id, &first.name),
        "Privacy Shield blocked this window. Take over manually."
    );
    let mut refs = HashSet::new();
    for (index, node) in nodes.iter_mut().enumerate() {
        ensure!(
            refs.insert(node.reference.clone())
                && !node.reference.is_empty()
                && node.reference.len() <= 48
                && node.reference.bytes().all(|b| b.is_ascii_alphanumeric()),
            "Ambiguous control reference."
        );
        ensure!(
            index == 0
                || !matches!(
                    node.role.as_str(),
                    "AXWindow" | "AXSheet" | "AXDialog" | "AXSystemDialog" | "AXPopover"
                ),
            "Dismiss the extra window or dialog before continuing."
        );
        if node.protected() || privacy::sensitive(&node.name) || privacy::sensitive(&node.value) {
            node.secure = true;
            node.name.clear();
            node.value.clear();
            node.enabled = false;
        }
    }
    Ok(View { window, nodes })
}

impl View {
    fn check_sensitive(&self) -> Result<()> {
        ensure!(
            !self.nodes.iter().any(|n| n.focused && n.protected()),
            "A protected field has focus. Take over manually."
        );
        Ok(())
    }

    pub fn capture(&self, ctrl: &mut Controller) -> Result<String> {
        ensure!(
            !self.nodes.iter().any(Node::protected),
            "Vision is disabled when a protected control is present."
        );
        let mut response = ctrl.request(
            json!({"cmd":"capture","pid":self.window.pid,"window_id":self.window.window_id}),
        )?;
        let Value::String(image) = response["png"].take() else {
            anyhow::bail!("No window image available.")
        };
        ensure!(
            image.len() <= 10 * 1024 * 1024 && image.starts_with("iVBORw0KGgo"),
            "Window image unavailable or too large."
        );
        Ok(image)
    }

    pub fn context(
        &self,
        ctrl: &mut Controller,
        switch: bool,
        history: &[String],
    ) -> Result<Value> {
        self.check_sensitive()?;
        ensure!(
            !history.iter().any(|line| privacy::sensitive(line)),
            "Privacy Shield blocked sensitive context. Take over manually."
        );
        let mut apps = vec![];
        if switch {
            let all = windows(ctrl, 0)?;
            for app in all
                .iter()
                .filter(|a| {
                    !privacy::blocked(&a.app_name, &a.bundle_id, &a.title)
                        && all.iter().filter(|b| a.pid == b.pid).count() == 1
                })
                .take(60)
            {
                apps.push(json!({"pid":app.pid,"name":app.app_name}));
            }
        }
        let outline=self.nodes.iter().filter(|n|!n.protected()).take(120).map(|n|{
            let value=n.value.chars().take(512).collect::<String>();
            json!({"ref":n.reference,"role":n.role,"name":n.name.chars().take(240).collect::<String>(),
                "enabled":n.enabled,"focused":n.focused,"bounds":n.bounds,"value":value})
        }).collect::<Vec<_>>();
        let mut window = self.window.clone();
        window.title = window.title.chars().take(240).collect();
        Ok(json!({"window":window,"outline":outline,"apps":apps,"history":history}))
    }

    pub fn controls(&self) -> Value {
        let controls = self
            .nodes
            .iter()
            .filter(|n| {
                n.enabled
                    && !n.protected()
                    && !n.name.is_empty()
                    && !matches!(n.role.as_str(), "AXWindow" | "AXStaticText" | "AXGroup")
            })
            .map(|n| json!({"ref":n.reference,"name":n.name,"role":n.role,"bounds":n.bounds}))
            .collect::<Vec<_>>();
        json!({"event":"controls","controls":controls})
    }

    pub fn read(&self) -> String {
        self.nodes
            .iter()
            .filter(|n| !n.protected())
            .map(|n| format!("{} · {}  {}", n.reference, n.label(), n.value))
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(12000)
            .collect()
    }

    pub fn text_changed(&self, other: &Self) -> bool {
        fn visible(view: &View) -> impl Iterator<Item = (&str, &str)> {
            view.nodes
                .iter()
                .filter(|n| !n.protected())
                .map(|n| (n.label(), n.value.as_str()))
        }
        visible(self).ne(visible(other))
    }

    pub fn shows(&self, phrase: &str) -> bool {
        let phrase = phrase.to_lowercase();
        self.nodes.iter().any(|node| {
            !node.protected()
                && (node.name.to_lowercase().contains(&phrase)
                    || node.value.to_lowercase().contains(&phrase))
        })
    }

    pub fn contains(&self, name: &str) -> bool {
        self.nodes.iter().any(|n| {
            !n.protected()
                && (n.name.eq_ignore_ascii_case(name) || n.value.eq_ignore_ascii_case(name))
        })
    }

    pub fn bind(&self, action: &mut Action) -> Result<()> {
        use Kind::*;
        self.check_sensitive()?;
        action.validate()?;
        if matches!(action.kind, Press | SetValue) {
            let mut matches = self.nodes.iter().skip(1).filter(|n| {
                !n.protected()
                    && n.enabled
                    && n.bounds.is_some()
                    && (action.reference.is_empty() || n.reference == action.reference)
                    && (action.label.is_empty() || n.name.eq_ignore_ascii_case(&action.label))
                    && !matches!(n.role.as_str(), "AXStaticText" | "AXGroup")
                    && (action.kind != SetValue
                        || matches!(n.role.as_str(), "AXTextField" | "AXTextArea" | "AXComboBox"))
            });
            let node = matches
                .next()
                .context("No matching enabled control in this window.")?;
            ensure!(
                matches.next().is_none(),
                "Multiple controls match. Choose a numbered control."
            );
            ensure!(
                valid_text(node.label()),
                "Control name contains unsafe characters."
            );
            action.label = node.label().to_owned();
            action.reference = node.reference.clone();
        }
        if matches!(action.kind, Click | DoubleClick | RightClick | Move | Drag) {
            let inside = |x: i32, y: i32| {
                x >= 0
                    && y >= 0
                    && f64::from(x) < self.window.bounds.width
                    && f64::from(y) < self.window.bounds.height
            };
            ensure!(
                inside(action.x, action.y) && (action.kind != Drag || inside(action.x2, action.y2)),
                "The pointer target is outside the selected window."
            );
        }
        Ok(())
    }

    pub fn confirm(&self, current: &View, action: &Action) -> Result<()> {
        ensure!(
            self.window == current.window,
            "The window changed. No action was sent."
        );
        current.check_sensitive()?;
        // An inserted duplicate can make a formerly unique label ambiguous,
        // even if the original reference still points to the same control.
        if matches!(action.kind, Kind::SetValue | Kind::Press) {
            // macOS can add/remove unrelated title-bar AX groups while a model
            // thinks. Compare the addressed control and all label candidates.
            let candidate = |n: &&Node| {
                n.reference == action.reference || n.label().eq_ignore_ascii_case(&action.label)
            };
            ensure!(
                self.nodes
                    .iter()
                    .filter(candidate)
                    .eq(current.nodes.iter().filter(candidate)),
                "The selected control changed. Review the task again."
            );
        } else {
            ensure!(
                self.nodes == current.nodes,
                "The window contents changed. Review the task again."
            );
        }
        Ok(())
    }

    pub fn effect(&self, after: &Self, action: &Action) -> &'static str {
        if action.kind == Kind::SetValue
            && let Some(original) = self.nodes.iter().find(|n| n.reference == action.reference)
            && !original.identity.is_empty()
            && after.nodes.iter().any(|n| {
                !n.protected()
                    && n.identity == original.identity
                    && n.role == original.role
                    && n.name == original.name
                    && n.value == action.text
            })
        {
            "Verified the new field value"
        } else if self.nodes != after.nodes || self.window.title != after.window.title {
            "Observed a window change"
        } else {
            "Dispatch confirmed, visible effect unverified"
        }
    }
}

// Session identities are intentionally short-lived. Across helper restarts,
// match a unique labelled field with the same AX identifier and geometry.
#[derive(Clone, Debug, PartialEq, serde::Serialize, Deserialize)]
pub(super) struct Field {
    name: String,
    role: String,
    identifier: String,
    bounds: Bounds,
}

impl Node {
    fn field(&self) -> Option<Field> {
        if !self.enabled
            || self.protected()
            || self.incomplete_text
            || !matches!(
                self.role.as_str(),
                "AXTextField" | "AXTextArea" | "AXComboBox"
            )
            || (self.name.trim().is_empty() && self.identifier.is_empty())
            || [
                self.value.as_str(),
                self.name.as_str(),
                self.identifier.as_str(),
            ]
            .iter()
            .any(|s| s.len() > 4096 || !valid_text(s) || privacy::sensitive(s))
        {
            return None;
        }
        Some(Field {
            name: self.name.clone(),
            role: self.role.clone(),
            identifier: self.identifier.clone(),
            bounds: self.bounds.clone()?,
        })
    }
}

impl View {
    fn match_field(&self, key: &Field) -> Option<&Node> {
        let mut matches = self
            .nodes
            .iter()
            .filter(|n| n.field().as_ref() == Some(key));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(super) fn edit(&self, after: &Self, action: &Action) -> Option<(Field, String, String)> {
        let node = self.nodes.iter().find(|n| {
            if action.kind == Kind::SetValue {
                n.reference == action.reference
            } else {
                n.focused
            }
        })?;
        let key = node.field()?;
        let previous = self.match_field(&key)?;
        let current = after.match_field(&key)?;
        if previous.identity.is_empty()
            || previous.identity != current.identity
            || previous.value == current.value
            || (action.kind == Kind::SetValue && current.value != action.text)
        {
            return None;
        }
        Some((key, previous.value.clone(), current.value.clone()))
    }

    pub(super) fn restore(
        &self,
        field: &Field,
        expected: &str,
        replacement: &str,
    ) -> Result<Action> {
        self.check_sensitive()?;
        let node = self
            .match_field(field)
            .context("Cannot identify the original field. No edit was sent.")?;
        ensure!(
            node.value == expected,
            "The field has changed. Your latest edit was preserved."
        );
        ensure!(
            valid_text(replacement)
                && replacement.len() <= 4096
                && !privacy::sensitive(replacement),
            "This value cannot be restored."
        );
        let mut action = Action::new(Kind::SetValue);
        action.reference = node.reference.clone();
        action.label = node.label().to_string();
        action.text = replacement.to_string();
        Ok(action)
    }
}
