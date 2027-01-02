//! Convert a complete controller observation into a task-local frame.
//! AX references, document identity and visual handles never reach a planner.
use super::{Bounds, Controller, Window, verify_root};
use crate::computer::plan::{Adapter, Canvas, Control, Effect, Frame, Permit, Receipt, Step};
use crate::visual::normalized;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

mod editor;
mod focus;
mod layout;
mod maximize;
mod pointer;

#[cfg(windows)]
pub(super) fn monotonic_deadline(deadline: Instant) -> Result<u64> {
    // SAFETY: same boot-relative clock for parent and controller.
    let ticks = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() };
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_nanos();
    ensure!(remaining > 0, "Expired permit.");
    Ok(u64::try_from(u128::from(ticks) * 1_000_000 + remaining)?)
}
#[cfg(unix)]
pub(super) fn monotonic_deadline(deadline: Instant) -> Result<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: timespec is initialized and writable. CLOCK_MONOTONIC has
    // the same origin in the helper and its child on this machine.
    ensure!(
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) } == 0,
        "Clock unavailable."
    );
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_nanos();
    ensure!(remaining > 0, "Expired permit.");
    Ok(u64::try_from(
        now.tv_sec as u128 * 1_000_000_000 + now.tv_nsec as u128 + remaining,
    )?)
}

#[derive(PartialEq)]
struct Anchor {
    window: Window,
    root: String,
    document: Option<String>,
}

impl Anchor {
    fn same_pane_host(&self, current: &Self) -> bool {
        let mut expected = self.window.clone();
        expected.title.clone_from(&current.window.title);
        self.root == current.root
            && expected == current.window
            && self.document.is_none()
            && current.document.is_none()
    }
}

struct VisualQuery<'a> {
    container: &'a Control,
    parent: &'a str,
    role: &'a str,
    name: &'a str,
    picked: bool,
}

pub(crate) struct Planned {
    controller: Controller,
    pid: u32,
    window: Option<u64>,
    anchor: Option<Anchor>,
    buttons: bool,
    latest: Option<Frame>,
    observation: u64,
    references: HashMap<String, String>,
    counters: HashMap<String, String>,
    editor_write: Option<editor::Write>,
    resizing: Option<maximize::Pending>,
    visual_handle: Option<Value>,
    used: HashSet<(String, u64, usize)>,
    switches: bool,
    offered: Option<focus::Switch>,
    transition: Option<focus::Switch>,
    focus: Option<(Window, Window)>,
    layout_complete: bool,
    layout_requested: bool,
    recognition_ready: bool,
    inline_read: bool,
    after_press: bool,
    inspection_only: bool,
}

impl Planned {
    pub fn open(
        path: &Path,
        pid: u32,
        window: Option<u64>,
        buttons: bool,
        interrupt: Arc<AtomicBool>,
    ) -> Result<Self> {
        ensure!(
            (1..=i32::MAX as u32).contains(&pid)
                && window.is_none_or(|w| (1..=u32::MAX as u64).contains(&w)),
            "Invalid target."
        );
        Ok(Self {
            controller: Controller::planned(path, interrupt)?,
            pid,
            window,
            buttons,
            anchor: None,
            latest: None,
            observation: 0,
            references: HashMap::new(),
            counters: HashMap::new(),
            editor_write: None,
            resizing: None,
            visual_handle: None,
            used: HashSet::new(),
            switches: false,
            offered: None,
            transition: None,
            focus: None,
            layout_complete: false,
            layout_requested: false,
            recognition_ready: false,
            inline_read: false,
            after_press: false,
            inspection_only: false,
        })
    }

