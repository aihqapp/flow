mod ax;
mod capture;
mod cf;
mod events;
#[cfg(test)]
mod tests;
mod windows;

use crate::takeover::InputStamp;
use ax::Element;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use windows::Window;

type Result<T> = std::result::Result<T, &'static str>;

#[repr(C)]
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
    secure: bool,
    identifier: String,
    incomplete_text: bool,
    bounds: Option<Bounds>,
}

impl Node {
    fn read(element: &Element, index: usize) -> Result<Self> {
        let (role, subrole, secure) = element.identity()?;
        let mut name = String::new();
        let mut value = String::new();
        let mut incomplete_text = false;
        if !secure {
            let mut read = |key| {
                element.outline_text(key).unwrap_or_else(|_| {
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
        Ok(Self {
            reference: format!("c{}", index + 1),
            identifier: if secure {
                String::new()
            } else {
                element.text("AXIdentifier")
            },
            role,
            subrole,
            name,
            value,
            enabled: !secure && element.flag("AXEnabled"),
            focused: element.flag("AXFocused"),
            secure,
            incomplete_text,
            bounds: element.bounds(),
        })
    }
}

struct Snapshot {
    window: Window,
    app: Element,
    root: Element,
    nodes: Vec<Node>,
    elements: Vec<Element>,
    truncated: bool,
}

impl Snapshot {
    fn read(pid: i32, id: Option<u32>, limit: usize) -> Result<Self> {
        let window = Window::select(pid, id)?;
        let app = Element::app(pid)?;
        let root = window.resolve(&app)?;
        let mut elements = Vec::new();
        let mut nodes = Vec::new();
        let mut queue = VecDeque::from([root.clone()]);
        while nodes.len() < limit {
            let Some(element) = queue.pop_front() else {
                break;
            };
            element.check_pid(pid)?;
            let node = Node::read(&element, nodes.len())?;
            if !node.secure {
                queue.extend(element.elements("AXChildren", limit - nodes.len() - queue.len())?);
            }
            elements.push(element);
            nodes.push(node);
        }
        let state = Self {
            window,
            app,
            root,
            nodes,
            elements,
            truncated: !queue.is_empty(),
        };
        state.check()?;
        Ok(state)
    }

    fn unsafe_to_capture(&self) -> bool {
        self.truncated
            || self.nodes.iter().any(|n| {
                n.secure
                    || n.incomplete_text
                    || crate::privacy::sensitive(&n.name)
                    || crate::privacy::sensitive(&n.value)
            })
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
        let index = self
            .nodes
            .iter()
            .position(|node| field == &node.reference)
            .ok_or("invalid_ref")?;
        let element = &self.elements[index];
        self.verify_element(element)?;
        let node = Node::read(element, index)?;
        if node != self.nodes[index]
            || !node.enabled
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
}

impl Session {
    pub fn request(&mut self, r: &Value) -> Result<Value> {
        objc2::rc::autoreleasepool(|_| self.handle(r))
    }

    fn handle(&mut self, r: &Value) -> Result<Value> {
        let cmd = r["cmd"].as_str().ok_or("invalid_request")?;
        if cmd == "health" {
            return Ok(
                json!({"ax_trusted":ax::trusted(),"screen_capture":capture::allowed(),"session_unavailable":windows::unavailable()}),
            );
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
        match cmd {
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
