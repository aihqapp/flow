mod ax;
mod capture;
mod cf;
#[cfg(feature = "computer-plans")]
mod drawing;
mod events;
#[cfg(feature = "computer-plans")]
mod focus;
#[cfg(feature = "computer-plans")]
mod layout;
#[cfg(feature = "computer-plans")]
mod observer;
#[cfg(feature = "computer-plans")]
mod planned;
#[cfg(feature = "computer-plans")]
mod revoke;
#[cfg(feature = "computer-plans")]
mod routing;
#[cfg(test)]
mod tests;
#[cfg(feature = "computer-plans")]
mod visual;
mod windows;

use crate::takeover::InputStamp;
use ax::Element;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use windows::Window;

type Result<T> = std::result::Result<T, &'static str>;

#[repr(C)]
#[cfg_attr(feature = "computer-plans", derive(serde::Deserialize))]
#[derive(Default, Clone, Copy, PartialEq, Serialize)]
struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}
impl Bounds {
    fn contains(self, b: Self) -> bool {
        b.width > 0.
            && b.height > 0.
            && b.x >= self.x
            && b.y >= self.y
            && b.x + b.width <= self.x + self.width
            && b.y + b.height <= self.y + self.height
    }
}

#[derive(PartialEq, Serialize)]
struct Node {
    #[serde(rename = "ref")]
    reference: String,
    role: String,
    subrole: String,
    name: String,
    value: String,
    enabled: bool,
    focused: bool,
    #[cfg(feature = "computer-plans")]
    #[serde(skip)]
    hidden: bool,
    secure: bool,
    identifier: String,
    incomplete_text: bool,
    bounds: Option<Bounds>,
}

impl Node {
    fn protected(&self) -> bool {
        self.secure
            || crate::privacy::sensitive(&self.name)
            || crate::privacy::sensitive(&self.value)
    }

    fn read(element: &Element, index: usize) -> Result<Self> {
        Self::collect(&mut ax::Observation::new(element), index, false)
    }

    fn collect(view: &mut ax::Observation<'_>, index: usize, _traverse: bool) -> Result<Self> {
        // A direct recheck before dispatch never shares outline values.
        // Only an outline traversal groups remote reads, in two phases.
        #[cfg(feature = "computer-plans")]
        if _traverse {
            view.prefetch(&[
                "AXRole",
                "AXSubrole",
                "AXProtectedContent",
                "AXEnabled",
                "AXFocused",
                "AXPosition",
                "AXSize",
            ])?;
        }
        let (role, subrole, secure) = view.identity()?;
        let mut name = String::new();
        let mut value = String::new();
        let mut incomplete_text = false;
        if !secure {
            #[cfg(feature = "computer-plans")]
            if _traverse {
                view.prefetch(&[
                    "AXTitle",
                    "AXDescription",
                    "AXPlaceholderValue",
                    "AXValue",
                    "AXIdentifier",
                    "AXHidden",
                    "AXChildren",
                ])?;
            }
            let mut read = |key| {
                view.outline_text(key).unwrap_or_else(|_| {
                    incomplete_text = true;
                    String::new()
                })
            };
            name = ["AXTitle", "AXDescription", "AXPlaceholderValue"]
                .into_iter()
                .map(&mut read)
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            value = read("AXValue");
            if name.is_empty() && role == "AXStaticText" {
                name = value.clone()
            }
        }
        let enabled = !secure && view.flag("AXEnabled");
        #[cfg(feature = "computer-plans")]
        let enabled =
            enabled || (!secure && role == "AXTextArea" && view.element.writable_without_enabled());
        Ok(Self {
            reference: format!("c{}", index + 1),
            identifier: if secure {
                String::new()
            } else {
                view.text("AXIdentifier")
            },
            role,
            subrole,
            name,
            value,
            enabled,
            focused: view.flag("AXFocused"),
            #[cfg(feature = "computer-plans")]
            hidden: !secure && view.flag("AXHidden"),
            secure,
            incomplete_text,
            bounds: view.bounds(),
        })
    }
}