    fn snapshot(
        &mut self,
        deadline: Instant,
        draw_pixels: bool,
        intent: Option<&Step>,
        switch: Option<&str>,
        read: Option<&Step>,
    ) -> Result<Frame> {
        let prior = self.latest.take();
        self.visual_handle = None;
        self.offered = None;
        // SAFETY: getppid has no preconditions. The desktop is allowed to
        // take focus to display the review, but cannot replace the target.
        #[cfg(windows)]
        let reviewer = crate::process::parent_id()?;
        #[cfg(unix)]
        let reviewer = unsafe { libc::getppid() };
        let mut request =
            json!({"cmd":"ax_snapshot","pid":self.pid,"max_nodes":512,"reviewer":reviewer});
        let resize = intent.is_some_and(maximize::requested);
        let inspect = read.is_none()
            && !self.buttons
            && (self.after_press
                || intent.is_some_and(|s| s.op == "read" && s.target.role == "switch"));
        if inspect {
            request["inspect_switch"] = json!(true);
            if self.after_press {
                request["after_press"] = json!(true);
            }
        }
        if resize {
            request["maximize"] = json!(true);
        }
        if intent.is_some_and(|step| step.op == "point") {
            request["point_only"] = json!(true);
        }
        if let Some(step) = intent.filter(|s| pointer::request(s)) {
            request["pointer"] = json!({"op":step.op,"name":step.target.name});
        }
        if let Some(step) = intent.filter(|s| text_selection(s)) {
            request["selection"] = json!(step.target.name);
        }
        if let Some(name) = switch {
            ensure!(
                self.switches && !self.buttons && !draw_pixels,
                "App switching needs opt-in."
            );
            request["switch_app"] = json!(name);
        }
        if draw_pixels {
            request["draw_pixels"] = json!(true);
            request["deadline_ns"] = json!(monotonic_deadline(deadline)?);
        }
        if let Some(id) = self.window {
            request["window_id"] = json!(id);
        }
        if let Some(step) = read {
            let last = prior.as_ref().context("Missing switch scope.")?;
            let q = self
                .visual_query(last, step)
                .context("Missing switch group.")?;
            request["label_read"] = json!({"parent_id":q.container.id,"within":q.container.name,
                "name":q.name,"generation":last.generation,"observation":self.observation});
            request["deadline_ns"] = json!(monotonic_deadline(deadline)?);
        }
        let answer = self.controller.request_until(request, deadline)?;
        self.observation = answer["id"].as_u64().context("Missing observation.")?;
        self.layout_complete = answer["layout_complete"] == true;
        let (anchor, mut frame, references, counters) =
            decode(&answer, self.pid, self.window, self.buttons)?;
        if answer["switch_inspection"] == true {
            ensure!(
                inspect
                    && frame.continuous
                    && answer["frontmost"] == true
                    && answer["after_press"] == self.after_press,
                "Unexpected switch inspection."
            );
            self.inspection_only = true;
            frame.controls.retain(|c| {
                c.role == "switch"
                    && c.effect == Effect::Read
                    && c.bounds.is_some()
                    && !c.name.is_empty()
            });
        }
        ensure!(
            draw_pixels || !frame.controls.iter().any(|v| v.visual),
            "Unexpected pixel evidence."
        );
        if let Some(step) = intent.filter(|s| pointer::request(s)) {
            pointer::observed(&answer, &mut frame, step)?;
        }
        let resize = resize
            .then(|| maximize::control(&answer, &anchor, &frame))
            .flatten();
        if let Some(pending) = self.resizing.take() {
            pending.check(
                self.anchor.as_ref().context("Missing original window.")?,
                &anchor,
                frame.generation,
                resize.as_ref(),
            )?;
        } else {
            ensure!(
                self.anchor.as_ref().is_none_or(|a| a == &anchor
                    || (self.after_press
                        && answer["switch_inspection"] == true
                        && a.same_pane_host(&anchor))),
                "Window or document changed."
            );
        }
        frame.controls.extend(resize);
        if !self.buttons {
            editor::observe(
                &answer,
                &anchor.window,
                &mut frame,
                self.editor_write.as_ref(),
            )?;
        }
        if let Some(pending) = self.transition.take() {
            self.focus = Some(pending.verify(&anchor, &frame, &answer)?);
        } else if let Some(name) = switch {
            ensure!(frame.continuous, "Missing source observer.");
            let offer =
                focus::Switch::offered(&anchor.window, name, frame.generation, &answer["switch"])?;
            frame.controls.push(offer.control());
            self.offered = Some(offer);
        }
        for (id, previous) in &self.counters {
            if references.contains_key(id) {
                ensure!(
                    counters.get(id) == Some(previous),
                    "Counter relationship changed."
                );
            }
        }
        self.counters.extend(counters);
        ensure!(self.counters.len() <= 1024, "Too many changing controls.");
        self.window = Some(anchor.window.window_id.into());
        if let Some(step) = read {
            let q = self
                .visual_query(&frame, step)
                .context("Switch scope changed.")?;
            let parent = q.container.id.clone();
            let proof = &answer["label_read"];
            ensure!(
                proof["parent_id"] == parent
                    && proof["generation"] == frame.generation
                    && proof["name"] == step.target.name,
                "Unverified switch scope."
            );
            let c = frame
                .controls
                .iter_mut()
                .find(|c| {
                    proof["identity"] == c.id
                        && c.role == "switch"
                        && c.enabled
                        && c.name.is_empty()
                        && c.parent == parent
                })
                .context("Missing verified switch.")?;
            c.name.clone_from(&step.target.name);
            c.visual = true;
            c.effect = Effect::Read;
        }
        self.anchor = Some(anchor);
        self.references = references;
        Ok(frame)
    }

