//! Compile the entire request before resolving any part of it.
use super::super::planner::Format;
use super::*;
use anyhow::{Context, bail, ensure};
use serde_json::{Value, json};
#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Outcome {
    pub step: usize,
    pub kind: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    version: u32,
    steps: Option<Vec<Proposed>>,
    outcomes: Option<Vec<Outcome>>,
    question: Option<String>,
}
// A model cannot name local-only commands or supply geometry. The same
// operation table drives serde decoding, schema generation and validation.
macro_rules! operations {
    ($($tag:ident => $name:literal, [$($role:literal),+], [$($proof:literal),+];)+)=>{
        #[derive(Deserialize,Serialize)]
        enum Op {$(#[serde(rename=$name)] $tag),+}
        impl Op{
            fn name(&self)->&'static str{match self{$(Self::$tag=>$name),+}}
            fn roles(&self)->&'static [&'static str]{match self{$(Self::$tag=>&[$($role),+]),+}}
            fn proofs(&self)->&'static [&'static str]{match self{$(Self::$tag=>&[$($proof),+]),+}}
            fn all()->Vec<Op>{vec![$(Self::$tag),+]}
        }
    }
}
operations! {
    Read=>"read",["switch","text","heading","tab","option","field"],["state"];
    Wait=>"wait_for",["switch","text","heading","tab","group","button","link"],["visible"];
    Activate=>"activate",["button","tab","link","tool","option"],["counter_delta","appeared","selected"];
    State=>"set_state",["switch"],["value_equals"];
    Text=>"set_text",["field"],["value_equals"];
    Select=>"select",["tab","option","tool"],["selected"];
    Navigate=>"navigate",["page"],["destination"];
    Scroll=>"scroll",["page"],["displacement"];
    Tool=>"select_tool",["tool"],["selected"];
    Draw=>"draw_rectangle",["canvas"],["rectangle_at"];
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposed {
    op: Op,
    target: Selector,
    expect: Expect,
    value: Option<String>,
}
impl Proposed {
    fn checked(self) -> Result<Step> {
        ensure!(
            self.op.roles().contains(&self.target.role.as_str())
                && self.op.proofs().contains(&self.expect.kind.as_str()),
            "Unsupported control or proof."
        );
        if matches!(self.op, Op::Activate) {
            ensure!(
                matches!(
                    (self.target.role.as_str(), self.expect.kind.as_str()),
                    ("button", "counter_delta" | "appeared")
                        | ("link", "appeared")
                        | ("tab" | "tool" | "option", "selected" | "appeared")
                ),
                "Incompatible activation."
            );
        }
        Ok(Step {
            op: self.op.name().into(),
            target: self.target,
            expect: self.expect,
            value: self.value,
            rect: None,
        })
    }
}
#[derive(Clone)]
pub(super) struct Plan {
    pub steps: Vec<Step>,
    pub outcomes: Vec<Outcome>,
    pub literal: bool,
    pub independent_presses: bool,
    pub clarify: bool,
}
pub(super) fn safe(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 8192
        && text.chars().all(|c| {
            !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        && !crate::privacy::sensitive(text)
}
pub(super) use crate::visual::normalized as norm;
fn selector(role: &str, name: &str) -> Selector {
    let (name, within) = name
        .rsplit_once(" within ")
        .map_or((name, None), |(a, b)| (a, Some(b.trim().to_string())));
    Selector {
        role: role.into(),
        name: name.trim().to_owned(),
        within,
    }
}
pub(super) fn step(op: &str, role: &str, name: &str, proof: &str) -> Step {
    Step {
        op: op.into(),
        target: selector(role, name),
        expect: Expect {
            kind: proof.into(),
            target: None,
        },
        value: None,
        rect: None,
    }
}
fn one(clause: &str, buttons: bool) -> Option<(Step, usize)> {
    let s = clause.trim().trim_end_matches(['.', '?']).trim();
    let lower = s.to_ascii_lowercase();
    let after = |prefix: &str| lower.starts_with(prefix).then(|| s[prefix.len()..].trim());
    let mut count = 1;
    let mut action = if let Some(mut name) = after("click on ")
        .or_else(|| after("click "))
        .or_else(|| after("press "))
        .or_else(|| after("tap "))
        .or_else(|| after("activate "))
    {
        if lower.ends_with(" twice") {
            count = 2;
            name = name.get(..name.len().checked_sub(6)?)?;
        } else if lower.ends_with(" times") {
            let (base, n) = name.get(..name.len().checked_sub(6)?)?.rsplit_once(' ')?;
            count = n.parse().ok()?;
            name = base;
        }
        name = name.strip_prefix("the ").unwrap_or(name);
        name = name.strip_suffix(" button").unwrap_or(name);
        if name.contains(" and ") || name.contains([',', ';']) {
            return None;
        }
        step(
            "activate",
            if buttons { "button" } else { "any" },
            name,
            "effect",
        )
    } else if buttons {
        return None;
    } else if let Some(name) = after("switch to ").or_else(|| after("focus app ")) {
        step("switch_app", "app", name, "window")
    } else if lower.starts_with("draft ") || lower.starts_with("submit ") {
        // Keep the literal punctuation in a disclosure exactly as typed.
        let (verb, args) = clause.trim().split_once(' ')?;
        let (name, value) = args.split_once(" with ")?;
        let (role, proof) = if verb.eq_ignore_ascii_case("draft") {
            ("draft", "value_equals")
        } else {
            ("submission", "confirmation")
        };
        let mut a = step("set_text", role, name, proof);
        a.value = Some(value.into());
        a
    } else if let Some(name) = after("read ") {
        step(
            "read",
            if name.eq_ignore_ascii_case("page") {
                "text"
            } else {
                "any"
            },
            name,
            "state",
        )
    } else if lower.starts_with("check whether ") || lower.starts_with("check if ") {
        switch_question(s).ok()??
    } else if let Some(name) = after("check ") {
        let suffix = if lower.ends_with(" is on") {
            6
        } else if lower.ends_with(" is off") {
            7
        } else {
            0
        };
        step(
            "read",
            "switch",
            name.get(..name.len().checked_sub(suffix)?)?,
            "state",
        )
    } else if let Some(name) = after("turn ") {
        let (name, value) = name.rsplit_once(' ')?;
        if !matches!(value, "on" | "off") {
            return None;
        }
        let mut a = step("set_state", "switch", name, "value_equals");
        a.value = Some(value.into());
        a
    } else if let Some(name) = after("fill ").or_else(|| after("set ")) {
        let (name, value) = name
            .split_once(" with ")
            .or_else(|| name.split_once(" to "))?;
        let mut a = step("set_text", "field", name, "value_equals");
        a.value = Some(value.into());
        a
    } else if let Some(name) = after("wait for ") {
        step("wait_for", "any", name, "visible")
    } else if let Some(name) = after("select tool ") {
        step("select_tool", "tool", name, "selected")
    } else if let Some(name) = after("select ") {
        step("select", "any", name, "selected")
    } else if let Some(name) = after("open ")
        .or_else(|| after("go to "))
        .or_else(|| after("navigate to "))
    {
        if super::super::browser::valid_url(name) {
            let mut url = name.to_string();
            if !name.split_once("://")?.1.contains(['/', '?', '#']) {
                url.push('/')
            }
            let mut a = step("navigate", "page", &url, "destination");
            a.value = Some(url);
            a
        } else if name.contains("://") {
            return None;
        } else {
            step("activate", "any", name, "effect")
        }
    } else if let Some(value) = after("scroll ") {
        let (sign, value) = value
            .strip_prefix("up ")
            .map(|s| (-1, s))
            .unwrap_or((1, value.strip_prefix("down ").unwrap_or(value)));
        let delta = value.parse::<i32>().ok()?.checked_mul(sign)?;
        if delta == 0 || delta.unsigned_abs() > 4096 {
            return None;
        }
        let mut a = step("scroll", "page", "viewport", "displacement");
        a.value = Some(delta.to_string());
        a
    } else if matches!(lower.as_str(), "draw a square" | "draw square") {
        step("draw_rectangle", "canvas", "canvas", "rectangle_at")
    } else {
        return None;
    };
    if !(1..=32).contains(&count)
        || !safe(&action.target.name)
        || action.value.as_ref().is_some_and(|v| !safe(v))
    {
        return None;
    }
    if matches!(lower.as_str(), "click this" | "click that") && !buttons {
        action.target.role = "picked".into()
    }
    Some((action, count))
}
/// Strip only an anchored request, never filler inside a name, URL or payload.
/// The remainder must still parse in full under the ordinary action grammar.
pub(super) fn instruction(goal: &str) -> &str {
    fn strip<'a>(s: &'a str, prefixes: &[&str]) -> &'a str {
        prefixes
            .iter()
            .find_map(|p| {
                let (head, tail) = s.split_at_checked(p.len())?;
                head.eq_ignore_ascii_case(p).then(|| tail.trim_start())
            })
            .unwrap_or(s)
    }
    let request = strip(goal.trim(), &["can you ", "could you ", "would you "]);
    strip(request, &["please "])
}

pub(super) fn clauses(rest: &str) -> (&str, Option<&str>) {
    let lower = rest.to_ascii_lowercase();
    let split = [
        ", then ",
        " and then ",
        " then ",
        ", and ",
        ", ",
        "\n",
        " and switch to ",
        " and click ",
        " and press ",
        " and check ",
        " and tell me ",
        " and find ",
        " and read ",
        " and turn ",
        " and go to ",
        " and select ",
    ]
    .into_iter()
    .filter_map(|d| {
        lower.find(d).map(|i| {
            (
                i,
                if d.starts_with(" and ") && d != " and then " {
                    5
                } else {
                    d.len()
                },
            )
        })
    })
    .min_by_key(|v| v.0);

    split.map_or((rest, None), |(i, n)| (&rest[..i], Some(&rest[i + n..])))
}

// Only a question with one exact switch subject can be answered locally.
// Preserve the original spelling, scope and requested role in the read.
fn switch_question(input: &str) -> Result<Option<Step>> {
    let text = input.trim().trim_end_matches(['.', '?']).trim();
    let lower = text.to_ascii_lowercase();
    let Some(prefix) = [
        "tell me whether ",
        "tell me if ",
        "check whether ",
        "check if ",
        "is ",
    ]
    .into_iter()
    .find(|p| lower.starts_with(p)) else {
        return Ok(None);
    };
    let states = if prefix == "is " {
        [
            " turned on",
            " turned off",
            " switched on",
            " switched off",
            " on",
            " off",
            " enabled",
            " disabled",
        ]
    } else {
        [
            " is turned on",
            " is turned off",
            " is switched on",
            " is switched off",
            " is on",
            " is off",
            " is enabled",
            " is disabled",
        ]
    };
    let suffix = states.into_iter().find(|s| lower.ends_with(s));
    ensure!(
        prefix != "is " || suffix.is_some(),
        "Specify a switch state."
    );
    let end = text.len() - suffix.map_or(0, str::len);
    let name = text.get(prefix.len()..end).unwrap_or_default().trim();
    let normalized = norm(name);
    ensure!(
        safe(name)
            && ![" is ", " and ", " or "]
                .iter()
                .any(|part| normalized.contains(part))
            && !name.contains(['?', ';', ',']),
        "Specify each requested setting separately."
    );
    let read = step("read", "switch", name, "state");
    ensure!(
        valid_selector(&read.target),
        "Specify a valid switch and scope."
    );
    Ok(Some(read))
}

pub(super) fn indirect_read(goal: &str) -> bool {
    let request = instruction(goal);
    let (_, suffix) = clauses(request);
    request != goal.trim()
        || switch_question(instruction(suffix.unwrap_or(request))).is_ok_and(|read| read.is_some())
}

/// An indirect request to inspect an unseen setting may require navigation.
/// Existing, unnamed or ambiguous switches stay local for binding or choice.
pub(super) fn for_frame(goal: &str, buttons: bool, frame: &Frame) -> Option<Plan> {
    let plan = local(goal, buttons)?;
    if let [s] = plan.steps.as_slice()
        && s.op == "read"
        && s.target.role == "switch"
        && indirect_read(goal)
        && !policy::switch_visible(frame, s)
    {
        return None;
    }
    Some(plan)
}

pub(super) fn maximize(goal: &str) -> Option<Step> {
    let normalized = norm(instruction(goal).trim_end_matches(['.', '!', '?']));
    match normalized.as_str() {
        "maximize"
        | "maximize window"
        | "maximize the window"
        | "maximize this window"
        | "maximize current window"
        | "maximise"
        | "maximise window" => Some(step("maximize", "window", "current window", "maximized")),
        _ => None,
    }
}

// Parse a whole object phrase, never a substring of a longer request.
// A pronoun has no portable identity of its own. Only the active numeric
// surface can supply it, and only in a continuous conversation.
enum ClearObject {
    Display,
    Context,
}

fn clear_object(request: &str, conversation: bool) -> Option<ClearObject> {
    let words = request.split_whitespace().collect::<Vec<_>>();
    let [verb @ ("clear" | "reset"), object @ ..] = words.as_slice() else {
        return None;
    };
    let object = if conversation {
        object.strip_suffix(&["please"]).unwrap_or(object)
    } else {
        object
    };
    match object {
        [] if *verb == "clear" => Some(ClearObject::Display),
        ["it" | "that" | "this"] if conversation => Some(ClearObject::Context),
        _ => {
            let noun = match object {
                ["the" | "this" | "that", rest @ ..] => rest,
                _ => object,
            };
            match noun.strip_prefix(&["current"]).unwrap_or(noun) {
                ["value" | "values" | "display"] => Some(ClearObject::Display),
                ["result" | "number" | "entry"] if conversation => Some(ClearObject::Context),
                _ => None,
            }
        }
    }
}

pub(super) fn window_action(goal: &str, f: &Frame, conversation: bool) -> Result<Option<Plan>> {
    let normalized = norm(instruction(goal).trim_end_matches(['.', '!', '?']));
    let command = if let Some(object) = clear_object(&normalized, conversation) {
        let key = display::key(f)
            .filter(|key| matches!(object, ClearObject::Display) || display::local_pad(f, key))
            .context(
                "I couldn't identify one clear control and its visible value. Nothing changed.",
            )?;
        step("activate", "button", &key.name, "cleared")
    } else if let Some(action) = maximize(goal) {
        action
    } else {
        return Ok(None);
    };
    Ok(Some(Plan {
        steps: vec![command],
        outcomes: vec![],
        literal: true,
        independent_presses: false,
        clarify: false,
    }))
}

// Keep literal dictation out of the planner. No key sequences or implicit
// Return. The controller independently attests a single empty local document.
pub(super) fn editor(goal: &str) -> Result<Option<Plan>> {
    let request = instruction(goal);
    let Some((verb, rest)) = request.split_once(' ') else {
        return Ok(None);
    };
    if !verb.eq_ignore_ascii_case("type") {
        return Ok(None);
    }
    let value = rest.trim();
    ensure!(
        value.len() <= 1024 && safe(value) && clauses(value).1.is_none(),
        "Give one short line of text for the focused empty document."
    );
    let mut edit = step("set_text", "editor", "focused editor", "value_equals");
    edit.value = Some(value.into());
    Ok(Some(Plan {
        steps: vec![edit],
        outcomes: vec![],
        literal: true,
        independent_presses: false,
        clarify: false,
    }))
}

/// A request to point must never become a planner operation or an input
/// sequence. Accept only a complete local request for one named control.
pub(super) fn point(goal: &str) -> Result<Option<Plan>> {
    let request = instruction(goal)
        .trim_end_matches(['.', '?', '!'])
        .trim_end();
    let lower = request.to_ascii_lowercase();
    let Some(prefix) = [
        "point to",
        "point at",
        "highlight",
        "where can i",
        "where do i",
        "where should i",
        "where would i",
        "where is",
        "where to",
        "show me where",
    ]
    .into_iter()
    .find(|prefix| {
        lower == *prefix
            || lower
                .strip_prefix(prefix)
                .is_some_and(|tail| tail.starts_with(' '))
    }) else {
        return Ok(None);
    };
    let mut name = request[prefix.len()..].trim();
    if prefix == "show me where" && lower.ends_with(" is") && name.len() >= 3 {
        name = name[..name.len() - 3].trim_end();
    }
    let lower = name.to_ascii_lowercase();
    for filler in [
        "to click to ",
        "click to ",
        "go to ",
        "to ",
        "i can ",
        "the ",
    ] {
        if lower.starts_with(filler) {
            name = name[filler.len()..].trim_start();
            break;
        }
    }
    ensure!(
        safe(name) && !name.contains([';', '\n']) && clauses(name).1.is_none(),
        "Name one visible control to point to."
    );
    let target = step("point", "any", name, "visible");
    ensure!(
        safe(&target.target.name) && target.target.within.as_deref().is_none_or(safe),
        "Name one visible control to point to."
    );
    Ok(Some(Plan {
        steps: vec![target],
        outcomes: vec![],
        literal: true,
        independent_presses: false,
        clarify: false,
    }))
}

// Guidance can use a purpose when no label matches literally. Only compare
// entire verbs and noun phrases, never fuzzy substrings or app identifiers.
pub(super) fn ground_guidance(frame: &Frame, step: &mut Step) -> Result<()> {
    if matches!(
        norm(&step.target.name).as_str(),
        "a visible control" | "an example control" | "a control"
    ) && step.target.within.is_none()
    {
        // A demonstration can choose an example, but cannot invent one,
        // expose a text field, or select a consequential action.
        let candidate = frame
            .controls
            .iter()
            .filter(|c| {
                c.enabled
                    && c.bounds.is_some()
                    && !c.visual
                    && matches!(c.role.as_str(), "button" | "tab" | "tool" | "switch")
                    && !c.id.is_empty()
                    && safe(&c.name)
                    && c.name.len() <= 48
                    && !policy::consequential(&c.name)
                    && !policy::consequential(&c.within)
                    && !crate::privacy::blocked("Control", "", &c.name)
                    && shareable(&c.name)
                    && c.name
                        .chars()
                        .all(|ch| ch.is_alphabetic() || ch == ' ' || ch == '-')
                    && frame
                        .controls
                        .iter()
                        .filter(|item| norm(&item.name) == norm(&c.name))
                        .count()
                        == 1
            })
            .min_by_key(|c| (!c.within.is_empty(), c.name.len()))
            .context("I couldn't find a clear, non-sensitive control to point to.")?;
        step.target = selector(&candidate.role, &candidate.name);
        return Ok(());
    }
    if !policy::candidates(frame, step).is_empty() {
        return Ok(());
    }
    fn purpose(text: &str) -> &str {
        let mut s = text.trim_end_matches(" button");
        for prefix in ["create ", "compose ", "make ", "start ", "add ", "write "] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest;
                break;
            }
        }
        for article in ["a ", "an ", "the "] {
            if let Some(rest) = s.strip_prefix(article) {
                s = rest;
                break;
            }
        }
        s.strip_prefix("new ").unwrap_or(s)
    }
    let wanted = norm(&step.target.name);
    let mut found = frame.controls.iter().filter(|v| {
        v.enabled
            && v.bounds.is_some()
            && v.role == "button"
            && safe(&v.name)
            && policy::opens_editor(&v.name)
            && step
                .target
                .within
                .as_ref()
                .is_none_or(|scope| norm(scope) == norm(&v.within))
            && purpose(&wanted) == purpose(&norm(&v.name))
    });
    if let Some(candidate) = found.next() {
        ensure!(
            found.next().is_none(),
            "More than one control matches. Which label should I point to?"
        );
        step.target.role = candidate.role.clone();
        step.target.name = candidate.name.clone();
    }
    Ok(())
}