// Virtualized cells can recycle their AX children when the next cell is
// queried. Observe those children immediately, but emit them at their
// original breadth-first slots. No replacement lookup or identity transfer.
// Keep one extra queue entry to signal truncation without reading it.
fn walk_outline<T, V>(
    root: T,
    limit: usize,
    mut read: impl FnMut(&T, usize, usize) -> Result<(bool, V, Vec<T>)>,
    mut emit: impl FnMut(T, Option<usize>, V),
) -> Result<bool> {
    let mut queue = VecDeque::from([(root, None, None)]);
    for index in 0..limit {
        let Some((element, parent, early)) = queue.pop_front() else {
            break;
        };
        let remaining = limit - index - queue.len();
        let (immediate, value, children) = match early {
            Some(observed) => observed,
            None => read(&element, index, remaining)?,
        };
        for child in children.into_iter().take(remaining) {
            let slot = index + 1 + queue.len();
            let early = if immediate && slot < limit {
                Some(read(&child, slot, limit - slot)?)
            } else {
                None
            };
            queue.push_back((child, Some(index), early));
        }
        emit(element, parent, value);
    }
    Ok(!queue.is_empty())
}

// A local state check can ignore a positively identified extension
// subtree. Count its root against the same limit and read no attributes.
fn local_children<T>(
    children: Vec<T>,
    remaining: &mut usize,
    pid: i32,
    owner: impl Fn(&T) -> Result<i32>,
) -> Result<Vec<T>> {
    *remaining = remaining
        .checked_sub(children.len())
        .ok_or("incomplete_outline")?;
    let mut local = Vec::new();
    for child in children {
        if owner(&child)? == pid {
            local.push(child);
        }
    }
    Ok(local)
}

#[cfg(feature = "computer-plans")]
fn linked_switch_title<'a, T: PartialEq>(
    nodes: &'a [Node],
    elements: &[T],
    title: &T,
) -> Option<&'a str> {
    let mut matched = elements.iter().enumerate().filter(|(_, e)| *e == title);
    let label = nodes.get(matched.next()?.0)?;
    (matched.next().is_none()
        && label.role == "AXStaticText"
        && !label.hidden
        && !label.secure
        && !label.incomplete_text
        && !label.value.trim().is_empty()
        && label.name == label.value)
        .then_some(&label.value)
}

struct Snapshot {
    window: Window,
    app: Element,
    root: Element,
    nodes: Vec<Node>,
    elements: Vec<Element>,
    #[cfg(feature = "computer-plans")]
    parents: Vec<Option<usize>>,
    truncated: bool,
    inspection_only: bool,
}

impl Snapshot {
    fn read(pid: i32, id: Option<u32>, limit: usize) -> Result<Self> {
        Self::read_outline(pid, id, limit, false)
    }

    // A window operation only needs the standard root. Resolving it still
    // checks the window ID, process, title, document privacy and sheets.
    fn read_outline(pid: i32, id: Option<u32>, limit: usize, window_only: bool) -> Result<Self> {
        Self::read_tree(pid, id, limit, window_only, None)
    }

    #[cfg(feature = "computer-plans")]
    fn read_switches(pid: i32, id: Option<u32>) -> Result<Self> {
        // Reserve a slot for the root. Screen the entire local inventory
        // before associating any labels, using only explicit AX relations.
        let mut state = Self::read_tree(pid, id, 512, false, Some(511))?;
        if state.truncated || state.nodes.iter().any(Node::protected) {
            return Err("protected_or_incomplete");
        }
        for i in 0..state.nodes.len() {
            let node = &state.nodes[i];
            if !node.name.is_empty() || !matches!(node.role.as_str(), "AXSwitch" | "AXCheckBox") {
                continue;
            }
            let element = &state.elements[i];
            if let Some(title) = element.title_element(pid)?
                && let Some(label) = linked_switch_title(&state.nodes, &state.elements, &title)
            {
                // Some title-linked switches return kAXErrorFailure for
                // AXDescription. Accept only that optional omission, after
                // independently checking all other text and a binary state.
                if node.incomplete_text
                    && !(node.value.is_empty()
                        && element.outline_text("AXDescription") == Err("unknown_description")
                        && element.outline_text("AXTitle")?.is_empty()
                        && element.outline_text("AXPlaceholderValue")?.is_empty()
                        && matches!(element.numeric_state("AXValue")?, Some(0 | 1)))
                {
                    return Err("protected_or_incomplete");
                }
                state.nodes[i].name = label.to_owned();
                state.nodes[i].incomplete_text = false;
            }
        }
        if state.unsafe_outline() {
            return Err("protected_or_incomplete");
        }
        state.check()?;
        Ok(state)
    }