    fn visual_query<'a>(&self, frame: &'a Frame, step: &'a Step) -> Option<VisualQuery<'a>> {
        // A picked selector still goes through a separate choice prompt.
        // Offer an icon only if the detector actually identified a rectangle
        // inside an independently selectable toolbar item. "This" is never
        // itself an OCR label or an instruction to click the sole match.
        let picked = step.target.role == "picked";
        let (role_filter, name) = if picked {
            ("tool", "Rectangle")
        } else {
            (step.target.role.as_str(), step.target.name.as_str())
        };
        if self.buttons
            || name.trim().is_empty()
            || !matches!(role_filter, "any" | "tool" | "tab" | "switch")
            || !matches!(
                step.op.as_str(),
                "read" | "wait_for" | "point" | "activate" | "select" | "select_tool"
            )
            || (!picked
                && frame.controls.iter().any(|c| {
                    (role_filter == "any" || c.role == role_filter)
                        && normalized(&c.name) == normalized(name)
                }))
        {
            return None;
        }
        // A missing label must leave exactly one independently identified
        // parent and operation. Never scan unrelated panels to find a hit.
        let mut groups = frame
            .controls
            .iter()
            .filter(|c| {
                c.name.is_empty()
                    && (picked || !c.within.is_empty())
                    && c.enabled
                    && c.bounds.is_some()
                    && (role_filter == "any" || c.role == role_filter)
                    && step
                        .target
                        .within
                        .as_ref()
                        .is_none_or(|v| normalized(v) == normalized(&c.within))
                    && ((matches!(c.role.as_str(), "tool" | "tab") && c.effect == Effect::Select)
                        || (c.role == "switch"
                            && matches!(step.op.as_str(), "read" | "wait_for" | "point")))
            })
            .map(|c| (&c.parent, &c.within, &c.role));
        let group = groups.next()?;
        if groups.any(|v| v != group) {
            return None;
        }
        let (parent_id, parent, role) = group;
        let container = frame
            .controls
            .iter()
            .find(|c| &c.id == parent_id && c.role == "group")?;
        if !picked && container.name != *parent {
            return None;
        }
        Some(VisualQuery {
            container,
            parent,
            role,
            name,
            picked,
        })
    }

    fn inspect_visual(&mut self, frame: &mut Frame, step: &Step, deadline: Instant) -> Result<()> {
        let Some(VisualQuery {
            container,
            parent,
            role,
            name,
            picked,
        }) = self.visual_query(frame, step)
        else {
            return Ok(());
        };
        let parent_id = container.id.clone();
        let (parent, role) = (parent.to_string(), role.to_string());
        let name = name.to_owned();
        let reply = self.controller.request_until(
            json!({"cmd":"inspect_visual","pid":self.pid,"observation":self.observation,
           "window_id":self.window,"generation":frame.generation,"name":name,
           "role":role,"read_only":step.op=="read" && role=="switch","parent_id":parent_id,"within":container.name,"picked":picked,"deadline_ns":monotonic_deadline(deadline)?}),
            deadline,
        )?;
        if reply["status"] != "match" || (picked && reply["icon"] != true) {
            return Ok(());
        }
        let item = frame
            .controls
            .iter_mut()
            .find(|c| {
                reply["identity"] == c.id
                    && c.parent == parent_id
                    && c.within == parent
                    && c.role == role
                    && c.enabled
                    && c.name.is_empty()
            })
            .context("Stale visual match.")?;
        ensure!(reply["handle"].as_u64().is_some(), "No visual binding.");
        item.visual = true;
        item.name = name;
        if item.role == "switch" {
            // OCR can corroborate an AX state read, never a setting change.
            item.effect = Effect::Read;
        } else {
            self.visual_handle = Some(reply["handle"].clone());
        }
        Ok(())
    }
}

impl Adapter for Planned {
    fn prepare_lookup(&mut self, step: &Step, deadline: Instant) -> Result<()> {
        if self.recognition_ready {
            return Ok(());
        }
        let Some(frame) = &self.latest else {
            return Ok(());
        };
        if self.visual_query(frame, step).is_none() {
            return Ok(());
        }
        let reply = self.controller.request_until(
            json!({"cmd":"prepare_visual","pid":self.pid,"window_id":self.window,
                   "observation":self.observation,"generation":frame.generation,
                   "deadline_ns":monotonic_deadline(deadline)?}),
            deadline,
        )?;
        ensure!(reply["prepared"] == true, "Recognition unavailable.");
        self.inline_read = reply["inline_read"] == true;
        self.recognition_ready = true;
        Ok(())
    }