pub(super) fn movement(goal: &str) -> Option<Plan> {
    let text = norm(instruction(goal).trim_end_matches(['.', '!', '?']));
    let action = if let Some(pointer) = pointer::compile(&text) {
        pointer
    } else if let Some(direction) = text.strip_prefix("scroll ") {
        let axis = match direction {
            "up" | "down" => "vertical",
            "left" | "right" => "horizontal",
            _ => return None,
        };
        let mut action = step("scroll", "scrollbar", axis, "scrolled");
        action.value = Some(direction.into());
        action
    } else {
        let target = match text.as_str() {
            "select all" | "select all text" | "press cmd+a" | "press command a"
            | "press command+a" => "all",
            "move to beginning"
            | "move to the beginning"
            | "go to the start"
            | "press cmd+up"
            | "press command up" => "start",
            "move to end" | "move to the end" | "go to the end" | "press cmd+down"
            | "press command down" => "end",
            _ => return None,
        };
        step("select", "selection", target, "selected")
    };
    Some(Plan {
        steps: vec![action],
        outcomes: vec![],
        literal: true,
        independent_presses: false,
        clarify: false,
    })
}

pub(super) fn local(goal: &str, buttons: bool) -> Option<Plan> {
    let mut steps: Vec<Step> = vec![];
    let mut rest = goal.trim();
    let mut independent_presses = true;
    loop {
        let (clause, next) = clauses(rest);
        let clause = instruction(clause);
        // A standalone question or a question following an explicit URL
        // can bind on its observed page. Other indirect routes still need
        // a proposal covering the whole request before any input.
        let question = if !buttons
            && next.is_none()
            && (steps.is_empty() || matches!(steps.as_slice(), [s] if s.op == "navigate"))
        {
            switch_question(clause).ok()?
        } else {
            None
        };
        let (step, n) = question
            .map(|read| (read, 1))
            .or_else(|| one(clause, buttons))?;
        let verb = clause.split_whitespace().next()?;
        independent_presses &= step.target.role != "picked"
            && ["press", "click", "tap", "activate"]
                .iter()
                .any(|v| verb.eq_ignore_ascii_case(v));
        if steps.len() + n > if buttons { 12 } else { 32 } {
            return None;
        }
        steps.extend(std::iter::repeat_n(step, n));
        let Some(next) = next else { break };
        rest = next;
    }
    let outcomes = steps
        .iter()
        .enumerate()
        .map(|(i, s)| Outcome {
            step: i + 1,
            kind: s.expect.kind.clone(),
        })
        .collect();
    Some(Plan {
        steps,
        outcomes,
        literal: true,
        independent_presses,
        clarify: false,
    })
}
pub(super) fn valid_selector(s: &Selector) -> bool {
    matches!(
        s.role.as_str(),
        "button"
            | "tab"
            | "tool"
            | "switch"
            | "group"
            | "text"
            | "heading"
            | "link"
            | "field"
            | "option"
            | "canvas"
            | "page"
    ) && safe(&s.name)
        && s.name.len() <= 512
        && s.within
            .as_deref()
            .is_none_or(|s| safe(s) && s.len() <= 256)
}
fn valid_step(s: &Step, goal: &str) -> bool {
    let kind = s.expect.kind.as_str();
    let value = s.value.as_deref();
    if !valid_selector(&s.target)
        || s.rect.is_some()
        || (kind == "appeared") != s.expect.target.is_some()
        || s.expect.target.as_ref().is_some_and(|t| !valid_selector(t))
        || value.is_some_and(|v| !safe(v) || !goal.contains(v))
    {
        return false;
    }
    match s.op.as_str() {
        "read" => kind == "state" && value.is_none(),
        "wait_for" => kind == "visible" && value.is_none(),
        "activate" => matches!(kind, "appeared" | "counter_delta" | "selected") && value.is_none(),
        "select" | "select_tool" => kind == "selected" && value.is_none(),
        "set_state" => {
            kind == "value_equals"
                && matches!(value, Some("on" | "off"))
                && s.target.role == "switch"
        }
        "set_text" => kind == "value_equals" && value.is_some() && s.target.role == "field",
        "navigate" => {
            kind == "destination"
                && value == Some(&s.target.name)
                && super::super::browser::valid_url(&s.target.name)
        }
        "scroll" => {
            kind == "displacement"
                && value
                    .and_then(|v| v.parse::<i32>().ok())
                    .is_some_and(|v| v != 0 && v.unsigned_abs() <= 4096)
        }
        "draw_rectangle" => {
            kind == "rectangle_at"
                && s.target.role == "canvas"
                && value.is_none()
                && norm(goal).contains("square")
        }
        _ => false,
    }
}