    fn read_tree(
        pid: i32,
        id: Option<u32>,
        limit: usize,
        window_only: bool,
        mut local_budget: Option<usize>,
    ) -> Result<Self> {
        let window = Window::select(pid, id)?;
        let app = Element::app(pid)?;
        let root = window.resolve(&app)?;
        let mut elements = Vec::new();
        let mut nodes = Vec::new();
        #[cfg(feature = "computer-plans")]
        let mut parents = Vec::new();
        let truncated = walk_outline(
            root.clone(),
            limit,
            |element, index, remaining| {
                element.check_pid(pid)?;
                let mut observation = ax::Observation::new(element);
                let node = Node::collect(&mut observation, index, !window_only)?;
                let children = if window_only || node.secure {
                    Vec::new()
                } else if let Some(budget) = &mut local_budget {
                    let children = observation.elements("AXChildren", *budget + 1)?;
                    local_children(children, budget, pid, Element::owner_pid)?
                } else {
                    observation.elements("AXChildren", remaining)?
                };
                Ok((
                    cfg!(feature = "computer-plans") && node.role == "AXCell",
                    node,
                    children,
                ))
            },
            |element, _parent, node| {
                #[cfg(feature = "computer-plans")]
                parents.push(_parent);
                elements.push(element);
                nodes.push(node);
            },
        )?;
        let state = Self {
            window,
            app,
            root,
            nodes,
            elements,
            #[cfg(feature = "computer-plans")]
            parents,
            truncated,
            inspection_only: local_budget.is_some(),
        };
        state.check()?;
        Ok(state)
    }

    fn unsafe_to_capture(&self) -> bool {
        self.inspection_only
            || self.unsafe_outline()
            || self
                .nodes
                .iter()
                .any(|node| node.subrole == "UnresolvedGroup")
    }

    fn unsafe_outline(&self) -> bool {
        self.truncated
            || self
                .nodes
                .iter()
                .any(|n| n.incomplete_text || n.protected())
    }

    // The image and AX tree are read independently. Discard pixels if
    // the window changed or any protected controls appeared while capturing.
    fn verify_capture(&self) -> Result<()> {
        if self.unsafe_to_capture() {
            return Err("unsafe_capture");
        }
        let current = Self::read(self.window.pid, Some(self.window.window_id), 512)?;
        if current.unsafe_to_capture() || self.window != current.window || self.root != current.root
        {
            return Err("target_changed");
        }
        Ok(())
    }

    fn check(&self) -> Result<()> {
        if Window::select(self.window.pid, Some(self.window.window_id))? != self.window
            || self.window.resolve(&self.app)? != self.root
        {
            return Err("target_changed");
        }
        Ok(())
    }

    fn verify_element(&self, element: &Element) -> Result<()> {
        element.check_pid(self.window.pid)?;
        if element.identity()?.2 {
            return Err("secure_field");
        }
        if *element != self.root && element.element("AXWindow").as_ref() != Some(&self.root) {
            return Err("wrong_window");
        }
        Ok(())
    }

    fn reference(&self, field: &Value) -> Result<&Element> {
        self.checked_reference(field, false, false)
    }

