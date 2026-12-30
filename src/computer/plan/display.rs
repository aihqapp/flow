//! Local evidence for clearing the current numeric value. The displayed
//! value and its identity never become a provider selector or a saved click.
use super::*;

fn numeric(c: &Control) -> bool {
    let text = c.value.trim();
    c.role == "text"
        && c.effect == Effect::Read
        && c.bounds.is_some()
        && !c.visual
        && !text.is_empty()
        && text.len() <= 48
        && text.chars().any(|v| v.is_ascii_digit())
        // A history row such as "7 + 8" is an expression, never a
        // second numeric readout. Only a leading sign is numeric.
        && text.strip_prefix(['+', '-', '−']).unwrap_or(text)
            .chars()
            .all(|v| v.is_ascii_digit() || matches!(v, '.' | ',') || v.is_whitespace())
        && compiler::safe(text)
        && !crate::privacy::blocked("Display", "", &c.name)
}

pub(super) fn readout(f: &Frame) -> Option<&Control> {
    let mut values = f.controls.iter().filter(|c| numeric(c));
    let first = values.next()?;
    (values.next().is_none() && !first.id.is_empty()).then_some(first)
}

fn digit(c: &Control) -> bool {
    c.effect == Effect::Button
        && c.role == "button"
        && c.name.len() == 1
        && c.name.as_bytes()[0].is_ascii_digit()
        && c.enabled
        && c.bounds.is_some()
        && !c.visual
}

// Keep ambiguous short key names and arbitrary presses out of generic
// commands. A set of digits is useful evidence only within one group.
fn keypad(f: &Frame, parent: &str) -> bool {
    let mut seen = [false; 10];
    for c in f.controls.iter().filter(|c| digit(c)) {
        let n = usize::from(c.name.as_bytes()[0] - b'0');
        if seen[n] || c.parent != parent {
            return false;
        }
        seen[n] = true;
    }
    seen.into_iter().all(|v| v)
}

fn local_value(f: &Frame, key: &Control) -> bool {
    let Some(value) = readout(f) else {
        return false;
    };
    let pad = keypad(f, &key.parent);
    if !f.url.is_empty()
        || !f.continuous
        || (!pad && (value.parent != key.parent || f.controls.iter().any(digit)))
    {
        return false;
    }
    local_surface(f, key)
}

fn local_surface(f: &Frame, key: &Control) -> bool {
    let pad = keypad(f, &key.parent);
    f.controls.iter().all(|c| {
        // A keypad's separate delete key is never a candidate for input.
        let editing_key = pad
            && c.parent == key.parent
            && c.effect == Effect::Button
            && c.name.eq_ignore_ascii_case("delete")
            && c.id != key.id;
        !matches!(
            c.role.as_str(),
            "field" | "editor" | "editing" | "submission"
        ) && (editing_key || !policy::consequential(&c.name))
            && !policy::consequential(&c.within)
            && !crate::privacy::blocked("Control", "", &c.name)
    })
}

pub(super) fn local_pad(f: &Frame, key: &Control) -> bool {
    f.continuous && f.url.is_empty() && keypad(f, &key.parent) && local_surface(f, key)
}

pub(super) fn key(f: &Frame) -> Option<&Control> {
    let mut keys = f.controls.iter().filter(|c| {
        c.role == "button"
            && c.effect == Effect::Button
            && c.enabled
            && c.bounds.is_some()
            && !c.visual
            && match compiler::norm(&c.name).as_str() {
                "clear value" | "clear entry" | "clear display" => true,
                "clear" | "all clear" | "ac" | "c" => keypad(f, &c.parent),
                _ => false,
            }
    });
    let key = keys.next()?;
    (keys.next().is_none() && local_value(f, key)).then_some(key)
}

pub(super) fn press(f: &Frame, c: &Control) -> bool {
    digit(c) && keypad(f, &c.parent) && local_value(f, c)
}

pub(super) fn digit_changed(a: &Frame, b: &Frame, key: &Control) -> bool {
    let Some((old, new)) = readout(a).zip(readout(b)) else {
        return false;
    };
    if !press(a, key)
        || old.id != new.id
        || old.parent != new.parent
        || new.value == old.value
        || (new.name != old.name && !(old.name == old.value && new.name == new.value))
    {
        return false;
    }
    // New calculations replace a prior result. Entry in progress appends
    // the requested digit. Never accept an unrelated nearby changed number.
    new.value == key.name || new.value == format!("{}{}", old.value, key.name)
}

pub(super) fn cleared(a: &Frame, b: &Frame) -> bool {
    let Some(old) = readout(a) else { return false };
    let Some(new) = b.controls.iter().find(|c| c.id == old.id) else {
        return false;
    };
    old.parent == new.parent
        && old.role == new.role
        && new.effect == Effect::Read
        && new.bounds.is_some()
        && !new.visual
        && (new.name == old.name || (old.name == old.value && new.name == new.value))
        && old.value != new.value
        && (new.value.is_empty()
            || (numeric(new) && new.value.chars().all(|c| matches!(c, '0' | '.' | ','))))
}