pub(super) fn decode(raw: &str, goal: &str) -> Result<Plan> {
    ensure!(raw.len() <= 65536, "Plan too large.");
    let r: Reply = serde_json::from_str(raw)
        .ok()
        .context("Invalid plan response.")?;
    ensure!(r.version == 1, "Unsupported proposal.");
    if let Some(q) = r.question {
        ensure!(
            r.steps.is_none() && r.outcomes.is_none() && safe(&q),
            "Malformed question."
        );
        bail!("Clarify and submit again. {q}");
    }
    let steps = r
        .steps
        .context("No plan.")?
        .into_iter()
        .map(Proposed::checked)
        .collect::<Result<Vec<_>>>()?;
    let outcomes = r.outcomes.context("No completion criteria.")?;
    ensure!(
        (1..=32).contains(&steps.len())
            && (1..=steps.len()).contains(&outcomes.len())
            && steps.iter().all(|s| valid_step(s, goal)),
        "Unsupported operation or arguments."
    );
    for (i, outcome) in outcomes.iter().enumerate() {
        let s = steps
            .get(outcome.step.wrapping_sub(1))
            .context("Invalid outcome step.")?;
        let expected = match s.expect.kind.as_str() {
            "state" => "report_state",
            "appeared" | "destination" => "visible",
            kind => kind,
        };
        ensure!(
            outcome.kind == expected && !outcomes[..i].iter().any(|o| o.step == outcome.step),
            "Outcome does not match action."
        );
    }
    ensure!(
        outcomes.iter().any(|o| o.step == steps.len()),
        "Missing final outcome."
    );
    let anchored = check_goal(goal, &steps, &outcomes)?;
    let lower = norm(goal);
    ensure!(
        !lower.contains("square") || outcomes.iter().any(|o| o.kind == "rectangle_at"),
        "Missing requested square."
    );
    for (i, s) in steps.iter().enumerate() {
        ensure!(!steps[..i].contains(s), "Repeated planner action.");
        if matches!(s.op.as_str(), "set_state" | "set_text" | "draw_rectangle") {
            ensure!(
                outcomes.iter().any(|o| o.step == i + 1),
                "Missing edit result."
            );
        }
    }
    Ok(Plan {
        steps,
        outcomes,
        literal: false,
        independent_presses: false,
        clarify: !anchored,
    })
}

