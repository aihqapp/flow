//! Pointer capabilities are local-only and resolve labels on the current
//! observation. Coordinates cannot come from a transcript, model, or cache.
use super::*;
use compiler::step;

pub(super) fn compile(text: &str) -> Option<Step> {
    let strip = |prefixes: &[&str]| prefixes.iter().find_map(|p| text.strip_prefix(p));
    let (name, op, proof) = if let Some(n) = strip(&[
        "move the pointer to ",
        "move pointer to ",
        "move the mouse to ",
        "move mouse to ",
        "move the cursor to ",
        "move cursor to ",
        "hover over ",
        "hover on ",
    ]) {
        (n, "move", "pointer_at")
    } else if let Some(n) = strip(&[
        "right-click ",
        "right click ",
        "show the context menu for ",
        "open the context menu for ",
        "open context menu for ",
    ]) {
        (n, "right_click", "menu_opened")
    } else if let Some(n) = strip(&["double-click ", "double click "]) {
        (n, "double_click", "text_selected")
    } else {
        let rest = strip(&["drag ", "adjust ", "move "])?;
        let (name, value) = rest.rsplit_once(" to ")?;
        let value = value
            .strip_suffix('%')
            .or_else(|| value.strip_suffix(" percent"))?
            .trim();
        let percent = value.parse::<u8>().ok().filter(|v| *v <= 100)?;
        let name = name.strip_suffix(" slider").unwrap_or(name);
        let name = subject(name)?;
        let mut action = step("drag", "slider", name, "position");
        action.value = Some(percent.to_string());
        return Some(action);
    };
    Some(step(op, "any", subject(name)?, proof))
}

fn subject(text: &str) -> Option<&str> {
    let text = text.strip_prefix("on ").unwrap_or(text);
    let text = text.strip_prefix("the ").unwrap_or(text).trim();
    (compiler::safe(text)
        && text.len() <= 256
        && !text.contains([';', ','])
        && compiler::clauses(text).1.is_none())
    .then_some(text)
}

pub(super) fn request(s: &Step) -> bool {
    matches!(
        s.op.as_str(),
        "move" | "right_click" | "double_click" | "drag"
    )
}

fn position(s: &Step) -> Option<i64> {
    let value = s.value.as_ref()?;
    let n = value.parse::<u8>().ok()?;
    (n <= 100 && n.to_string() == *value).then_some(i64::from(n) * 10_000)
}

pub(super) fn supported(f: &Frame, s: &Step, c: &Control) -> bool {
    if !f.continuous
        || !f.url.is_empty()
        || c.visual
        || c.bounds.is_none()
        || !c.enabled
        || !policy::matches(c, &s.target)
        || s.rect.is_some()
        || s.expect.target.is_some()
        || crate::privacy::blocked("Control", "", &c.within)
        || f.controls
            .iter()
            .filter(|v| policy::matches(v, &s.target))
            .count()
            != 1
    {
        return false;
    }
    if s.op == "drag" {
        return c.effect == Effect::Slider
            && c.role == "slider"
            && s.target.role == "slider"
            && s.expect.kind == "position"
            && position(s).is_some()
            && c.counter.is_some_and(|v| (0..=1_000_000).contains(&v));
    }
    if !matches!(
        c.role.as_str(),
        "button" | "switch" | "tab" | "tool" | "text" | "field" | "slider"
    ) || s.value.is_some()
        || s.target.role != "any"
    {
        return false;
    }
    match (s.op.as_str(), s.expect.kind.as_str()) {
        ("move", "pointer_at") => true,
        ("right_click", "menu_opened") => f.menu_at.is_none(),
        ("double_click", "text_selected") => {
            matches!(c.role.as_str(), "field" | "text")
                && f.selection_at.is_none()
                && !policy::consequential(&c.name)
                && !policy::consequential(&c.within)
        }
        _ => false,
    }
}

pub(super) fn satisfied(f: &Frame, s: &Step, c: &Control) -> bool {
    match s.op.as_str() {
        "move" => f.pointer_at.as_ref() == Some(&c.id),
        "drag" => c.effect == Effect::Slider && c.counter.is_some() && c.counter == position(s),
        _ => false,
    }
}

pub(super) fn verified(a: &Frame, b: &Frame, s: &Step, old: &Control) -> bool {
    if !supported(a, s, old) || satisfied(a, s, old) {
        return false;
    }
    let mut items = b.controls.iter().filter(|v| v.id == old.id);
    let Some(current) = items.next() else {
        return false;
    };
    if items.next().is_some()
        || current.role != old.role
        || current.name != old.name
        || current.within != old.within
        || current.parent != old.parent
        || current.effect != old.effect
        || current.visual
        || current.bounds != old.bounds
    {
        return false;
    }
    match s.op.as_str() {
        "right_click" => b.menu_at.as_ref() == Some(&old.id),
        "double_click" => b.selection_at.as_ref() == Some(&old.id),
        _ => satisfied(b, s, current),
    }
}

pub(super) fn feedback(s: &Step) -> Option<&'static str> {
    match s.op.as_str() {
        "move" => Some("The pointer is on the control."),
        "right_click" => Some("The context menu is open."),
        "double_click" => Some("Text selected."),
        "drag" => Some("Slider position verified."),
        "select" if s.target.role == "selection" => Some(match s.target.name.as_str() {
            "all" => "All text selected.",
            "start" => "The cursor is at the beginning.",
            _ => "The cursor is at the end.",
        }),
        _ => None,
    }
}