    fn checked_reference(
        &self,
        field: &Value,
        _opaque_editor: bool,
        visible_text: bool,
    ) -> Result<&Element> {
        if self.inspection_only {
            return Err("inspection_only");
        }
        let index = self
            .nodes
            .iter()
            .position(|node| field == &node.reference)
            .ok_or("invalid_ref")?;
        let element = &self.elements[index];
        self.verify_element(element)?;
        let node = Node::read(element, index)?;
        #[cfg(feature = "computer-plans")]
        let node = if _opaque_editor && node.incomplete_text && !self.nodes[index].incomplete_text {
            let mut node = node;
            planned::editor::omit_missing_description(&mut node, element)?;
            node
        } else {
            node
        };
        if node != self.nodes[index]
            || matches!(
                node.subrole.as_str(),
                "UnresolvedButton" | "UnresolvedGroup"
            )
            || !(node.enabled || visible_text && node.role == "AXStaticText")
            || !node.bounds.is_some_and(|b| self.window.bounds.contains(b))
        {
            return Err("element_changed");
        }
        Ok(element)
    }

    fn front(&self) -> Result<()> {
        if !self.app.flag("AXFrontmost")
            || self.app.element("AXFocusedWindow").as_ref() != Some(&self.root)
        {
            return Err("focus_changed");
        }
        Ok(())
    }

    fn act(&self, action: &Value, activate: bool, input: InputStamp) -> Result<()> {
        match action["kind"].as_str().ok_or("invalid_action")? {
            "focus" => self.activate(),
            "press" => {
                let button = self.reference(&action["ref"])?;
                input.check()?;
                button.perform("AXPress")
            }
            "set_value" => {
                let element = self.reference(&action["ref"])?;
                if !matches!(
                    element.text("AXRole").as_str(),
                    "AXTextArea" | "AXTextField" | "AXComboBox"
                ) {
                    return Err("not_editable");
                }
                input.check()?;
                element.set_text("AXValue", input_text(action)?)
            }
            _ => events::send(self, action, activate, input),
        }
    }
}

fn input_text(action: &Value) -> Result<&str> {
    action["text"]
        .as_str()
        .filter(|s| s.len() <= 8192 && !s.contains('\0'))
        .ok_or("invalid_text")
}