fn hidden_switch<'a>(
    goal: &str,
    controls: impl Iterator<Item = (&'a str, &'a str, bool)>,
) -> Option<Selector> {
    let plan = local(goal, false)?;
    let [step] = plan.steps.as_slice() else {
        return None;
    };
    if step.op != "read" || step.target.role != "switch" || !valid_selector(&step.target) {
        return None;
    }
    let name = norm(&step.target.name);
    let mut route = false;
    for (role, label, enabled) in controls {
        if role == "switch" && norm(label) == name {
            return None;
        }
        route |= enabled && matches!(role, "tab" | "link");
    }
    route.then(|| step.target.clone())
}

pub(super) fn context(goal: &str, frame: &Frame, repair: bool) -> Value {
    let lower = norm(goal);
    let mut eligible: Vec<_> = frame
        .controls
        .iter()
        .filter(|c| {
            !c.visual
                && !matches!(
                    c.role.as_str(),
                    "field"
                        | "text"
                        | "draft"
                        | "submission"
                        | "confirmation"
                        | "app"
                        | "editor"
                        | "window"
                )
                && safe(&c.name)
                && shareable(&c.name)
                && !crate::privacy::blocked("Control", "", &c.name)
                && c.name.len() <= 256
                && !c.name.contains(['@', '/', '?', '=', '#'])
        })
        .collect();
    eligible.sort_by_key(|c| (!lower.contains(&norm(&c.name)), !c.enabled));
    if hidden_switch(
        goal,
        eligible
            .iter()
            .take(120)
            .map(|c| (c.role.as_str(), c.name.as_str(), c.enabled)),
    )
    .is_some()
    {
        // Filter before constructing either the text observation or the
        // optional masked layout. A hidden or disabled twin must not make
        // another control look unique, even beyond the sharing limit.
        let mut counts = std::collections::HashMap::new();
        for c in &frame.controls {
            if matches!(c.role.as_str(), "tab" | "link") {
                *counts.entry((&c.role, norm(&c.name))).or_insert(0) += 1;
            }
        }
        eligible.retain(|c| {
            c.enabled
                && !c.id.is_empty()
                && match (frame.url.is_empty(), c.role.as_str(), c.effect) {
                    (true, "tab", Effect::Select) => c.selected == Some(false),
                    (false, "link", Effect::Navigate) => {
                        super::super::browser::valid_url(&c.destination)
                    }
                    _ => false,
                }
                && counts.get(&(&c.role, norm(&c.name))) == Some(&1)
        });
    }
    let omitted = eligible.len() < frame.controls.len() || eligible.len() > 120;
    let controls: Vec<_> = eligible
        .iter()
        .take(120)
        .map(|c| json!({"role":c.role,"name":c.name,"enabled":c.enabled}))
        .collect();
    json!({"controls":controls,"omitted":omitted,"repair":repair})
}
pub(super) fn proposal_format(goal: &str, context: &Value) -> Format {
    if let Some(controls) = context["controls"].as_array()
        && let Some(target) = hidden_switch(
            goal,
            controls.iter().filter_map(|c| {
                Some((
                    c["role"].as_str()?,
                    c["name"].as_str()?,
                    c["enabled"] == true,
                ))
            }),
        )
    {
        return Format::Switch(target);
    }
    Format::Full(schema())
}