    fn planner_image(
        &mut self,
        frame: &Frame,
        controls: &Value,
        deadline: Instant,
    ) -> Result<Option<String>> {
        self.masked_layout(frame, controls, deadline)
    }
    fn focus_change(&self) -> Option<(&Window, &Window)> {
        self.focus.as_ref().map(|(from, to)| (from, to))
    }
    fn guidance_window(&self, frame: &Frame) -> Option<&Window> {
        let window = &self.anchor.as_ref()?.window;
        (self.latest.as_ref() == Some(frame)
            && self.pid == window.pid
            && self.window == Some(u64::from(window.window_id))
            && frame.scope == focus::scope(window))
        .then_some(window)
    }
    fn supports(&self, step: &Step) -> bool {
        if self.buttons {
            return step.op == "activate" && step.target.role == "button";
        }
        if step.op == "switch_app" {
            return self.switches && step.target.role == "app" && step.expect.kind == "window";
        }
        if step.op == "set_text" {
            return editor::input(step).is_some();
        }
        if step.op == "maximize" {
            return maximize::requested(step);
        }
        if step.op == "scroll" {
            return scroll_direction(step).is_some();
        }
        if pointer::request(step) {
            return true;
        }
        if step.target.role == "selection" {
            return text_selection(step);
        }
        matches!(
            step.op.as_str(),
            "read"
                | "point"
                | "wait_for"
                | "set_state"
                | "draw_rectangle"
                | "select"
                | "select_tool"
                | "activate"
        ) && !matches!(step.target.role.as_str(), "link" | "page")
    }
    fn observe(
        &mut self,
        step: Option<&Step>,
        local_vision: bool,
        deadline: Instant,
    ) -> Result<Frame> {
        // The old observation only supplies a selector. The controller
        // binds and reads the entire current frame, including prior outcomes.
        let read = step.filter(|s| {
            local_vision
                && self.inline_read
                && s.op == "read"
                && s.target.role == "switch"
                && self
                    .latest
                    .as_ref()
                    .is_some_and(|f| f.continuous && self.visual_query(f, s).is_some())
        });
        let deadline = if read.is_some() {
            deadline.min(Instant::now() + std::time::Duration::from_millis(150))
        } else {
            deadline
        };
        let switch = step
            .filter(|s| s.op == "switch_app" && self.transition.is_none())
            .map(|s| s.target.name.as_str());
        let mut frame = self.snapshot(
            deadline,
            local_vision && !self.buttons && step.is_some_and(|s| s.op == "draw_rectangle"),
            step.filter(|_| !self.buttons),
            switch,
            read,
        )?;
        if local_vision
            && !self.inspection_only
            && read.is_none()
            && let Some(step) = step
        {
            self.inspect_visual(&mut frame, step, deadline)?;
        }
        self.latest = Some(frame.clone());
        Ok(frame)
    }
    fn dispatch(&mut self, permit: Permit) -> Result<Receipt> {
        if self.inspection_only || self.after_press {
            return Ok(Receipt::Rejected);
        }
        let Some(frame) = self.latest.take() else {
            return Ok(Receipt::Rejected);
        };
        let Some(control) = permit.control.as_ref() else {
            return Ok(Receipt::Rejected);
        };
        if !frame.continuous
            || frame.generation != permit.generation
            || frame.scope != permit.scope
            || !frame.controls.contains(control)
            || !control.enabled
            || (control.bounds.is_none() && control.effect != Effect::Switch)
            || (self.buttons && control.role != "button")
            || !self
                .used
                .insert((permit.session.clone(), permit.revision, permit.ordinal))
        {
            return Ok(Receipt::Rejected);
        }
        if control.effect == Effect::Switch {
            return self.activate(&permit, control);
        }
        let Some(reference) = self.references.get(&control.id) else {
            return Ok(Receipt::Rejected);
        };
        let mut action = match (control.effect, permit.step.op.as_str()) {
            (_, "move" | "right_click" | "double_click" | "drag") if !self.buttons => {
                let Some(action) = pointer::action(&frame, &permit.step, control, reference) else {
                    return Ok(Receipt::Rejected);
                };
                action
            }
            (Effect::Maximize, "maximize")
                if maximize::requested(&permit.step)
                    && reference == "c1"
                    && control.selected == Some(false)
                    && !control.visual =>
            {
                let Some([x, y, width, height]) = control.bounds else {
                    return Ok(Receipt::Rejected);
                };
                json!({"kind":"maximize","ref":reference,"bounds":{"x":x,"y":y,"width":width,"height":height}})
            }
            (Effect::Editor, "set_text")
                if !control.visual
                    && control.role == "editor"
                    && control.name == permit.step.target.name
                    && control.value.is_empty()
                    && self.editor_write.is_none() =>
            {
                let Some(value) = editor::input(&permit.step) else {
                    return Ok(Receipt::Rejected);
                };
                json!({"kind":"fill_editor","ref":reference,"value":value})
            }
            // The controller attests only delivery. Numeric, clear and
            // editing goals require independent evidence from a new frame.
            (Effect::Button, "activate")
                if !control.visual
                    && control.role == "button"
                    && control.counter.is_none()
                    && matches!(permit.step.target.role.as_str(), "button" | "any")
                    && normalized(&permit.step.target.name) == normalized(&control.name)
                    && match permit.step.expect.kind.as_str() {
                        "input_count" | "cleared" | "editor_opened" | "digit" | "appeared" => {
                            permit.step.value.is_none()
                        }
                        "numeric" => permit
                            .step
                            .value
                            .as_ref()
                            .is_some_and(|v| !v.is_empty() && v.len() <= 64),
                        _ => false,
                    }
                    && (permit.step.expect.target.is_some()
                        == (permit.step.expect.kind == "appeared"))
                    && permit.step.rect.is_none() =>
            {
                json!({"kind":"press","operation":"press_button","ref":reference})
            }
            (Effect::Scroll, "scroll")
                if !control.visual
                    && control.role == "scrollbar"
                    && control.name == permit.step.target.name
                    && control.counter.is_some() =>
            {
                let Some(direction) = scroll_direction(&permit.step) else {
                    return Ok(Receipt::Rejected);
                };
                json!({"kind":"scroll","ref":reference,"direction":direction,"from":control.counter})
            }
            (Effect::Press, "activate")
                if !control.visual
                    && permit.step.expect.kind == "counter_delta"
                    && control.counter.is_some() =>
            {
                json!({"kind":"press","operation":"press_increment_arrow","from":control.counter,"ref":reference})
            }
            (Effect::Press, "activate")
                if !control.visual
                    && permit.step.expect.kind == "input_count"
                    && control.counter.is_none() =>
            {
                // Only independent, literal presses can specialize to
                // input_count. Acknowledgement is not a verified scroll.
                json!({"kind":"press","operation":"press_scroll_arrow","ref":reference})
            }
            (Effect::Select, "select")
                if control.role == "selection"
                    && control.selected == Some(false)
                    && !control.visual
                    && text_selection(&permit.step)
                    && permit.step.target.name == control.name =>
            {
                json!({"kind":"select_range","ref":reference,"selection":control.name})
            }
            (Effect::Select, "activate" | "select" | "select_tool")
                if control.role != "selection" && control.selected == Some(false) =>
            {
                json!({"kind":"select","ref":reference})
            }
            (Effect::Draw, "draw_rectangle")
                if frame.canvas.is_some() && permit.step.rect.is_some() =>
            {
                json!({"kind":"draw_rectangle","ref":reference,"rect":permit.step.rect,"local_vision":control.visual})
            }
            (Effect::Setting, "set_state")
                if !control.visual
                    && matches!(control.value.as_str(), "on" | "off")
                    && matches!(permit.step.value.as_deref(), Some("on" | "off"))
                    && permit.step.value.as_deref() != Some(control.value.as_str()) =>
            {
                json!({"kind":"set_state","ref":reference,"value":permit.step.value})
            }
            _ => return Ok(Receipt::Rejected),
        };
        if control.visual && control.effect != Effect::Draw {
            let Some(handle) = self.visual_handle.take() else {
                return Ok(Receipt::Rejected);
            };
            action["handle"] = handle;
        }
        let inspect_after = action["kind"] == "press"
            && action["operation"] == "press_button"
            && permit.step.op == "activate"
            && permit.step.expect.kind == "appeared"
            && permit
                .step
                .expect
                .target
                .as_ref()
                .is_some_and(|t| t.role == "switch");
        let mut request = json!({"cmd":"act","pid":self.pid,"observation":self.observation,"window_id":self.window,
             "generation":permit.generation,"identity":control.id,"session":permit.session,
             "revision":permit.revision,"ordinal":permit.ordinal,"input":permit.hardware,"action":action});
        if inspect_after {
            request["inspect_after_press"] = json!(true);
        }
        if permit.check().is_err() {
            return Ok(Receipt::Rejected);
        }
        match self.controller.request_until(request, permit.deadline) {
            Ok(reply) if reply["dispatched"] == true => {
                self.after_press = inspect_after;
                self.editor_write = editor::Write::record(&permit);
                self.resizing = maximize::Pending::record(control, permit.generation);
                Ok(Receipt::Acknowledged)
            }
            Ok(reply) if reply["rejected_before_input"] == true => Ok(Receipt::Rejected),
            _ => Ok(Receipt::PossiblySent),
        }
    }
}