fn pid(request: &Value) -> Result<i32> {
    request["pid"]
        .as_u64()
        .and_then(|p| i32::try_from(p).ok())
        .filter(|p| *p > 0)
        .ok_or("invalid_pid")
}
fn window_id(request: &Value) -> Result<u32> {
    request["window_id"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or("invalid_window")
}

// "ref" is a one-shot command address. Retain only the previous outline's
// elements across dispatch so CFEqual can recognize them even after reordering.
// The session counters never expose a pointer or a persistent identifier.
struct Identities<T> {
    previous: Vec<(T, u64)>,
    next: u64,
}

impl<T> Default for Identities<T> {
    fn default() -> Self {
        Self {
            previous: Vec::new(),
            next: 0,
        }
    }
}

impl<T: Clone + PartialEq> Identities<T> {
    fn update(&mut self, elements: &[T]) -> Vec<String> {
        let mut current = Vec::with_capacity(elements.len());
        let mut ids = Vec::with_capacity(elements.len());
        for (index, element) in elements.iter().enumerate() {
            let same = self
                .previous
                .get(index)
                .filter(|(old, _)| old == element)
                .or_else(|| self.previous.iter().find(|(old, _)| old == element));
            let id = match same {
                Some((_, id)) => *id,
                None => {
                    self.next += 1;
                    self.next
                }
            };
            current.push((element.clone(), id));
            ids.push(format!("a{id}"));
        }
        self.previous = current;
        ids
    }
}

#[derive(Default)]
pub struct Session {
    last: Option<Snapshot>,
    identities: Identities<Element>,
    #[cfg(feature = "computer-plans")]
    planned: planned::PlanState,
}

impl Session {
    pub fn request(&mut self, r: &Value) -> Result<Value> {
        objc2::rc::autoreleasepool(|_| self.handle(r))
    }

    fn handle(&mut self, r: &Value) -> Result<Value> {
        let cmd = r["cmd"].as_str().ok_or("invalid_request")?;
        if cmd == "health" {
            let health = json!({"ax_trusted":ax::trusted(),"screen_capture":capture::allowed(),"session_unavailable":windows::unavailable()});
            #[cfg(feature = "computer-plans")]
            if self.planned.listener.is_some() {
                let mut result = health;
                result["protocol"] = json!(2);
                result["interrupt"] = json!(true);
                return Ok(result);
            }
            return Ok(health);
        }
        if windows::unavailable() {
            self.last = None;
            self.identities.previous.clear();
            return Err("session_unavailable");
        }
        if !ax::trusted() {
            self.last = None;
            self.identities.previous.clear();
            return Err("accessibility_denied");
        }
        #[cfg(feature = "computer-plans")]
        if self.planned.listener.is_some() {
            if r["protocol"] != 2 {
                return Err("incompatible_controller");
            }
            return self.plan_request(r, cmd);
        }
        if r.get("protocol").is_some() {
            return Err("incompatible_controller");
        }
        match cmd {
            #[cfg(feature = "computer-plans")]
            "check_capture" => {
                // A label-only outline is enough for an arrow, never for
                // an export. This read-only probe has no capture or input
                // capability and returns no window content to the caller.
                let state = Snapshot::read(pid(r)?, Some(window_id(r)?), 512)?;
                state.front()?;
                if state.unsafe_to_capture() || !capture::allowed() {
                    return Err("unsafe_capture");
                }
                state.check()?;
                Ok(json!({"screened":true}))
            }
            "ax_windows" => {
                Ok(json!({"roots":windows::list(r.get("pid").map(|_|pid(r)).transpose()?)?}))
            }
            "ax_snapshot" => {
                self.last = None;
                let limit = match r.get("max_nodes") {
                    Some(n) => n
                        .as_u64()
                        .filter(|n| *n > 0)
                        .ok_or("invalid_limit")?
                        .min(512) as usize,
                    None => 150,
                };
                let state = Snapshot::read(
                    pid(r)?,
                    r.get("window_id").map(|_| window_id(r)).transpose()?,
                    limit,
                )?;
                let identities = self.identities.update(&state.elements);
                let outline = state
                    .nodes
                    .iter()
                    .zip(identities)
                    .map(|(node, identity)| {
                        let mut value = json!(node);
                        value["identity"] = json!(identity);
                        value
                    })
                    .collect::<Vec<_>>();
                let reply = json!({"front_window":state.window,"outline":outline,"truncated":state.truncated});
                self.last = Some(state);
                Ok(reply)
            }
            "act" | "ax_press" | "capture" => {
                let state = self.last.take().ok_or("snapshot_required")?;
                let input: InputStamp = match r.get("input") {
                    Some(raw) => {
                        serde_json::from_value(raw.clone()).map_err(|_| "invalid_input_stamp")?
                    }
                    None => InputStamp::now(),
                };
                if ((cmd != "ax_press" || r.get("pid").is_some()) && pid(r)? != state.window.pid)
                    || ((cmd != "ax_press" || r.get("window_id").is_some())
                        && window_id(r)? != state.window.window_id)
                {
                    return Err("wrong_target");
                }
                if state.truncated && cmd != "capture" {
                    return Err("incomplete_outline");
                }
                state.check()?;
                if cmd != "capture" {
                    input.check()?;
                }
                match cmd {
                    "capture" => {
                        state.verify_capture()?;
                        let result = capture::image(&state.window)?;
                        state.verify_capture()?;
                        self.last = Some(state);
                        return Ok(result);
                    }
                    "ax_press" => {
                        let target = state.reference(&r["ref"])?;
                        if target.text("AXRole") != "AXButton" {
                            return Err("not_button");
                        }
                        input.check()?;
                        target.perform("AXPress")?;
                    }
                    _ => state.act(&r["action"], r["activate"] == true, input)?,
                }
                Ok(json!({"dispatched":true}))
            }
            _ => Err("unknown_command"),
        }
    }
}