#[test]
fn compact_layout_and_text_have_only_unique_actionable_choices() {
    let tab = |name: &str| Control {
        id: name.into(),
        name: name.into(),
        role: "tab".into(),
        enabled: true,
        selected: Some(false),
        effect: Effect::Select,
        ..Default::default()
    };
    let link = |name: &str| Control {
        role: "link".into(),
        effect: Effect::Navigate,
        selected: None,
        destination: "https://fixture.invalid/landing".into(),
        ..tab(name)
    };
    let goal = "Tell me if Sync is on";
    let mut f = Frame {
        controls: vec![
            tab("Settings"),
            link("Preferences"),
            Control {
                enabled: false,
                ..tab("Locked")
            },
            Control {
                visual: true,
                ..tab("Visual")
            },
            Control {
                selected: Some(true),
                ..tab("Current")
            },
            Control {
                effect: Effect::Read,
                ..tab("Label")
            },
            Control {
                role: "button".into(),
                effect: Effect::Press,
                ..tab("Unrelated")
            },
            Control {
                role: "switch".into(),
                effect: Effect::Setting,
                ..tab("Other")
            },
            Control {
                effect: Effect::Unknown,
                ..link("Unbound")
            },
            Control {
                destination: String::new(),
                ..link("Broken")
            },
            tab("Twin"),
            Control {
                enabled: false,
                ..tab("TWIN")
            },
            link("Two"),
            Control {
                visual: true,
                ..link("TWO")
            },
        ],
        ..Default::default()
    };
    for (url, role, name) in [
        ("", "tab", "Settings"),
        ("https://fixture.invalid/", "link", "Preferences"),
    ] {
        f.url = url.into();
        let compact = context(goal, &f, false);
        assert_eq!(
            compact,
            json!({"controls":[{"role":role,"name":name,"enabled":true}],
            "omitted":true,"repair":false})
        );
        assert!(matches!(proposal_format(goal, &compact), Format::Switch(_)));
    }
    // A general goal, or a visible matching setting, still uses full context.
    for other in ["Inspect the page", "Is Other on?"] {
        let full = context(other, &f, false);
        assert!(matches!(proposal_format(other, &full), Format::Full(_)));
        assert!(
            full["controls"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["name"] == "Unrelated")
        );
        assert!(
            full["controls"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["name"] == "Locked" && c["enabled"] == false)
        );
    }
}