fn text_selection(step: &Step) -> bool {
    step.op == "select"
        && step.target.role == "selection"
        && matches!(step.target.name.as_str(), "all" | "start" | "end")
        && step.target.within.is_none()
        && step.expect.kind == "selected"
        && step.expect.target.is_none()
        && step.value.is_none()
        && step.rect.is_none()
}

fn scroll_direction(step: &Step) -> Option<&str> {
    let direction = step.value.as_deref()?;
    (step.op == "scroll"
        && step.target.role == "scrollbar"
        && step.expect.kind == "scrolled"
        && step.expect.target.is_none()
        && step.rect.is_none()
        && matches!(
            (step.target.name.as_str(), direction),
            ("vertical", "up" | "down") | ("horizontal", "left" | "right")
        ))
    .then_some(direction)
}

type Relations = HashMap<String, String>;

// This is an extra veto, never positive evidence of a harmless operation.
// A supported increment operation with conflicting context must stop too.
fn conflicting_effect(text: &str) -> bool {
    text.split(|ch: char| !ch.is_alphanumeric()).any(|word| {
        matches!(
            word.to_ascii_lowercase().as_str(),
            "send"
                | "submit"
                | "share"
                | "publish"
                | "buy"
                | "pay"
                | "delete"
                | "erase"
                | "remove"
                | "install"
                | "overwrite"
                | "transfer"
                | "allow"
                | "authorize"
        )
    })
}

fn inert_layout(node: &Value) -> bool {
    node["role"] == "AXGroup"
        && node["enabled"] == false
        && node["name"] == ""
        && (node["subrole"].is_null() || node["subrole"] == "")
        && (node["value"].is_null() || node["value"] == "")
        && node["operation"].is_null()
        && node["state"].is_null()
        && node["selected"].is_null()
        && (node["focused"].is_null() || node["focused"] == false)
        && (node["actions"].is_null() || node["actions"].as_array().is_some_and(Vec::is_empty))
}

