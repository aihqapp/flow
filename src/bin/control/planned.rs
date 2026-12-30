//! Protocol 2 dispatch. A retained element is the only input address.
//! The controller repeats all identity checks immediately before posting.
use super::{
    InputStamp, Node, Result, Session, Snapshot,
    observer::{self, Scope},
    pid,
    revoke::{Dispatch, Listener},
    visual::{self, Candidate},
    window_id,
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(super) mod editor;
mod maximize;
mod pointer;
mod scroll;
mod selection;

#[derive(Default)]
pub(super) struct PlanState {
    pub(super) listener: Option<Listener>,
    scope: Option<Scope>,
    reviewer: Option<i32>,
    candidate: Option<super::focus::Candidate>,
    verify_front: bool,
    layout_requested: bool,
    prepared: Option<super::capture::Prepared>,
    ids: Vec<String>,
    facts: Vec<Facts>,
    generation: u64,
    observation: u64,
    session: Option<String>,
    revision: u64,
    consumed: HashSet<(u64, u64)>,
    visual: Option<Candidate>,
    drawing: Option<(usize, Value)>,
    proof: Option<super::drawing::Proof>,
    editor: Option<editor::Proof>,
    maximize: Option<super::Bounds>,
    opaque_editor: bool,
    inspection: Option<Inspection>,
    pointer: std::collections::HashMap<usize, pointer::Target>,
    selection: Option<selection::Selection>,
}

// Acknowledged press followed by one bounded, read-only inspection.
// Keep the input and observer stamps from before the press. Never issue
// another action handle from an inspection, even if the title is unchanged.
struct Inspection {
    input: InputStamp,
    titles: u64,
    generation: u64,
    until: Instant,
}

impl Inspection {
    fn active(&self) -> Result<()> {
        self.input.check()?;
        if Instant::now() >= self.until {
            return Err("expired_inspection");
        }
        Ok(())
    }

    // A pane may rename the window partway through its first AX walk.
    // Discard that inconsistent observation. Retry only the read, and
    // require the retained root and every notification to match afterward.
    fn read<T>(mut observe: impl FnMut() -> Result<T>) -> Result<T> {
        for attempt in 0..3 {
            match observe() {
                Err("target_changed") if attempt < 2 => continue,
                result => return result,
            }
        }
        Err("target_changed")
    }
}

fn inspect_switches(
    state: Snapshot,
    scope: &Scope,
    ids: &[String],
    prior: Option<&Inspection>,
) -> Result<Value> {
    let check = || {
        if let Some(prior) = prior {
            let current = scope.check_inspection(&state, prior.titles, prior.generation)?;
            prior.active()?;
            Ok(current)
        } else {
            state.front()?;
            state.check()?;
            scope.check(&state)
        }
    };
    let generation = check()?;
    let mut outline = Vec::new();
    for (i, node) in state.nodes.iter().enumerate() {
        // Preserve ancestry for matching and modal checks. An inspection
        // returns no editable text, other field values or action handles.
        let mut item = json!({"role":node.role,"subrole":node.subrole,"ref":node.reference,
            "identity":&ids[i],"parent":state.parents[i].map(|key| &ids[key]),
            "name":"","enabled":false,"actions":[]});
        if i == 0 || (!node.hidden && node.role == "AXGroup") {
            item["name"] = json!(node.name);
            item["bounds"] = json!(node.bounds);
        } else if matches!(node.role.as_str(), "AXSwitch" | "AXCheckBox") && !node.hidden {
            item["name"] = json!(node.name);
            item["bounds"] = json!(node.bounds);
            item["enabled"] = json!(node.enabled);
            item["state"] = json!(state.elements[i].numeric_state("AXValue")?);
        }
        outline.push(item);
    }
    if check()? != generation {
        return Err("scope_changed");
    }
    Ok(
        json!({"front_window":state.window,"outline":outline,"generation":generation,
        "switch_inspection":true,"after_press":prior.is_some(),"frontmost":true,
        "continuous":scope.continuous(),"truncated":false,"layout_complete":false,
        "document_id":scope.document_id()}),
    )
}

#[derive(Clone, Default, PartialEq)]
struct Facts {
    actions: Vec<String>,
    state: Option<i64>,
    selected: Option<bool>,
    arrow: Option<Arrow>,
    editor: bool,
    axis: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum Arrow {
    Stepper { count: i64, max: i64 },
    Scroll,
}

impl Arrow {
    fn operation(self) -> &'static str {
        match self {
            Self::Stepper { .. } => "press_increment_arrow",
            Self::Scroll => "press_scroll_arrow",
        }
    }

    fn matches(self, action: &Value, parent_value: Option<i64>) -> bool {
        action["operation"] == self.operation()
            && match self {
                Self::Stepper { count, max } => {
                    count < max && parent_value == Some(count) && action["from"] == count
                }
                Self::Scroll => action["from"].is_null(),
            }
    }
}

impl Facts {
    fn read(state: &Snapshot, index: usize) -> Result<Self> {
        let node = &state.nodes[index];
        let role = node.role.as_str();
        let target = &state.elements[index];
        if let Some((axis, position)) = scroll::position(state, index) {
            return Ok(Self {
                axis: Some(axis),
                state: Some(position),
                ..Self::default()
            });
        }
        if role == "AXTextArea" {
            return Ok(Self {
                editor: editor::attested(state, index),
                ..Self::default()
            });
        }
        if Self::ordinary_button(node) {
            // Only attest an input capability here. Its effect and review
            // still have to be established by the caller.
            return Ok(Self {
                actions: target.actions().unwrap_or_default(),
                ..Self::default()
            });
        }
        if !node.secure && role == "AXButton" && node.subrole == "AXIncrementArrow" {
            let Some(parent) = state.parents[index] else {
                return Ok(Self::default());
            };
            let owner = &state.elements[parent];
            let container = &state.nodes[parent];
            // Require the typed relationship in both directions. A button
            // label, linked text, or AXPress alone cannot establish intent.
            if !container.enabled
                || owner.flag("AXHidden")
                || !container
                    .bounds
                    .zip(node.bounds)
                    .is_some_and(|(p, b)| p.contains(b))
                || target.element("AXParent").as_ref() != Some(owner)
                || owner.element("AXIncrementButton").as_ref() != Some(target)
            {
                return Ok(Self::default());
            }
            let arrow = match container.role.as_str() {
                "AXIncrementor" if owner.integer("AXValueIncrement")? == Some(1) => owner
                    .integer("AXValue")?
                    .zip(owner.integer("AXMaxValue")?)
                    .filter(|(count, max)| *count >= 0 && count <= max)
                    .map(|(count, max)| Arrow::Stepper { count, max }),
                "AXScrollBar" => Some(Arrow::Scroll),
                _ => None,
            };
            return Ok(Self {
                actions: target.actions()?,
                arrow,
                ..Self::default()
            });
        }
        if node.secure
            || !matches!(
                role,
                "AXIncrementor" | "AXRadioButton" | "AXSwitch" | "AXCheckBox" | "AXLayoutArea"
            )
        {
            return Ok(Self::default());
        }
        if role == "AXIncrementor" {
            return Ok(Self {
                state: target.integer("AXValue")?,
                ..Self::default()
            });
        }
        let actions = target.actions()?;
        let value = target.numeric_state("AXValue")?;
        let selected = match target.numeric_state("AXSelected")?.or(value) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        };
        Ok(Self {
            actions,
            state: value,
            selected,
            arrow: None,
            editor: false,
            axis: None,
        })
    }

    fn pressable(&self) -> bool {
        self.actions.iter().any(|a| a == "AXPress")
    }

    fn ordinary_button(node: &Node) -> bool {
        node.role == "AXButton"
            && matches!(node.subrole.as_str(), "" | "AXUnknown")
            && node.enabled
            && !node.secure
            && !node.incomplete_text
            && node.bounds.is_some_and(|b| b.width > 0. && b.height > 0.)
            && !node.name.trim().is_empty()
            && node.name.len() <= 256
            && !node.name.chars().any(char::is_control)
            && !crate::privacy::blocked("Control", "", &node.name)
    }

    fn can_press_button(&self, node: &Node) -> bool {
        self.arrow.is_none() && Self::ordinary_button(node) && self.pressable()
    }

    fn matches_press(&self, node: &Node, action: &Value, parent_value: Option<i64>) -> bool {
        match self.arrow {
            Some(arrow) => {
                node.role == "AXButton" && self.pressable() && arrow.matches(action, parent_value)
            }
            None => {
                self.can_press_button(node)
                    && action["operation"] == "press_button"
                    && action.get("from").is_none()
            }
        }
    }
}