pub(super) fn schema() -> Value {
    let text = json!({"type":"string"});
    let optional = json!({"type":["string","null"]});
    let target = json!({"type":"object","properties":{"role":text,"name":text,"within":optional},"required":["role","name","within"],"additionalProperties":false});
    let mut branches = vec![];
    for op in Op::all() {
        for proof in op.proofs() {
            let roles: &[&str] = match (&op, *proof) {
                (Op::Activate, "counter_delta") => &["button"],
                (Op::Activate, "selected") => &["tab", "tool", "option"],
                _ => op.roles(),
            };
            let mut action_target = target.clone();
            action_target["properties"]["role"]["enum"] = json!(roles);
            let required = if *proof == "appeared" {
                target.clone()
            } else {
                json!({"type":"null"})
            };
            let argument = match op {
                Op::State => json!({"type":"string","enum":["on","off"]}),
                Op::Text | Op::Navigate | Op::Scroll => text.clone(),
                _ => json!({"type":"null"}),
            };
            let expect = json!({"type":"object","properties":{"kind":{"type":"string","enum":[proof]},"target":required},
                "required":["kind","target"],"additionalProperties":false});
            branches.push(
                json!({"type":"object","properties":{"op":{"type":"string","enum":[op.name()]},
                "target":action_target,"expect":expect,"value":argument},
                "required":["op","target","expect","value"],"additionalProperties":false}),
            );
        }
    }
    let action = json!({"anyOf":branches});
    let outcome = json!({"type":"object","properties":{"step":{"type":"integer"},"kind":{"type":"string","enum":["report_state","visible","value_equals","rectangle_at","selected","counter_delta","displacement"]}},"required":["step","kind"],"additionalProperties":false});
    json!({"type":"object","properties":{"version":{"type":"integer","enum":[1]},"question":optional,
      "steps":{"type":["array","null"],"items":action},"outcomes":{"type":["array","null"],"items":outcome}},
      "required":["version","steps","outcomes","question"],"additionalProperties":false})
}