fn decode(
    answer: &Value,
    pid: u32,
    expected: Option<u64>,
    buttons: bool,
) -> Result<(Anchor, Frame, Relations, Relations)> {
    let window = Window::deserialize(&answer["front_window"])
        .ok()
        .context("Missing native window.")?;
    ensure!(
        window.pid == pid
            && window.window_id > 0
            && window.launched > 0
            && expected.is_none_or(|id| id == u64::from(window.window_id))
            && !crate::privacy::blocked(&window.app_name, &window.bundle_id, &window.title)
            && !window.app_name.trim().is_empty()
            && window.app_name.len() <= 256
            && !window.app_name.chars().any(char::is_control),
        "Invalid or protected window."
    );
    let nodes = answer["outline"].as_array().context("Missing controls.")?;
    ensure!(
        answer["truncated"] == false && nodes.len() <= 512,
        "Incomplete inspection."
    );
    let title = verify_root(nodes, &window)?;
    ensure!(
        !crate::privacy::blocked(&window.app_name, &window.bundle_id, title),
        "Protected window."
    );
    let mut refs = HashMap::new();
    let mut by_id = HashMap::new();
    for node in nodes {
        let id = node["identity"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .context("Missing identity.")?;
        let reference = node["ref"].as_str().context("Missing reference.")?;
        ensure!(
            by_id.insert(id, node).is_none(),
            "Duplicate control identity."
        );
        refs.insert(id.to_owned(), reference.to_owned());
        ensure!(
            node["secure"] != true
                && node["incomplete_text"] != true
                && !["role", "subrole"].iter().any(|&k| node[k]
                    .as_str()
                    .is_some_and(|s| s.contains("Secure") || s.contains("Password")))
                && !["name", "value"]
                    .iter()
                    .any(|&k| node[k].as_str().is_some_and(crate::privacy::sensitive)),
            "Protected or incomplete surface."
        );
    }
    let root = nodes[0]["identity"].as_str().context("Missing root.")?;
    // AX can lazily materialize nested empty layout groups between
    // observations. Keep every ancestor of meaningful content, even an
    // unnamed group. Privacy and ancestry checks still cover every node.
    let mut contextual = HashSet::new();
    for child in nodes.iter().skip(1).filter(|node| !inert_layout(node)) {
        let mut parent = child["parent"].as_str();
        while let Some(id) = parent {
            if !contextual.insert(id) {
                break;
            }
            parent = by_id.get(id).and_then(|node| node["parent"].as_str());
        }
    }
    // Toolbars and native split-view outlines can be independent of
    // a search field. Never include a button embedded in the form itself.
    let has_form = nodes.iter().any(|n| {
        matches!(
            n["role"].as_str(),
            Some("AXTextField" | "AXComboBox" | "AXTextArea" | "AXWebArea" | "AXSheet")
        )
    });
    let mut controls = Vec::new();
    let mut canvas = None;
    let mut counters = HashMap::new();
    for node in nodes.iter().skip(1) {
        let id = node["identity"].as_str().context("Missing identity.")?;
        let parent = node["parent"].as_str().context("Missing parent.")?;
        let container = by_id.get(parent).context("Missing parent.")?;
        let mut ancestor = *container;
        let mut within = String::new();
        let mut toolbar = false;
        let mut outline_row = false;
        let mut outline = false;
        let mut split_outline = false;
        let mut critical_context = false;
        let mut embedded = false;
        for _ in 0..nodes.len() {
            if ancestor["identity"] == root {
                break;
            }
            toolbar |= ancestor["role"] == "AXToolbar";
            outline_row |= container["role"] == "AXCell" && ancestor["role"] == "AXRow";
            outline |= outline_row && ancestor["role"] == "AXOutline";
            split_outline |= outline && ancestor["role"] == "AXSplitGroup";
            if node["role"] == "AXButton" && !critical_context {
                critical_context = ["name", "value"].iter().any(|key| {
                    ancestor[key]
                        .as_str()
                        .is_some_and(crate::computer::plan::critical)
                });
            }
            embedded |= matches!(
                ancestor["role"].as_str(),
                Some("AXTextField" | "AXComboBox" | "AXTextArea" | "AXWebArea" | "AXSheet")
            );
            if within.is_empty() {
                within = ancestor["name"].as_str().unwrap_or_default().to_owned();
            }
            ancestor = by_id
                .get(ancestor["parent"].as_str().context("Invalid ancestor.")?)
                .context("Missing ancestor.")?;
        }
        ensure!(ancestor["identity"] == root, "Cyclic controls.");
        if inert_layout(node) && !contextual.contains(id) {
            continue;
        }
        let press = node["actions"]
            .as_array()
            .is_some_and(|acts| acts.iter().any(|a| a == "AXPress"));
        // A bare button, an AXIncrement operation on another element, or
        // a numeric label is not evidence of the requested button's effect.
        // The controller attests to the reciprocal AXIncrementButton link.
        let arrow = node["role"] == "AXButton"
            && node["subrole"] == "AXIncrementArrow"
            && press
            && container["enabled"] == true
            && !conflicting_effect(&within)
            && !conflicting_effect(node["name"].as_str().unwrap_or_default())
            && in_window(&container["bounds"], &window.bounds).is_some()
            && Bounds::deserialize(&container["bounds"])
                .ok()
                .is_some_and(|owner| in_window(&node["bounds"], &owner).is_some());
        if !buttons
            && node["role"] == "AXTable"
            && node["enabled"] == true
            && let Some(count) = node["row_count"].as_i64().filter(|n| (0..=512).contains(n))
            && let Some(selected) = node["selected_row"].as_str()
            && (selected.is_empty()
                || by_id
                    .get(selected)
                    .is_some_and(|row| row["role"] == "AXRow" && row["parent"] == id))
        {
            controls.push(Control {
                id: format!("collection-{id}"),
                parent: parent.into(),
                role: "collection".into(),
                value: selected.into(),
                counter: Some(count),
                effect: Effect::Read,
                ..Control::default()
            });
            if let Some(groups) = node["group_count"].as_i64()
                && groups > 0
                && groups <= count / 2
                && let Some(first) = node["after_group"].as_bool()
            {
                controls.push(Control {
                    id: format!("groups-{id}"),
                    parent: format!("collection-{id}"),
                    role: "row_groups".into(),
                    counter: Some(groups),
                    selected: Some(first),
                    effect: Effect::Read,
                    ..Control::default()
                });
            }
        }
        let mut counter = None;
        let mut value = String::new();
        let mut selected = None;
        let (role, effect) = match node["role"].as_str().unwrap_or_default() {
            "AXButton"
                if arrow
                    && container["role"] == "AXIncrementor"
                    && node["operation"] == "press_increment_arrow"
                    && node["counter"] == parent
                    && container["state"].as_i64().is_some_and(|n| n >= 0) =>
            {
                counter = container["state"].as_i64();
                counters.insert(id.to_owned(), parent.to_owned());
                ("button", Effect::Press)
            }
            "AXButton"
                if arrow
                    && container["role"] == "AXScrollBar"
                    && node["operation"] == "press_scroll_arrow"
                    && node["counter"].is_null() =>
            {
                ("button", Effect::Press)
            }
            "AXButton"
                if press
                    && !critical_context
                    && (!has_form || (!embedded && (toolbar || (!buttons && split_outline))))
                    && node["operation"] == "press_button"
                    && matches!(node["subrole"].as_str(), Some("" | "AXUnknown"))
                    && node["counter"].is_null()
                    && node["enabled"] == true
                    && node["name"]
                        .as_str()
                        .is_some_and(|name| !name.trim().is_empty()) =>
            {
                ("button", Effect::Button)
            }
            "AXButton" | "AXMenuButton" => ("button", Effect::Unknown),
            "AXRadioButton"
                if container["role"] == "AXTabGroup" || container["role"] == "AXToolbar" =>
            {
                selected = node["selected"].as_bool();
                (
                    if container["role"] == "AXTabGroup" {
                        "tab"
                    } else {
                        "tool"
                    },
                    if press && selected.is_some() {
                        Effect::Select
                    } else {
                        Effect::Unknown
                    },
                )
            }
            "AXSwitch" | "AXCheckBox" => {
                value = match node["state"].as_i64() {
                    Some(0) => "off",
                    Some(1) => "on",
                    Some(2) => "mixed",
                    _ => "",
                }
                .into();
                (
                    "switch",
                    if press && matches!(value.as_str(), "on" | "off") {
                        Effect::Setting
                    } else {
                        Effect::Read
                    },
                )
            }
            "AXLayoutArea" if !buttons && node["drawing"].is_object() => {
                let drawing = &node["drawing"];
                ensure!(
                    canvas.is_none()
                        && drawing["complete"] == true
                        && drawing["tool"] == "rectangle"
                        && answer["document_id"]
                            .as_str()
                            .is_some_and(|d| !d.is_empty()),
                    "Unknown drawing capability."
                );
                let bounds = <[i32; 4]>::deserialize(&drawing["bounds"])
                    .ok()
                    .context("Missing drawing bounds.")?;
                ensure!(
                    in_window(&node["bounds"], &window.bounds) == Some(bounds),
                    "Inconsistent drawing geometry."
                );
                canvas = Some(Canvas {
                    bounds,
                    bitmap: false,
                    tool: "rectangle".into(),
                    complete: true,
                    pixels: None,
                    transform: drawing["transform"]
                        .as_str()
                        .context("No transform.")?
                        .to_owned(),
                    objects: Vec::<[i32; 4]>::deserialize(&drawing["objects"])
                        .ok()
                        .context("Missing object set.")?,
                });
                ("canvas", Effect::Draw)
            }
            "AXSlider"
                if !buttons
                    && node["enabled"] == true
                    && node["operation"] == "adjust_slider"
                    && node["state"]
                        .as_i64()
                        .is_some_and(|p| (0..=1_000_000).contains(&p)) =>
            {
                counter = node["state"].as_i64();
                ("slider", Effect::Slider)
            }
            "AXSlider" if !buttons && node["enabled"] == true => ("slider", Effect::Read),
            "AXTextField" | "AXTextArea"
                if !buttons
                    && node["enabled"] == true
                    && node["operation"] == "pointer_text"
                    && node["secure"] == false
                    && node["value"].is_null()
                    && node["name"].as_str().is_some_and(|v| !v.trim().is_empty()) =>
            {
                ("field", Effect::Read)
            }
            "AXTextField" | "AXTextArea"
                if !buttons
                    && node["operation"] == "select_range"
                    && matches!(node["selection"].as_str(), Some("all" | "start" | "end"))
                    && node["focused"] == true
                    && node["enabled"] == true
                    && node["secure"] == false
                    && node["value"].is_null()
                    && node["selected"].is_boolean() =>
            {
                selected = node["selected"].as_bool();
                ("selection", Effect::Select)
            }
            "AXTextArea"
                if !buttons
                    && ((node["focused_empty"] == true && node["focused"] == true)
                        || (node["empty_editor"] == true && node["focused"] == false))
                    && node["enabled"] == true
                    && node["secure"] == false
                    && node["value"].is_null()
                    && !embedded =>
            {
                // A read-only proof. It cannot be used as an input address.
                value = "empty".into();
                (
                    if node["focused"] == true {
                        "editing"
                    } else {
                        "editable"
                    },
                    Effect::Read,
                )
            }
            "AXScrollBar"
                if !buttons
                    && node["operation"] == "scroll"
                    && node["enabled"] == true
                    && matches!(node["axis"].as_str(), Some("vertical" | "horizontal"))
                    && node["state"]
                        .as_i64()
                        .is_some_and(|n| (0..=1_000_000).contains(&n)) =>
            {
                counter = node["state"].as_i64();
                ("scrollbar", Effect::Scroll)
            }
            "AXStaticText" => {
                value = node["value"].as_str().unwrap_or_default().to_owned();
                ("text", Effect::Read)
            }
            "AXHeading" => ("heading", Effect::Read),
            "AXTabGroup" | "AXGroup" | "AXToolbar" | "AXRadioGroup" => ("group", Effect::Read),
            _ => continue,
        };
        if buttons && role != "button" {
            continue;
        }
        let Some(bounds) = in_window(&node["bounds"], &window.bounds) else {
            continue;
        };
        controls.push(Control {
            id: if matches!(role, "editing" | "editable") {
                format!("editing-{id}")
            } else {
                id.to_owned()
            },
            parent: parent.to_owned(),
            within,
            role: role.into(),
            name: if role == "selection" {
                node["selection"].as_str().unwrap_or_default()
            } else if role == "scrollbar" {
                node["axis"].as_str().unwrap_or_default()
            } else if matches!(role, "editing" | "editable") {
                ""
            } else if role == "canvas" && node["name"].as_str().is_none_or(str::is_empty) {
                "canvas"
            } else {
                node["name"].as_str().unwrap_or_default()
            }
            .to_owned(),
            value,
            enabled: node["enabled"] == true || effect == Effect::Read,
            selected,
            counter,
            visual: effect == Effect::Draw && node["drawing"]["visual"] == true,
            effect,
            bounds: Some(bounds),
            ..Control::default()
        });
    }
    // Opening an editor is possible only via an attested button. A
    // populated, hidden or unreadable buffer can become blank and focused.
    // Remember its identity without exporting text or an input address.
    if !buttons && controls.iter().any(|c| c.effect == Effect::Button) {
        for area in nodes.iter().filter(|node| node["role"] == "AXTextArea") {
            let id = format!(
                "editing-{}",
                area["identity"]
                    .as_str()
                    .context("Missing editor identity.")?
            );
            if !controls.iter().any(|c| c.id == id) {
                controls.push(Control {
                    id,
                    parent: area["parent"]
                        .as_str()
                        .context("Missing editor parent.")?
                        .to_owned(),
                    role: "editor_identity".into(),
                    effect: Effect::Read,
                    ..Control::default()
                });
            }
        }
    }
    let frame = Frame {
        scope: focus::scope(&window),
        generation: answer["generation"]
            .as_u64()
            .filter(|n| *n > 0)
            .context("Missing scope generation.")?,
        continuous: answer["continuous"] == true,
        controls,
        canvas,
        ..Frame::default()
    };
    let anchor = Anchor {
        window,
        root: root.into(),
        document: answer["document_id"].as_str().map(str::to_owned),
    };
    Ok((anchor, frame, refs, counters))
}

fn in_window(node: &Value, frame: &Bounds) -> Option<[i32; 4]> {
    let b = Bounds::deserialize(node).ok()?;
    if !(b.width >= 1.
        && b.height >= 1.
        && b.x >= frame.x
        && b.y >= frame.y
        && b.x + b.width <= frame.x + frame.width
        && b.y + b.height <= frame.y + frame.height)
    {
        return None;
    }
    Some([b.x, b.y, b.width, b.height].map(|v| v.round() as i32))
}

#[cfg(test)]
mod tests;