pub(super) fn deadline(r: &Value) -> Result<Instant> {
    let ns = r["deadline_ns"].as_u64().ok_or("no_deadline")?;
    let start = Instant::now();
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the helper used the identical clock and a checked absolute deadline.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) } != 0 {
        return Err("clock_unavailable");
    }
    let left = ns
        .checked_sub(now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64)
        .ok_or("expired")?;
    let budget = if r["cmd"] == "prepare_visual" {
        crate::visual::PREPARATION
    } else {
        Duration::from_secs(4)
    };
    Ok(start + Duration::from_nanos(left).min(budget))
}

impl Session {
    pub fn interruptible(fd: i32) -> std::io::Result<Self> {
        let mut session = Session::default();
        session.planned.listener = Some(Listener::inherited(fd)?);
        Ok(session)
    }
    pub fn pump(&self) -> Result<()> {
        if self.planned.scope.is_some() {
            observer::drain()?;
        }
        Ok(())
    }

    pub(super) fn plan_request(&mut self, r: &Value, cmd: &str) -> Result<Value> {
        let pid = pid(r)?;
        let id = r.get("window_id").map(|_| window_id(r)).transpose()?;
        if cmd == "ax_snapshot" {
            let lookup = Instant::now() + Duration::from_millis(150);
            let mut proof = self.planned.proof.take();
            self.last = None;
            self.planned.visual = None;
            self.planned.drawing = None;
            self.planned.maximize = None;
            self.planned.selection = None;
            self.planned.pointer.clear();
            let window_only = r["maximize"] == true;
            if window_only
                && (r.get("label_read").is_some()
                    || r.get("switch_app").is_some()
                    || r["draw_pixels"] == true)
            {
                return Err("incompatible_observation");
            }
            let reviewer = r["reviewer"]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .filter(|n| *n > 1)
                .ok_or("invalid_reviewer")?;
            if self.planned.scope.is_none() {
                self.planned.scope = Some(Scope::attach(pid, id, reviewer)?);
                self.planned.reviewer = Some(reviewer);
            } else if self.planned.reviewer != Some(reviewer) {
                return Err("reviewer_changed");
            }
            let scope = self.planned.scope.as_ref().ok_or("scope_required")?;
            let after_press = r["after_press"] == true;
            if !after_press {
                self.planned.inspection = None;
            }
            let inspect = r["inspect_switch"] == true;
            if after_press && (!inspect || self.planned.inspection.is_none()) {
                return Err("missing_inspection");
            }
            if inspect
                && (window_only
                    || [
                        "draw_pixels",
                        "switch_app",
                        "label_read",
                        "selection",
                        "pointer",
                        "point_only",
                    ]
                    .iter()
                    .any(|key| r.get(key).is_some()))
            {
                return Err("incompatible_observation");
            }
            let preflight = r
                .get("label_read")
                .map(|_| super::capture::Preflight::start())
                .transpose()?;
            if let Some(prior) = &self.planned.inspection {
                let state = Inspection::read(|| {
                    prior.active()?;
                    Snapshot::read_switches(pid, id)
                })?;
                let ids = self.identities.update(&state.elements);
                return inspect_switches(state, scope, &ids, Some(prior));
            }
            let mut state = match Snapshot::read_outline(pid, id, 512, window_only) {
                Err("target_changed") if inspect => {
                    let state = Snapshot::read_switches(pid, id)?;
                    let ids = self.identities.update(&state.elements);
                    return inspect_switches(state, scope, &ids, None);
                }
                other => other?,
            };
            // An optional editor description may be unreadable while its
            // value and every control in the toolbar remain independently
            // verifiable. Keep this observation out of all pixel paths.
            let mut opaque_editor = false;
            if !window_only
                && r["draw_pixels"] != true
                && r.get("label_read").is_none()
                && r.get("switch_app").is_none()
            {
                for (node, element) in state.nodes.iter_mut().zip(&state.elements) {
                    opaque_editor |= editor::omit_missing_description(node, element)?;
                }
            }
            let unresolved_group = state
                .nodes
                .iter()
                .any(|node| node.subrole == "UnresolvedGroup");
            if state.unsafe_outline()
                || (unresolved_group && (r["draw_pixels"] == true || r.get("label_read").is_some()))
            {
                return Err("protected_or_incomplete");
            }
            self.planned.opaque_editor = opaque_editor;
            let labels_only = opaque_editor && r["point_only"] == true;
            let generation = scope.check(&state)?;
            if generation != self.planned.generation || !scope.continuous() {
                self.planned.prepared = None;
            }
            let ids = self.identities.update(&state.elements);
            let mut facts: Vec<Facts> = Vec::with_capacity(ids.len());
            let mut outline = Vec::with_capacity(ids.len());
            for (index, node) in state.nodes.iter().enumerate() {
                let evidence = Facts::read(&state, index)?;
                let mut item = json!(node);
                item["identity"] = json!(ids[index]);
                item["parent"] = json!(state.parents[index].map(|key| &ids[key]));
                item["state"] = json!(evidence.state);
                item["selected"] = json!(evidence.selected);
                item["actions"] = json!(evidence.actions);
                if let Some(axis) = evidence.axis {
                    item["operation"] = json!("scroll");
                    item["axis"] = json!(axis);
                }
                if let Some(arrow) = evidence.arrow {
                    item["operation"] = json!(arrow.operation());
                    if let Arrow::Stepper { count, max } = arrow {
                        // Snapshot traversal visits each parent before its children.
                        // Reject an inconsistent read, including during verification.
                        let parent = state.parents[index].ok_or("invalid_parent")?;
                        if facts.get(parent).and_then(|p| p.state) != Some(count) {
                            return Err("counter_changed");
                        }
                        if count >= max {
                            item["enabled"] = json!(false);
                        }
                        item["counter"] = item["parent"].clone();
                    }
                }
                if node.hidden {
                    item["enabled"] = json!(false);
                    item["bounds"] = Value::Null;
                } else if evidence.can_press_button(node) {
                    item["operation"] = json!("press_button");
                }
                // Editing buffers and selections are unrelated to supported
                // native readbacks. Keep their contents in the controller.
                let editor_status =
                    if evidence.editor && scope.continuous() && item["enabled"] == true {
                        editor::status(
                            &ids[index],
                            generation,
                            &node.value,
                            self.planned.editor.as_ref(),
                        )
                    } else {
                        None
                    };
                editor::redact(&mut item, node, editor_status);
                if let Some(name) = r["selection"].as_str()
                    && scope.continuous()
                    && item["enabled"] == true
                    && let Some(selection) = selection::Selection::observe(&state, index, name)
                {
                    if self.planned.selection.is_some() {
                        return Err("ambiguous_selection");
                    }
                    item["operation"] = json!("select_range");
                    item["selection"] = json!(selection.name);
                    item["selected"] = json!(selection.selected());
                    self.planned.selection = Some(selection);
                }
                if scope.continuous()
                    && let Some(query) = r.get("pointer")
                    && let Some(target) = pointer::Target::query(&state, index, query, &mut item)
                {
                    self.planned.pointer.insert(index, target);
                }
                if editor_status.is_some() && scope.document_id().is_none() {
                    // Bind untitled buffers to the retained root and editor.
                    item["untitled_editor"] = json!(true);
                }
                if scope.continuous()
                    && item["enabled"] == true
                    && editor::blank_editor(&state, index)
                {
                    item[if node.focused {
                        "focused_empty"
                    } else {
                        "empty_editor"
                    }] = json!(true);
                }
                if node.role == "AXTable"
                    && item["enabled"] == true
                    && scope.continuous()
                    && !state.truncated
                {
                    editor::collection(&state, index, &ids, &mut item);
                }
                if !opaque_editor
                    && node.role == "AXLayoutArea"
                    && scope.continuous()
                    && let Ok(drawing) = state.drawing(index)
                {
                    if drawing["sparse"] == true {
                        if r["draw_pixels"] != true {
                            facts.push(evidence);
                            outline.push(item);
                            continue;
                        }
                        let (next, result) = super::drawing::inspect(
                            &state,
                            index,
                            &drawing,
                            (ids[index].clone(), generation),
                            proof.take(),
                            lookup.min(deadline(r)?),
                        )?;
                        self.planned.proof = Some(next);
                        item["drawing"] = result;
                    } else {
                        if proof.is_some() {
                            return Err("proof_source_changed");
                        }
                        item["drawing"] = drawing.clone();
                    }
                    self.planned.drawing = Some((index, drawing));
                }
                facts.push(evidence);
                outline.push(item);
            }
            if proof.is_some() && r["draw_pixels"] == true {
                return Err("canvas_coverage_lost");
            }
            if scope.check(&state)? != generation {
                return Err("scope_changed");
            }
            let mut result = json!({"front_window":state.window,"outline":outline,
                "truncated":false,"generation":generation,"continuous":scope.continuous(),
                "layout_complete":!window_only && !opaque_editor && !unresolved_group && super::layout::complete(&state.nodes,&state.parents),
                "document_id":scope.document_id()});
            if self.planned.verify_front {
                state.front()?;
                result["frontmost"] = json!(true);
                self.planned.verify_front = false;
            }
            if window_only {
                if !scope.continuous() {
                    return Err("observer_unavailable");
                }
                let frame = maximize::offer(&state)?;
                if scope.check(&state)? != generation {
                    return Err("scope_changed");
                }
                self.planned.maximize = Some(frame);
                result["maximize"] = json!({"bounds":frame});
                result["frontmost"] = json!(true);
                // The window observation is complete, but it is never a
                // screened tree for capture, targeting or visual evidence.
                state.truncated = true;
            }
            let prior = self.planned.candidate.take();
            if let Some(name) = r["switch_app"].as_str() {
                if !scope.continuous() || r["draw_pixels"] == true {
                    return Err("switch_unavailable");
                }
                let handle = r["id"].as_u64().ok_or("invalid_observation")?;
                let (candidate, offer) = super::focus::Candidate::prepare(
                    prior, name, reviewer, &state, generation, handle,
                )?;
                if scope.check(&state)? != generation {
                    return Err("scope_changed");
                }
                self.planned.candidate = Some(candidate);
                result["switch"] = offer;
            }
            if let Some(label) = r.get("label_read") {
                let until = lookup.min(deadline(r)?);
                if !scope.continuous()
                    || r["draw_pixels"] == true
                    || !r["switch_app"].is_null()
                    || generation != self.planned.generation
                    || label["generation"] != generation
                    || label["observation"] != self.planned.observation
                    || Instant::now() >= until
                {
                    return Err("stale_visual_read");
                }
                let parent = ids
                    .iter()
                    .position(|id| label["parent_id"] == *id)
                    .ok_or("invalid_parent")?;
                let mut switches = state.nodes.iter().enumerate().filter(|(i, n)| {
                    state.parents[*i] == Some(parent)
                        && n.name.is_empty()
                        && n.enabled
                        && matches!(n.role.as_str(), "AXCheckBox" | "AXSwitch")
                });
                let (index, _) = switches.next().ok_or("missing_switch")?;
                if switches.next().is_some()
                    || state.nodes.iter().any(|n| {
                        matches!(n.role.as_str(), "AXSwitch" | "AXCheckBox")
                            && crate::visual::normalized(&n.name)
                                == crate::visual::normalized(
                                    label["name"].as_str().unwrap_or_default(),
                                )
                    })
                {
                    return Err("ambiguous_switch");
                }
                let value = facts[index].state.ok_or("unknown_switch")?;
                let request = json!({"id":r["id"],"name":label["name"],"within":label["within"],
                    "role":"switch","read_only":true});
                let candidate = visual::inspect(
                    &state,
                    &request,
                    parent,
                    until,
                    Some((value, preflight.ok_or("missing_preflight")?)),
                    self.planned.prepared.as_ref(),
                )?
                .ok_or("no_label")?;
                if candidate.index != index
                    || scope.check(&state)? != generation
                    || facts
                        .iter()
                        .enumerate()
                        .any(|(i, f)| Facts::read(&state, i).as_ref() != Ok(f))
                    || Instant::now() >= until
                {
                    return Err("changed_switch_scope");
                }
                result["label_read"] = json!({"parent_id":ids[parent],"identity":ids[index],
                    "name":label["name"],"generation":generation});
            }
            if labels_only {
                state.front()?;
                result["layout_complete"] = json!(false);
                result["frontmost"] = json!(true);
                // self.last is empty, so even a forged dispatch or capture
                // must first acquire a fresh complete observation.
                return Ok(result);
            }
            self.planned.facts = facts;
            self.planned.ids = ids;
            self.planned.generation = generation;
            self.planned.observation = r["id"].as_u64().ok_or("invalid_observation")?;
            self.last = Some(state);
            return Ok(result);
        }
        let state = self.last.take().ok_or("snapshot_required")?;
        let plan = &mut self.planned;
        if plan.opaque_editor
            && (cmd != "act"
                || !matches!(
                    r["action"]["kind"].as_str(),
                    Some(
                        "press"
                            | "scroll"
                            | "fill_editor"
                            | "select_range"
                            | "move"
                            | "right_click"
                            | "double_click"
                            | "drag"
                    )
                ))
        {
            return Err("incomplete_editor");
        }
        if state.truncated
            && (cmd != "act" || r["action"]["kind"] != "maximize" || plan.maximize.is_none())
        {
            return Err("window_only");
        }
        let scope = plan.scope.as_ref().ok_or("scope_required")?;
        state.check()?;
        if pid != state.window.pid
            || id != Some(state.window.window_id)
            || r["observation"] != plan.observation
            || r["generation"] != plan.generation
            || scope.check(&state)? != plan.generation
        {
            return Err("scope_changed");
        }
        if cmd == "planner_image" {
            if !scope.continuous()
                || plan.layout_requested
                || plan.candidate.is_some()
                || plan.visual.is_some()
                || plan.drawing.is_some()
                || plan.proof.is_some()
            {
                return Err("layout_unavailable");
            }
            plan.layout_requested = true;
            let result = super::layout::image(&state, &plan.ids, r, deadline(r)?)?;
            if scope.check(&state)? != plan.generation {
                return Err("scope_changed");
            }
            self.last = Some(state);
            return Ok(result);
        }
        if cmd == "prepare_visual" {
            // No screen capture or target bytes during cold initialization.
            if !state.nodes.iter().any(|node| {
                node.name.is_empty()
                    && node.enabled
                    && matches!(
                        node.role.as_str(),
                        "AXRadioButton" | "AXSwitch" | "AXCheckBox"
                    )
            }) {
                return Err("no_sparse_control");
            }
            let until = deadline(r)?;
            let prepared = super::capture::prepare_labels(&state.window, until)?;
            if scope.check(&state)? != plan.generation || Instant::now() >= until {
                return Err("scope_changed");
            }
            if scope.continuous() {
                plan.prepared = prepared;
            }
            self.last = Some(state);
            return Ok(json!({"prepared":true,"inline_read":scope.continuous()}));
        }
        if cmd == "inspect_visual" {
            let parent = plan
                .ids
                .iter()
                .position(|id| r["parent_id"] == *id)
                .ok_or("invalid_parent")?;
            let candidate = visual::inspect(
                &state,
                r,
                parent,
                deadline(r)?,
                None,
                plan.prepared.as_ref(),
            )?;
            let result = if let Some(candidate) = candidate {
                if Facts::read(&state, candidate.index)? != plan.facts[candidate.index]
                    || scope.check(&state)? != plan.generation
                {
                    return Err("scope_changed");
                }
                let item = json!({"status":"match","identity":plan.ids[candidate.index],"handle":candidate.handle,"icon":candidate.icon});
                plan.visual = Some(candidate);
                item
            } else {
                json!({"status":"no_match"})
            };
            self.last = Some(state);
            return Ok(result);
        }
        if cmd != "act" || !scope.continuous() {
            return Err("unsupported_operation");
        }
        let session = r["session"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .ok_or("invalid_session")?;
        let revision = r["revision"].as_u64().ok_or("invalid_revision")?;
        let ordinal = r["ordinal"]
            .as_u64()
            .filter(|n| *n <= 32)
            .ok_or("invalid_ordinal")?;
        if plan.session.as_deref().is_some_and(|s| s != session)
            || revision < plan.revision
            || plan.consumed.len() >= 32
            || !plan.consumed.insert((revision, ordinal))
        {
            return Err("consumed_permit");
        }
        plan.session = Some(session.to_string());
        plan.revision = revision;
        let listener = plan.listener.as_ref().ok_or("interrupt_required")?;
        let mut dispatch = listener.begin(r["id"].as_u64().ok_or("invalid_id")?, deadline(r)?)?;
        let input: InputStamp =
            serde_json::from_value(r["input"].clone()).map_err(|_| "invalid_input_stamp")?;
        let action = &r["action"];
        plan.editor = None;
        if action["kind"] == "maximize" {
            let expected = plan.maximize.take().ok_or("unbound_geometry")?;
            if plan.visual.is_some()
                || !maximize::requested(action, expected)
                || plan.ids.first().is_none_or(|id| r["identity"] != *id)
                || action["ref"] != state.nodes[0].reference
                || Node::read(&state.root, 0)? != state.nodes[0]
            {
                return Err("geometry_changed");
            }
            let scope = plan.scope.as_mut().ok_or("scope_required")?;
            maximize::apply(
                state,
                scope,
                expected,
                plan.generation,
                input,
                &mut dispatch,
            )?;
            plan.prepared = None;
            plan.proof = None;
            plan.candidate = None;
            plan.drawing = None;
            return Ok(json!({"dispatched":true}));
        }
        if action["kind"] == "switch_app" {
            let candidate = plan.candidate.take().ok_or("missing_destination")?;
            let next = candidate.activate(r, &state, scope, input, &mut dispatch)?;
            plan.prepared = None;
            plan.scope = Some(next);
            plan.verify_front = true;
            plan.drawing = None;
            plan.proof = None;
            plan.visual = None;
            plan.ids.clear();
            plan.facts.clear();
            self.identities.previous.clear();
            return Ok(json!({"dispatched":true}));
        }
        let pointer_action = matches!(
            action["kind"].as_str(),
            Some("move" | "right_click" | "double_click" | "drag")
        );
        let target = state.checked_reference(&action["ref"], plan.opaque_editor, pointer_action)?;
        let index = plan
            .ids
            .iter()
            .position(|id| r["identity"] == *id)
            .ok_or("invalid_identity")?;
        if &state.elements[index] != target || target.flag("AXHidden") {
            return Err("wrong_element");
        }
        let evidence = &plan.facts[index];
        let node = &state.nodes[index];
        let parent = state.parents[index].ok_or("invalid_parent")?;
        if plan.opaque_editor && action["kind"] == "press" && !toolbar_button(&state, index) {
            return Err("incomplete_editor");
        }
        if target.element("AXParent").as_ref() != Some(&state.elements[parent])
            || Node::read(&state.elements[parent], parent)? != state.nodes[parent]
            || Facts::read(&state, index)? != *evidence
        {
            return Err("element_changed");
        }
        if pointer_action && plan.visual.is_none() && action.get("handle").is_none() {
            plan.pointer
                .remove(&index)
                .ok_or("unsupported_operation")?
                .apply(&state, index, r, scope, input, &mut dispatch)?;
            return Ok(json!({"dispatched":true}));
        }
        match action["kind"].as_str() {
            Some("select_range") if plan.visual.is_none() && action.get("handle").is_none() => {
                plan.selection.take().ok_or("missing_selection")?.apply(
                    &state,
                    index,
                    r,
                    scope,
                    input,
                    &mut dispatch,
                )?;
                return Ok(json!({"dispatched":true}));
            }
            Some("scroll")
                if evidence.axis.is_some()
                    && plan.visual.is_none()
                    && action.get("handle").is_none() =>
            {
                scroll::apply(
                    &state,
                    index,
                    action,
                    scope,
                    plan.generation,
                    input,
                    &mut dispatch,
                )?;
                return Ok(json!({"dispatched":true}));
            }
            Some("fill_editor")
                if evidence.editor
                    && node.value.is_empty()
                    && plan.visual.is_none()
                    && action.get("handle").is_none() =>
            {
                let text = editor::payload(action)?;
                editor::recheck(&state, index)?;
                if scope.check(&state)? != plan.generation {
                    return Err("scope_changed");
                }
                input.check()?;
                dispatch.check()?;
                dispatch.started();
                let result = target.set_text("AXValue", text);
                dispatch.released(result.is_err());
                result?;
                plan.editor = Some(editor::Proof::new(&plan.ids[index], plan.generation, text));
                return Ok(json!({"dispatched":true}));
            }
            Some("draw_rectangle") if node.role == "AXLayoutArea" && plan.visual.is_none() => {
                let (area, expected) = plan.drawing.take().ok_or("unknown_canvas")?;
                if area != index || state.drawing(index)? != expected {
                    return Err("changed_canvas");
                }
                let rect =
                    serde_json::from_value(action["rect"].clone()).map_err(|_| "bad_geometry")?;
                if expected["sparse"] == true {
                    let proof = plan.proof.as_mut().ok_or("missing_pixels")?;
                    if action["local_vision"] != true || proof.sent || !super::capture::allowed() {
                        return Err("no_visual_permit");
                    }
                    dispatch.clip(proof.expires());
                    proof.sent = true;
                } else if action["local_vision"] == true {
                    return Err("proof_source_changed");
                }
                super::events::draw(
                    &state,
                    index,
                    rect,
                    input,
                    scope,
                    plan.generation,
                    &mut dispatch,
                )?;
                return Ok(json!({"dispatched":true}));
            }
            Some("press") if evidence.matches_press(node, action, plan.facts[parent].state) => {}
            Some("set_state")
                if matches!(node.role.as_str(), "AXCheckBox" | "AXSwitch")
                    && matches!(
                        (evidence.state, action["value"].as_str()),
                        (Some(0), Some("on")) | (Some(1), Some("off"))
                    )
                    && evidence.pressable() => {}
            Some("select")
                if node.role == "AXRadioButton"
                    && evidence.selected == Some(false)
                    && matches!(
                        state.nodes[parent].role.as_str(),
                        "AXTabGroup" | "AXToolbar"
                    )
                    && evidence.pressable() => {}
            _ => return Err("unknown_effect"),
        };
        match (plan.visual.take(), action.get("handle")) {
            (_, None) if !node.name.is_empty() => {}
            (Some(candidate), Some(handle))
                if candidate.index == index
                    && *handle == candidate.handle
                    && action["kind"] == "select" =>
            {
                dispatch.clip(visual::recheck(
                    &state,
                    candidate,
                    deadline(r)?,
                    plan.prepared.as_ref(),
                )?);
            }
            _ => return Err("stale_visual_match"),
        }
        let inspection = (r["inspect_after_press"] == true
            && action["kind"] == "press"
            && action["operation"] == "press_button"
            && scope.continuous())
        .then(|| Inspection {
            input,
            titles: scope.titles(),
            generation: plan.generation,
            until: Instant::now() + Duration::from_secs(4),
        });
        guarded_action(scope, plan.generation, &state, index, input, &mut dispatch)?;
        plan.inspection = inspection;
        Ok(json!({"dispatched":true}))
    }
}

fn toolbar_button(state: &Snapshot, index: usize) -> bool {
    if !Facts::ordinary_button(&state.nodes[index]) {
        return false;
    }
    let mut child = index;
    let mut toolbar = false;
    while let Some(parent) = state.parents[child] {
        if state.elements[child].element("AXParent").as_ref() != Some(&state.elements[parent])
            || state.elements[parent].flag("AXHidden")
        {
            return false;
        }
        match state.nodes[parent].role.as_str() {
            "AXToolbar" => toolbar = true,
            "AXTextArea" | "AXTextField" | "AXComboBox" | "AXSheet" | "AXWebArea" => return false,
            _ => {}
        }
        child = parent;
    }
    toolbar && child == 0
}

fn guarded_action(
    scope: &Scope,
    generation: u64,
    state: &Snapshot,
    index: usize,
    input: InputStamp,
    guard: &mut Dispatch<'_>,
) -> Result<()> {
    let target = &state.elements[index];
    let b = state.nodes[index].bounds.ok_or("hidden_element")?;
    state.check()?;
    let (x, y) = (b.x + b.width / 2., b.y + b.height / 2.);
    if Facts::ordinary_button(&state.nodes[index]) {
        state.front()?;
        target.system_hit(x, y)?;
    }
    let hit = state.app.hit(x, y)?;
    if &hit != target || scope.check(state)? != generation {
        return Err("target_changed");
    }
    input.check()?;
    guard.check()?;
    guard.started();
    let result = target.perform("AXPress");
    guard.released(result.is_err());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_press_inspection_only_retries_inconsistent_samples() {
        let mut n = 0;
        assert_eq!(
            Inspection::read(|| {
                n += 1;
                if n == 1 { Err("target_changed") } else { Ok(n) }
            }),
            Ok(2)
        );
        for reason in [
            "manual_takeover",
            "expired_inspection",
            "protected_or_incomplete",
            "scope_changed",
            "target_changed",
        ] {
            let mut calls = 0;
            assert_eq!(
                Inspection::read::<()>(|| {
                    calls += 1;
                    Err(reason)
                }),
                Err(reason)
            );
            assert_eq!(calls, if reason == "target_changed" { 3 } else { 1 });
        }
    }

    #[test]
    fn ordinary_button_accepts_its_own_press_without_fabricating_a_stepper() {
        let mut node = Node {
            reference: "c2".into(),
            role: "AXButton".into(),
            subrole: String::new(),
            name: "7".into(),
            value: String::new(),
            enabled: true,
            focused: false,
            hidden: false,
            secure: false,
            identifier: String::new(),
            incomplete_text: false,
            bounds: Some(super::super::Bounds {
                x: 20.,
                y: 50.,
                width: 40.,
                height: 40.,
            }),
        };
        let facts = Facts {
            actions: vec!["AXPress".into()],
            ..Facts::default()
        };
        let press = json!({"kind":"press","operation":"press_button","ref":"c2"});
        assert!(facts.matches_press(&node, &press, None));
        assert!(!facts.matches_press(&node, &json!({"operation":"press_scroll_arrow"}), None));
        assert!(!facts.matches_press(&node, &json!({"operation":"press_button","from":0}), None));
        assert!(!Facts::default().matches_press(&node, &press, None));
        node.subrole = "AXUnknown".into();
        assert!(facts.matches_press(&node, &press, None));
        for subrole in ["AXCloseButton", "AXIncrementArrow", "AXDecrementArrow"] {
            node.subrole = subrole.into();
            assert!(!facts.matches_press(&node, &press, None));
        }
        node.subrole.clear();
        node.secure = true;
        assert!(!facts.matches_press(&node, &press, None));
        node.secure = false;
        node.enabled = false;
        assert!(!facts.matches_press(&node, &press, None));
        node.enabled = true;
        node.name.clear();
        assert!(!facts.matches_press(&node, &press, None));
        node.name = "Password".into();
        assert!(!facts.matches_press(&node, &press, None));
    }

    #[test]
    fn a24_controller_requires_the_exact_press_capability_and_fresh_count() {
        let stepper = Arrow::Stepper { count: 4, max: 5 };
        let counted = json!({"operation":"press_increment_arrow","from":4});
        let scroll = json!({"operation":"press_scroll_arrow"});
        assert!(stepper.matches(&counted, Some(4)));
        assert!(Arrow::Scroll.matches(&scroll, None));
        assert!(!stepper.matches(&counted, None));
        assert!(!stepper.matches(&counted, Some(3)));
        assert!(!stepper.matches(&scroll, Some(4)));
        assert!(!Arrow::Scroll.matches(&counted, None));
        assert!(!Arrow::Stepper { count: 4, max: 4 }.matches(&counted, Some(4)));
        assert!(!stepper.matches(&json!({"operation":"increment","from":4}), Some(4)));
    }
}