// Check request-derived constraints without trusting the proposal to define
// the user's intent. An unrecognized effect needs a new, explicit request.
fn same_target(requested: &Selector, proposed: &Selector) -> bool {
    (requested.role == "any" || requested.role == proposed.role)
        && norm(&requested.name) == norm(&proposed.name)
        && requested.within.as_deref().is_none_or(|parent| {
            proposed
                .within
                .as_deref()
                .is_some_and(|v| norm(v) == norm(parent))
        })
}

// A question can need navigation without granting permission for an
// unrelated edit. Keep explicit navigation and every requested read in
// order. Split before normalizing to preserve newlines and URL case.
fn requested_reads(input: &str) -> Result<Vec<Step>> {
    let mut remaining = input;
    let mut required = Vec::new();
    loop {
        let (clause, next) = clauses(remaining);
        let clause = instruction(clause);
        let lower = norm(clause);
        if let Some(read) = switch_question(clause)? {
            required.push(read);
        } else if let Some((action, 1)) = one(clause, false)
            && (action.op == "read"
                || matches!(action.op.as_str(), "activate" | "select" | "navigate")
                    && ["open ", "go to ", "navigate to ", "select "]
                        .iter()
                        .any(|cue| lower.starts_with(cue)))
        {
            required.push(action);
        } else if required.is_empty()
            && next.is_some()
            && ["find ", "locate "]
                .iter()
                .any(|cue| lower.starts_with(cue))
            && ![" and ", " or ", " read ", " check ", " tell me "]
                .iter()
                .any(|cue| lower.contains(cue))
        {
            // An initial search hint may require routing. It authorizes
            // no edit and cannot stand in for a requested result.
        } else {
            return Ok(Vec::new());
        }
        let Some(rest) = next else { break };
        remaining = rest;
    }
    Ok(required)
}

fn check_goal(goal: &str, steps: &[Step], outcomes: &[Outcome]) -> Result<bool> {
    let raw = instruction(goal);
    let instruction = norm(raw);
    let mut required = vec![];
    if let Some((verb, list)) = instruction.split_once(':')
        && matches!(
            verb.split_whitespace().next(),
            Some("activate" | "click" | "press" | "tap")
        )
        && list.split(',').all(|name| safe(name.trim()))
    {
        required.extend(
            list.split(',')
                .map(|label| step("activate", "any", label.trim(), "effect")),
        );
    } else if let Some(plan) = local(raw, false) {
        required = plan.steps;
    }
    let read_goal = required.iter().any(|r| r.op == "read")
        || instruction.starts_with("read ")
        || instruction.starts_with("is ")
        || instruction.starts_with("check ")
        || [" read ", " check ", "tell me whether ", "tell me if "]
            .iter()
            .any(|cue| instruction.contains(cue));
    let indirect = read_goal && required.is_empty();
    if read_goal {
        let reads = requested_reads(raw)?;
        if required.is_empty() {
            ensure!(
                reads.iter().any(|s| s.op == "read"),
                "Clarify each requested result before planning."
            );
            required = reads;
        }
        for read in required.iter().filter(|r| r.op == "read") {
            ensure!(!steps.iter().any(|s| s.op == "set_state"
                && norm(&s.target.name) == norm(&read.target.name)),
                "Read the requested setting without changing it.");
        }
    }
    let inspection = read_goal
        && required.iter().any(|s| s.op == "read")
        && required
            .iter()
            .all(|s| matches!(s.op.as_str(), "read" | "activate" | "select" | "navigate"));
    let mut cursor = 0;
    for (i, s) in steps.iter().enumerate() {
        let routing = matches!(s.op.as_str(), "activate" | "select")
            && matches!(s.expect.kind.as_str(), "selected" | "appeared")
            && matches!(s.target.role.as_str(), "tab" | "group" | "button" | "link");
        if required.get(cursor).is_some_and(|r| {
            r.op == s.op && same_target(&r.target, &s.target) && r.value == s.value
        }) {
            ensure!(
                !inspection || s.op != "activate" || routing,
                "A read cannot authorize a separate press."
            );
            // "Open X and tell me whether Y" requires a verified visit to X.
            // A later panel may deselect X, so its activation need not be a
            // final state. The exact route and every read are still mandatory.
            let visit = indirect
                && s.op == "activate"
                && routing
                && required[cursor + 1..].iter().any(|r| r.op == "read");
            ensure!(
                visit || outcomes.iter().any(|o| o.step == i + 1),
                "Requested effect lacks a result."
            );
            cursor += 1;
            continue;
        }
        let lookup = matches!(s.op.as_str(), "read" | "wait_for");
        let explicit_url = s.op == "navigate" && raw.split_whitespace().any(|w| w == s.target.name);
        ensure!(
            if required.is_empty() {
                lookup || routing || explicit_url
            } else {
                // An explicit read can need navigation to reach its target.
                inspection
                    && required.get(cursor).is_some_and(|s| s.op == "read")
                    && (routing || s.op == "wait_for")
                    && !outcomes.iter().any(|o| o.step == i + 1)
            },
            "Unrequested effect. Specify the exact change."
        );
    }
    ensure!(
        cursor == required.len(),
        "Required action, target, value or count is missing."
    );
    if [
        "turn ",
        "set ",
        "fill ",
        "scroll ",
        "press ",
        "click ",
        "select ",
        "wait for ",
    ]
    .iter()
    .any(|prefix| instruction.starts_with(prefix))
    {
        ensure!(
            !required.is_empty(),
            "Specify the exact control and result."
        );
    }
    // Ask for the desired result when the request has no independent anchor.
    Ok(!required.is_empty())
}

// Dictation can spell a credential label as “A P I key”. Join at most
// four adjacent words, retaining boundaries around each complete label.
fn credential_label(lower: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    let normalized;
    let text = if lower.is_ascii() {
        lower
    } else {
        normalized = lower.nfkc().collect::<String>().to_lowercase();
        &normalized
    };
    let mut words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    let mut label = String::new();
    while let Some(first) = words.next() {
        label.clear();
        for part in std::iter::once(first).chain(words.clone().take(3)) {
            label.push_str(part);
            if matches!(
                label.as_str(),
                "password"
                    | "passwords"
                    | "passcode"
                    | "passphrase"
                    | "otp"
                    | "token"
                    | "tokens"
                    | "bearer"
                    | "authorization"
                    | "cookie"
                    | "apikey"
                    | "apikeys"
                    | "apisecret"
                    | "apitoken"
                    | "accesstoken"
                    | "refreshtoken"
                    | "accesskey"
                    | "privatekey"
                    | "secretkey"
                    | "clientsecret"
                    | "verificationcode"
                    | "securitycode"
                    | "recoverycode"
                    | "onetimecode"
            ) {
                return true;
            }
        }
    }
    false
}

/// Never turn a private destination rejected locally into a provider request.
pub(super) fn shareable(goal: &str) -> bool {
    let lower = goal.to_ascii_lowercase();
    // Local-only directives must never fall through to a model on a parse failure.
    if lower
        .split_whitespace()
        .any(|t| matches!(t, "draft" | "submit" | "type"))
        || lower.contains("switch to ")
        || lower.contains("focus app ")
    {
        return false;
    }
    if lower.contains(['?', '&', '#']) && lower.contains('=') {
        return false;
    }
    if credential_label(&lower) {
        return false;
    }
    lower.split_whitespace().all(|word| {
        if !word.contains("://") {
            return true;
        }
        let url = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | ',' | '.'));
        !url.contains(['?', '#', '@', '%']) && super::super::browser::valid_url(url)
    })
}
