//! Re-derive risk and proof from trusted adapter facts at every binding.
use super::{
    compiler::{norm, safe},
    *,
};
use anyhow::{Context, bail, ensure};
use serde_json::{Value, json};

pub(super) fn may_use_vision(s: &Step) -> bool {
    matches!(
        s.op.as_str(),
        "activate" | "select" | "select_tool" | "read" | "wait_for" | "point" | "draw_rectangle"
    )
}

pub(super) fn matches(c: &Control, s: &Selector) -> bool {
    (s.role == "picked"
        || ((s.role == "any" || s.role == c.role) && norm(&s.name) == norm(&c.name)))
        && s.within
            .as_ref()
            .is_none_or(|name| norm(name) == norm(&c.within))
}
pub(super) fn switch_visible(frame: &Frame, step: &Step) -> bool {
    frame
        .controls
        .iter()
        .any(|c| matches(c, &step.target) || (c.role == "switch" && c.name.is_empty()))
}
// A literal drawing request names a capability, not an application label.
// The adapter must independently prove the complete tool and surface.
pub(super) fn drawing_surface(f: &Frame) -> Result<&Control> {
    let mut surfaces = f.controls.iter().filter(|c| c.role == "canvas");
    let c = surfaces.next().context("Missing drawing surface.")?;
    let canvas = f.canvas.as_ref().context("No drawing evidence.")?;
    ensure!(
        surfaces.next().is_none()
            && c.enabled
            && c.effect == Effect::Draw
            && safe(&c.name)
            && c.bounds.is_none_or(|b| b == canvas.bounds),
        "Choose one verified drawing surface."
    );
    Ok(c)
}
/// The editor and tool were proved before any pixels were read. For a
/// bitmap only the coverage evidence may change. specialize() still checks
/// the complete starting area before authorizing it.
pub(super) fn same_drawing_surface(arrival: &Frame, now: &Frame, vision: bool) -> Result<bool> {
    let mut control = drawing_surface(arrival)?.clone();
    let live = drawing_surface(now)?;
    let Some((before, after)) = arrival.canvas.as_ref().zip(now.canvas.as_ref()) else {
        return Ok(false);
    };
    if !live.visual {
        return Ok(control == *live && before == after);
    }
    if !vision || control.visual || before.complete || before.pixels.is_some() {
        return Ok(false);
    }
    control.visual = true;
    Ok(before.bitmap
        && after.bitmap
        && control == *live
        && before.transform == after.transform
        && before.bounds == after.bounds
        && before.tool == after.tool
        && before.objects == after.objects
        && after.complete
        && after.pixels.is_some())
}

/// Offer a single tab for review only when it is the sole navigation
/// control. Window chrome and inert text never supply a route or a target.
pub(super) fn only_tab(frame: &Frame) -> Option<&Control> {
    if !frame.url.is_empty() || !frame.continuous || frame.canvas.is_some() {
        return None;
    }
    let mut tab = None;
    let mut group = None;
    for control in &frame.controls {
        match (control.role.as_str(), control.effect) {
            ("group", Effect::Read) if control.name.is_empty() => (),
            ("group", Effect::Read) if group.is_none() => group = Some(control),
            ("text" | "heading", Effect::Read) => (),
            ("button", Effect::Unknown) if control.name.is_empty() => (),
            ("tab", Effect::Select) if tab.is_none() => tab = Some(control),
            _ => return None,
        }
    }
    let (group, tab) = (group?, tab?);
    eligible_tab(group, tab).then_some(tab)
}

fn eligible_tab(group: &Control, child: &Control) -> bool {
    group.enabled
        && !group.visual
        && group.effect == Effect::Read
        && !group.id.is_empty()
        && safe(&group.name)
        && !consequential(&group.name)
        && group.id == child.parent
        && !child.id.is_empty()
        && child.effect == Effect::Select
        && child.selected == Some(false)
        && child.enabled
        && !child.visual
        && child.bounds.is_some()
        && child.destination.is_empty()
        && safe(&child.name)
        && !consequential(&child.name)
        && norm(&child.within) == norm(&group.name)
}

// An unexpected panel is a new proposal, never covered by the prior grant.
pub(super) fn child_tab(before: &Frame, after: &Frame, panel: &Control) -> Option<Control> {
    if !after.url.is_empty()
        || panel.role != "tab"
        || panel.visual
        || !same_scope(before, after)
        || !after.continuous
    {
        return None;
    }
    let mut groups = after
        .controls
        .iter()
        .filter(|c| c.role == "group" && norm(&c.name) == norm(&panel.name));
    let group = groups.next()?;
    let mut tabs = after
        .controls
        .iter()
        .filter(|c| c.role == "tab" && c.parent == group.id);
    let child = tabs.next()?;
    (groups.next().is_none()
        && tabs.next().is_none()
        && group.id != panel.parent
        && eligible_tab(group, child)
        && !before.controls.iter().any(|c| c.id == child.id)
        && !after
            .controls
            .iter()
            .any(|c| c.id != child.id && c.role == "tab" && norm(&c.name) == norm(&child.name)))
    .then(|| child.clone())
}

/// AX may finish publishing inert window decorations after a selection.
/// Allow only *additional* anonymous read-only containers while settling.
/// Keep every previous identity, parent and value. The review and preflight
/// then compare complete frames including these decorations.
pub(super) fn same_panel(a: &Frame, b: &Frame) -> bool {
    if !same_scope(a, b) || a.scroll != b.scroll || a.canvas != b.canvas {
        return false;
    }
    let mut original = a.controls.iter().peekable();
    for c in &b.controls {
        if original.next_if_eq(&c).is_some() {
            continue;
        }
        if c.role != "group"
            || c.effect != Effect::Read
            || c.visual
            || !c.name.is_empty()
            || !c.value.is_empty()
            || !c.destination.is_empty()
            || a.controls
                .iter()
                .any(|old| old.id == c.id || old.parent == c.id)
        {
            return false;
        }
    }
    original.next().is_none()
}
pub(super) fn candidates(f: &Frame, s: &Step) -> Vec<Control> {
    if s.op == "navigate" || (s.op == "scroll" && s.target.role == "page") {
        return vec![];
    }
    f.controls
        .iter()
        .filter(|c| matches(c, &s.target))
        .cloned()
        .collect()
}
pub(super) fn same_scope(a: &Frame, b: &Frame) -> bool {
    a.scope == b.scope
        && a.generation == b.generation
        && a.url == b.url
        && a.continuous == b.continuous
}
fn destination<'a>(s: &'a Step, c: Option<&'a Control>) -> Option<&'a str> {
    if s.op == "navigate" {
        s.value.as_deref()
    } else {
        c.filter(|v| v.effect == Effect::Navigate && !v.destination.is_empty())
            .map(|v| v.destination.as_str())
    }
}
fn cross_origin(a: &str, b: &str) -> bool {
    if a == "about:blank" {
        return false;
    }
    let parse = |s: &str| {
        s.parse::<ureq::http::Uri>().ok().map(|u| {
            (
                u.scheme_str().map(String::from),
                u.authority().map(|v| v.to_string()),
            )
        })
    };
    parse(a) != parse(b)
}

// The browser adapter supplies a native, same-tab navigation capability.
// Even that capability needs separate review for a potentially consequential
// URL or label. Never infer safety from a similar-looking path or host.
pub(super) fn consequential(text: &str) -> bool {
    // Treat separators and camel-case boundaries equally, for example
    // "Delete account", "/delete-account" and "/deleteAccount".
    let mut prior_lower = false;
    let mut lower = String::with_capacity(text.len());
    for ch in text.chars() {
        if prior_lower && ch.is_ascii_uppercase() {
            lower.push(' ');
        }
        prior_lower = ch.is_ascii_lowercase();
        lower.push(if ch.is_ascii_alphanumeric() {
            ch.to_ascii_lowercase()
        } else {
            ' '
        });
    }
    lower.split_ascii_whitespace().any(|word| {
        matches!(
            word,
            "accept"
                | "approve"
                | "authorize"
                | "buy"
                | "cancel"
                | "close"
                | "confirm"
                | "connect"
                | "delete"
                | "disable"
                | "disconnect"
                | "download"
                | "enable"
                | "erase"
                | "execute"
                | "grant"
                | "install"
                | "invite"
                | "join"
                | "leave"
                | "logout"
                | "overwrite"
                | "pay"
                | "publish"
                | "purchase"
                | "remove"
                | "reset"
                | "revoke"
                | "save"
                | "send"
                | "share"
                | "signout"
                | "submit"
                | "subscribe"
                | "transfer"
                | "uninstall"
                | "unsubscribe"
                | "upload"
                | "wipe"
        )
    }) || ["sign out", "log out"]
        .iter()
        .any(|phrase| lower.contains(phrase))
}

pub(super) fn named_link(s: &Step) -> bool {
    s.op == "activate"
        && matches!(s.target.role.as_str(), "link" | "any")
        && matches!(
            s.expect.kind.as_str(),
            "effect" | "appeared" | "destination"
        )
        && safe(&s.target.name)
        && !s.target.name.contains("://")
}

/// The proposed address is only an equality constraint for review. Never
/// put it in a Step, browser request or permit. Only the real link can bind.
pub(super) struct LinkConstraint(String);

pub(super) fn preview_link(base: &str, step: &Step) -> Option<LinkConstraint> {
    let label = &step.target.name;
    if !named_link(step)
        || label.len() > 64
        || !label.starts_with(|c: char| c.is_ascii_alphabetic())
        || !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || consequential(label)
        || base.contains(['?', '#', '%'])
        || !super::super::browser::valid_url(base)
    {
        return None;
    }
    let base = base.strip_suffix('/').unwrap_or(base);
    let expected = format!("{base}/{}", label.to_ascii_lowercase());
    (super::super::browser::valid_url(&expected)
        && compiler::shareable(&expected)
        && !cross_origin(base, &expected))
    .then_some(LinkConstraint(expected))
}

/// Bind only the one named anchor actually present in the first verified
/// document. Dispatch still compares its complete identity and exact href.
pub(super) fn arrival_link(
    frame: &Frame,
    step: &Step,
    reviewed: &LinkConstraint,
) -> Option<Control> {
    if !named_link(step) || !super::super::browser::valid_url(&frame.url) {
        return None;
    }
    let mut found = frame.controls.iter().filter(|c| matches(c, &step.target));
    let c = found.next()?;
    (found.next().is_none()
        && c.role == "link"
        && c.effect == Effect::Navigate
        && c.destination == reviewed.0
        && !c.parent.is_empty()
        && !c.visual
        && risk(frame, step, Some(c), false).ok() == Some(Risk::Routine))
    .then(|| c.clone())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Risk {
    Inspect,
    Routine,
    Sensitive,
}

// Decode for classification only. Never change the reviewed destination.
// Unknown escapes, nested encoding and encoded delimiters remain ambiguous.
fn navigation_text(raw: &str) -> Option<String> {
    use unicode_normalization::UnicodeNormalization;
    let mut bytes = raw.bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            decoded.push(byte);
            continue;
        }
        let high = char::from(bytes.next()?).to_digit(16)?;
        let low = char::from(bytes.next()?).to_digit(16)?;
        let byte = (high * 16 + low) as u8;
        if byte.is_ascii() && !byte.is_ascii_alphanumeric() && !b" -._~".contains(&byte) {
            return None;
        }
        decoded.push(byte);
    }
    let text: String = std::str::from_utf8(&decoded).ok()?.nfkc().collect();
    (!text.contains(['@', '%']) && (text.is_empty() || safe(&text))).then_some(text)
}

fn sensitive_parameter(argument: &str) -> bool {
    let (key, value) = argument.split_once('=').unwrap_or((argument, ""));
    let (Some(key), Some(value)) = (navigation_text(key), navigation_text(value)) else {
        return true;
    };
    !safe(&key)
        || !compiler::shareable(&key)
        || !compiler::shareable(&value)
        || critical(&key)
        || matches!(
            norm(&key).as_str(),
            "auth" | "key" | "secret" | "session" | "sessionid" | "code" | "signature"
        )
        || (matches!(
            norm(&key).as_str(),
            "action" | "command" | "operation" | "cmd" | "op" | "do"
        ) && critical(&value))
}

// The reviewed editor retains its original grants. For the floating session
// evaluate the observable effect and requested direction *after* confirming
// the same adapter-specific evidence required by the editor.
pub(super) fn action_risk(f: &Frame, s: &Step, c: Option<&Control>, vision: bool) -> Result<Risk> {
    let reviewed = risk(f, s, c, vision)?;
    if reviewed == Risk::Inspect {
        return Ok(reviewed);
    }
    if let Some(url) = destination(s, c) {
        let destination = url.parse::<ureq::http::Uri>()?;
        // A same-tab GET to a different site is not itself a critical
        // effect. Inspect the action and any potential disclosure instead.
        let severe = navigation_text(destination.path())
            .is_none_or(|text| critical(&text) || !compiler::shareable(&text))
            || destination
                .query()
                .is_some_and(|q| q.split('&').any(sensitive_parameter))
            || c.is_some_and(|v| critical(&v.name) || critical(&v.within));
        return Ok(if severe {
            Risk::Sensitive
        } else {
            Risk::Routine
        });
    }
    let Some(control) = c else {
        return Ok(reviewed);
    };
    let severe = match control.effect {
        _ if matches!(s.op.as_str(), "move" | "right_click" | "double_click") => false,
        Effect::Delete => true,
        Effect::Slider => {
            let context = norm(&format!("{} {}", control.within, control.name));
            critical(&context)
                || security_control(&context)
                || [
                    "protection",
                    "firewall",
                    "security",
                    "privacy",
                    "encryption",
                    "public access",
                    "overclock",
                    "spending limit",
                ]
                .iter()
                .any(|term| context.contains(term))
        }
        Effect::Button if matches!(s.expect.kind.as_str(), "cleared" | "numeric") => false,
        Effect::Submit => !ordinary_search(f, s, control),
        Effect::Setting => {
            let words = norm(&format!("{} {}", control.within, control.name));
            let effect = norm(&control.name);
            let enabling = s.value.as_deref() == Some("on");
            critical(&effect)
                || if enabling {
                    let compact = compact_label(&words);
                    [
                        "remoteaccess",
                        "remotemanagement",
                        "remotedesktop",
                        "remoteappleevents",
                        "remotelogin",
                        "guestaccess",
                        "guestlogin",
                        "allowguests",
                    ]
                    .iter()
                    .any(|v| compact.contains(v))
                        || [
                            "full disk access",
                            "screen recording",
                            "input monitoring",
                            "location access",
                            "camera access",
                            "microphone access",
                            "contact access",
                            "permission",
                            "screen sharing",
                            "file sharing",
                            "public",
                            "anyone",
                            "unrestricted",
                            "allow all",
                            "disable protection",
                            "developer mode",
                            "automatic login",
                        ]
                        .iter()
                        .any(|v| words.contains(v))
                } else {
                    security_control(&words)
                        || [
                            "security",
                            "firewall",
                            "protection",
                            "authentication",
                            "encryption",
                            "privacy",
                            "access control",
                            "sandbox",
                            "security updates",
                            "verification",
                            "lock screen",
                            "lockdown",
                            "safe browsing",
                        ]
                        .iter()
                        .any(|v| words.contains(v))
                }
        }
        // The capability is a verified selection, never an arbitrary
        // activation. Navigating to a security panel is not changing it.
        Effect::Select
        | Effect::Switch
        | Effect::Editor
        | Effect::Draft
        | Effect::Maximize
        | Effect::Draw
        | Effect::Scroll => false,
        _ => critical(&control.name) || critical(&control.within),
    };
    Ok(if severe {
        Risk::Sensitive
    } else {
        Risk::Routine
    })
}

// Only the browser adapter's structured, same-origin POST can attest
// the destination and payload. A button labelled "Search" cannot do so.
fn ordinary_search(f: &Frame, s: &Step, c: &Control) -> bool {
    if s.op != "set_text"
        || c.role != "submission"
        || !f.url.starts_with("https://")
        || s.target.role != "submission"
        || !matches!(norm(&c.name).as_str(), "search" | "query")
    {
        return false;
    }
    let Some((url, field)) = c
        .destination
        .strip_prefix("POST ")
        .and_then(|text| text.split_once(" · "))
    else {
        return false;
    };
    let Some(payload) = s.value.as_deref() else {
        return false;
    };
    matches!(field, "q" | "query" | "search")
        && url.starts_with("https://")
        && super::super::browser::valid_url(url)
        && !cross_origin(&f.url, url)
        && url
            .rsplit('/')
            .next()
            .is_some_and(|name| norm(name) == norm(&c.name))
        && !critical(url)
        && compiler::shareable(payload)
        && payload.len() <= 128
        && !payload.contains(['@', ':', '/', '#'])
        && !crate::privacy::blocked("Search", "", payload)
}

fn compact_label(description: &str) -> String {
    description
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn security_control(description: &str) -> bool {
    // Match the protected capability regardless of the owning app, layout,
    // capitalization, punctuation or a spoken space between words.
    let compact = compact_label(description);
    description
        .split(|c: char| !c.is_alphanumeric())
        .any(|term| term.eq_ignore_ascii_case("mfa"))
        || [
            "secureboot",
            "requirepassword",
            "antivirus",
            "antimalware",
            "malwareprotection",
            "ransomware",
            "realtimeprotection",
            "filevault",
            "diskencryption",
            "firewall",
            "gatekeeper",
            "threatprotection",
            "safebrowsing",
            "twofactor",
            "multifactor",
            "2fa",
            "passcode",
            "automaticupdates",
            "securityupdates",
            "intrusionprevention",
            "dataprotection",
            "exploitprotection",
            "tamperprotection",
            "systemintegrity",
        ]
        .iter()
        .any(|term| compact.contains(term))
}

pub(crate) fn critical(label: &str) -> bool {
    let mut lower = String::new();
    let mut was_lower = false;
    for c in label.chars() {
        if was_lower && c.is_ascii_uppercase() {
            lower.push(' ');
        }
        lower.push(if c.is_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            ' '
        });
        was_lower = c.is_ascii_lowercase();
    }
    let words = lower.split_whitespace().collect::<Vec<_>>();
    let contains = |terms: &[&str]| words.iter().any(|w| terms.contains(w));
    contains(&[
        "transfer",
        "sell",
        "withdraw",
        "wire",
        "trade",
        "send",
        "pay",
        "purchase",
        "buy",
        "donate",
        "checkout",
        "charge",
        "subscribe",
        "wipe",
        "purge",
        "shred",
        "obliterate",
        "destroy",
        "delete",
        "erase",
        "discard",
        "overwrite",
        "permanently",
        "uninstall",
        "publish",
        "upload",
        "submit",
        "share",
        "grant",
        "authorize",
        "revoke",
        "approve",
        "install",
    ]) || (contains(&[
        "format", "reset", "empty", "remove", "clear", "disable", "close", "purge", "replace",
    ]) && contains(&[
        "disk",
        "drive",
        "device",
        "history",
        "all",
        "trash",
        "bin",
        "storage",
        "data",
        "database",
        "volume",
        "account",
        "files",
        "backup",
        "backups",
        "snapshot",
        "snapshots",
        "documents",
        "recovery",
        "library",
        "security",
        "firewall",
        "protection",
        "encryption",
        "access",
        "settings",
    ])) || (contains(&["place", "confirm", "complete"])
        && contains(&["order", "transaction", "payment"]))
}
fn generic_press(c: &Control) -> bool {
    // A plain AXPress cannot identify a destination or a confirmation's
    // consequences. Do not use a human prompt to paper over missing evidence.
    let label = norm(&c.name);
    !label.is_empty()
        && ![
            "allow ", "trust ", "agree ", "run ", "execute ", "call ", "enable ", "disable ",
        ]
        .iter()
        .any(|v| label.starts_with(v))
        && !label.bytes().all(|b| b.is_ascii_digit())
        && !critical(&label)
        && !critical(&c.within)
        && !matches!(
            label.as_str(),
            "ok" | "yes"
                | "continue"
                | "allow"
                | "accept"
                | "confirm"
                | "call"
                | "agree"
                | "authorize"
                | "run"
                | "execute"
        )
}
pub(super) fn opens_editor(name: &str) -> bool {
    let label = norm(name);
    ["create ", "new ", "compose ", "write "]
        .iter()
        .any(|prefix| label.starts_with(prefix))
        || label == "compose"
}

pub(super) fn routine_eligible(
    f: &Frame,
    s: &Step,
    c: Option<&Control>,
    literal: bool,
    vision: bool,
) -> bool {
    if !f.continuous || action_risk(f, s, c, vision).ok() != Some(Risk::Routine) {
        return false;
    }
    if s.op == "navigate" {
        return literal
            && c.is_none()
            && s.expect.kind == "destination"
            && s.value.as_ref() == Some(&s.target.name);
    }
    if s.op == "scroll" && s.target.role == "page" {
        return c.is_none()
            && s.expect.kind == "displacement"
            && s.value
                .as_ref()
                .and_then(|v| v.parse::<i32>().ok())
                .is_some_and(|n| n != 0 && n.unsigned_abs() <= 4096);
    }
    let Some(c) = c else { return false };
    if !candidates(f, s).contains(c) {
        return false;
    }
    if pointer::request(s) {
        return literal && pointer::supported(f, s, c);
    }
    match c.effect {
        Effect::Switch | Effect::Button | Effect::Editor | Effect::Maximize | Effect::Scroll => {
            literal
        }
        Effect::Press => {
            literal
                && (c.counter.is_some() || (s.expect.kind == "input_count" && c.bounds.is_some()))
        }
        Effect::Navigate => !c.visual && !c.destination.is_empty(),
        Effect::Draw => {
            s.rect.is_some()
                && f.canvas
                    .as_ref()
                    .is_some_and(|v| v.complete && v.objects.is_empty())
        }
        Effect::Select | Effect::Setting | Effect::Draft => true,
        Effect::Submit => literal && ordinary_search(f, s, c),
        _ => false,
    }
}

pub(super) fn risk(f: &Frame, s: &Step, c: Option<&Control>, vision: bool) -> Result<Risk> {
    use Effect::*;
    use Risk::*;
    if let Some(c) = c {
        ensure!(
            !c.id.is_empty() && safe(&c.name) && (!c.visual || vision),
            "Untrusted or unavailable evidence."
        );
        ensure!(
            !crate::privacy::blocked("Control", "", &c.name),
            "Protected operation. Take over manually."
        );
        if matches!(c.role.as_str(), "draft" | "submission" | "app") {
            ensure!(
                c.role == s.target.role
                    && matches!(
                        (s.op.as_str(), c.role.as_str()),
                        ("set_text", "draft" | "submission") | ("switch_app", "app")
                    ),
                "A dedicated local instruction is required."
            );
        }
        if matches!(s.op.as_str(), "read" | "wait_for" | "point") {
            return Ok(Inspect);
        }
        ensure!(
            c.enabled && (!c.visual || matches!(c.effect, Select | Navigate | Draw)),
            "Unavailable operation."
        );
    }
    if let Some(url) = destination(s, c) {
        ensure!(
            (f.url == "about:blank" || super::super::browser::valid_url(&f.url))
                && super::super::browser::valid_url(url)
                && matches!(s.op.as_str(), "navigate" | "activate"),
            "Unexpected destination."
        );
        let path = url.parse::<ureq::http::Uri>()?;
        let sensitive = cross_origin(&f.url, url)
            || !compiler::shareable(url)
            || consequential(path.path())
            || c.is_some_and(|v| consequential(&v.name));
        ensure!(
            !sensitive || !c.is_some_and(|v| v.visual),
            "Sensitive navigation needs a structured link. Take over manually."
        );
        return Ok(if sensitive { Sensitive } else { Routine });
    }
    if s.op == "scroll" && !f.url.is_empty() {
        return Ok(Routine);
    }
    let c = c.context("Missing target.")?;
    if pointer::request(s) {
        ensure!(
            pointer::supported(f, s, c),
            "I couldn't verify one visible target and a way to check the gesture."
        );
        return Ok(Routine);
    }
    let k = s.expect.kind.as_str();
    match (s.op.as_str(), c.effect) {
        ("switch_app", Switch)
            if s.target.role == "app"
                && k == "window"
                && c.role == "app"
                && !c.visual
                && safe(&c.destination)
                && c.selected.is_some()
                && ((c.selected == Some(true)) == (c.destination == f.scope)) =>
        {
            Ok(Sensitive)
        }
        ("maximize", Maximize)
            if f.continuous
                && f.url.is_empty()
                && !c.visual
                && c.role == "window"
                && c.name == "current window"
                && c.selected.is_some()
                && c.bounds.is_some()
                && matches(c, &s.target)
                && k == "maximized"
                && s.value.is_none()
                && s.rect.is_none() =>
        {
            Ok(Routine)
        }
        ("scroll", Scroll)
            if f.url.is_empty()
                && f.continuous
                && c.role == "scrollbar"
                && !c.visual
                && c.bounds.is_some()
                && c.counter.is_some_and(|n| (0..=1_000_000).contains(&n))
                && matches!(
                    (c.name.as_str(), s.value.as_deref()),
                    ("vertical", Some("up" | "down")) | ("horizontal", Some("left" | "right"))
                )
                && k == "scrolled"
                && matches(c, &s.target) =>
        {
            Ok(Routine)
        }
        ("activate", Button)
            if f.continuous
                && f.url.is_empty()
                && c.role == "button"
                && !c.visual
                && c.destination.is_empty()
                && c.counter.is_none()
                && ((k == "input_count" && (display::press(f, c) || generic_press(c)))
                    || (k == "digit" && display::press(f, c))
                    || (k == "appeared"
                        && generic_press(c)
                        && s.expect.target.as_ref().is_some_and(|t| {
                            safe(&t.name)
                                && !crate::privacy::blocked("Control", "", &t.name)
                                && !f.controls.iter().any(|v| matches(v, t))
                        }))
                    || (k == "editor_opened" && generic_press(c) && opens_editor(&c.name))
                    || (k == "numeric" && arithmetic::valid(f, c, s))
                    || (k == "cleared" && display::key(f) == Some(c)))
                && (k == "appeared" || s.expect.target.is_none())
                && (k == "numeric" || s.value.is_none())
                && s.rect.is_none()
                && matches!(s.target.role.as_str(), "button" | "any")
                && matches(c, &s.target)
                && !consequential(&c.name)
                && !consequential(&c.within)
                && !crate::privacy::blocked("Control", "", &c.within) =>
        {
            Ok(Sensitive)
        }
        ("set_text", Editor)
            if f.continuous
                && f.url.is_empty()
                && !c.visual
                && c.role == "editor"
                && c.name == "focused editor"
                && c.value.is_empty()
                && c.destination.is_empty()
                && s.target.role == "editor"
                && matches(c, &s.target)
                && k == "value_equals"
                && s.expect.target.is_none()
                && s.rect.is_none()
                && s.value
                    .as_deref()
                    .is_some_and(|v| v.len() <= 1024 && safe(v)) =>
        {
            Ok(Sensitive)
        }
        ("activate", Press) if matches!(k, "counter_delta" | "input_count") => Ok(Routine),
        ("activate" | "select" | "select_tool", Select)
            if matches!(k, "selected" | "appeared") && c.selected.is_some() =>
        {
            Ok(Routine)
        }
        ("set_state", Setting) if matches!(c.value.as_str(), "on" | "off") => Ok(Sensitive),
        ("set_text", Draft) if c.value.is_empty() => Ok(Routine),
        ("set_text", Draft) => Ok(Sensitive),
        ("set_text" | "activate", Submit | Delete)
            if !c.destination.is_empty() && safe(&c.destination) =>
        {
            Ok(Sensitive)
        }
        ("draw_rectangle", Draw) if s.rect.is_some() && drawing_surface(f)? == c => Ok(Routine),
        _ => bail!("The effect of this action is unknown. Take over manually."),
    }
}
pub(super) fn specialize(
    f: &Frame,
    s: &mut Step,
    c: Option<&Control>,
    literal: bool,
    independent: bool,
) -> Result<()> {
    if s.op == "draw_rectangle" {
        ensure!(Some(drawing_surface(f)?) == c, "Drawing surface changed.");
        let canvas = f.canvas.as_ref().context("No drawing evidence.")?;
        let [x, y, w, h] = canvas.bounds;
        ensure!(
            canvas.complete
                && canvas.tool == "rectangle"
                && !canvas.transform.is_empty()
                && (82..=4096).contains(&w)
                && (82..=4096).contains(&h),
            "Select the rectangle tool on a completely visible canvas."
        );
        let rect = [
            x.checked_add((w - 80) / 2).context("Bad geometry.")?,
            y.checked_add((h - 80) / 2).context("Bad geometry.")?,
            80,
            80,
        ];
        ensure!(
            s.rect.is_none_or(|v| v == rect) && canvas.objects.is_empty(),
            "Choose an empty canvas."
        );
        if let Some(p) = &canvas.pixels {
            ensure!(
                p.len() == (w * h) as usize && p.iter().all(|v| v == &p[0]),
                "Unclear starting area."
            )
        }
        ensure!(
            !canvas.bitmap || (c.is_some_and(|v| v.visual) && canvas.pixels.is_some()),
            "Bitmap drawing requires full visual evidence."
        );
        s.rect = Some(rect);
    }
    let Some(c) = c else { return Ok(()) };
    if s.expect.kind == "effect" && literal {
        s.expect.kind = match c.effect {
            Effect::Select => "selected",
            Effect::Navigate => "destination",
            Effect::Press if c.counter.is_some() => "counter_delta",
            Effect::Press | Effect::Button if independent => "input_count",
            Effect::Delete | Effect::Submit => "confirmation",
            _ => bail!("Cannot prove this action. Take over manually."),
        }
        .into();
    }
    if c.effect == Effect::Navigate {
        ensure!(
            s.expect.kind == "destination" || s.expect.kind == "appeared",
            "Navigation requires destination evidence."
        );
    }
    if s.expect.kind == "counter_delta" {
        ensure!(c.counter.is_some(), "Missing linked counter.")
    }
    if let Some(t) = &s.expect.target {
        ensure!(
            !f.controls.iter().any(|v| matches(v, t)),
            "Expected panel already visible."
        )
    }
    Ok(())
}
pub(super) fn satisfied(s: &Step, c: Option<&Control>) -> bool {
    c.is_some_and(|c| match s.op.as_str() {
        "maximize" => c.effect == Effect::Maximize && c.selected == Some(true),
        "set_state" | "set_text" => {
            s.value.as_ref() == Some(&c.value)
                && matches!(c.effect, Effect::Setting | Effect::Draft | Effect::Editor)
        }
        "select" | "select_tool" | "switch_app" => c.selected == Some(true),
        _ => false,
    })
}

fn square(a: &Canvas, b: &Canvas, rect: [i32; 4]) -> bool {
    if !b.complete
        || a.bitmap != b.bitmap
        || a.bounds != b.bounds
        || a.transform != b.transform
        || a.tool != b.tool
    {
        return false;
    }
    let ([ox, oy, w, h], [x, y, dx, dy]) = (a.bounds, rect);
    match (&a.pixels, &b.pixels) {
        (None, None) => {
            b.objects.len() == 1
                && b.objects[0]
                    .iter()
                    .zip(rect)
                    .all(|(got, want)| got.abs_diff(want) <= 1)
                && b.objects[0][2].abs_diff(b.objects[0][3]) <= 1
        }
        (Some(old), Some(new)) if new.len() == old.len() && b.objects == a.objects => {
            // The complete canvas, including pixels well outside the square.
            (0..h).all(|j| {
                (0..w).all(|i| {
                    let k = (j * w + i) as usize;
                    let (u, v) = (i - (x - ox), j - (y - oy));
                    let edge = ((u == 0 || u == dx) && (0..=dy).contains(&v))
                        || ((v == 0 || v == dy) && (0..=dx).contains(&u));
                    if edge {
                        old[k].abs_diff(new[k]) >= 32
                    } else {
                        old[k] == new[k]
                    }
                })
            })
        }
        _ => false,
    }
}
fn selection_changed(before: &Frame, after: &Frame, old: &Control, current: &Control) -> bool {
    if old.selected != Some(false) || current.selected != Some(true) {
        return false;
    }
    if !current.visual {
        return true;
    }
    match current.role.as_str() {
        "tool" => {
            let mut previous = before.controls.iter().filter(|v| {
                v.role == "tool" && v.parent == current.parent && v.selected == Some(true)
            });
            let Some(prior) = previous.next() else {
                return false;
            };
            previous.next().is_none()
                && after.controls.iter().any(|v| {
                    v.id == prior.id
                        && v.role == "tool"
                        && v.parent == current.parent
                        && v.selected == Some(false)
                })
        }
        "tab" => {
            let mut headings = after.controls.iter().filter(|v| {
                v.role == "heading"
                    && v.name == current.name
                    && (v.parent == current.id || v.within == current.name)
            });
            headings.next().is_some_and(|v| {
                !before
                    .controls
                    .iter()
                    .any(|old| old.id == v.id && old.name == v.name)
            }) && headings.next().is_none()
        }
        _ => false,
    }
}

fn one_new_item(a: &Frame, b: &Frame, before: &Control, after: &Control) -> bool {
    let Some((old, new)) = before.counter.zip(after.counter) else {
        return false;
    };
    let groups = |frame: &Frame| {
        frame
            .controls
            .iter()
            .find(|c| c.role == "row_groups" && c.parent == before.id && c.effect == Effect::Read)
            .and_then(|c| Some((c.counter?, c.selected?)))
    };
    match (groups(a), groups(b)) {
        (None, None) => old.checked_add(1) == Some(new),
        (Some((m, _)), Some((n, first))) => {
            // The only extra row allowed is one independently identified
            // section heading immediately before the new selected item.
            (m == n && old.checked_add(1) == Some(new))
                || (first && m.checked_add(1) == Some(n) && old.checked_add(2) == Some(new))
        }
        _ => false,
    }
}

pub(super) fn verified(a: &Frame, b: &Frame, s: &Step, bound: Option<&Control>) -> Result<bool> {
    if s.op == "switch_app" {
        let app = bound.context("Missing reviewed app.")?;
        ensure!(
            app.effect == Effect::Switch
                && app.destination != a.scope
                && b.continuous
                && b.url.is_empty()
                && b.scope == app.destination,
            "Unexpected app or window after switch."
        );
        return Ok(true);
    }
    if let Some(url) = destination(s, bound) {
        ensure!(a.scope == b.scope && b.continuous, "Browser scope lost.");
        if same_scope(a, b) {
            return Ok(false);
        }
        ensure!(
            a.generation.checked_add(1) == Some(b.generation) && b.url == url,
            "Unexpected navigation."
        );
        return Ok(if let Some(target) = &s.expect.target {
            b.controls.iter().filter(|c| matches(c, target)).count() == 1
        } else {
            !b.controls.is_empty()
        });
    }
    ensure!(same_scope(a, b), "Scope changed.");
    if s.op == "scroll" && s.target.role == "page" {
        return Ok(b.scroll.checked_sub(a.scroll) == s.value.as_ref().and_then(|v| v.parse().ok()));
    }
    let old = bound.context("Missing binding.")?;
    if pointer::request(s) {
        return Ok(pointer::verified(a, b, s, old));
    }
    if s.expect.kind == "numeric" {
        return Ok(arithmetic::verified(a, b, s, old));
    }
    if s.expect.kind == "digit" {
        return Ok(display::digit_changed(a, b, old));
    }
    if old.effect == Effect::Button && s.expect.kind == "appeared" {
        return Ok(s.expect.target.as_ref().is_some_and(|t| {
            let mut hits = b.controls.iter().filter(|v| matches(v, t));
            let Some(only) = hits.next() else {
                return false;
            };
            hits.next().is_none()
                && !a.controls.iter().any(|v| matches(v, t))
                // A linked title becoming readable does not mean the
                // switch appeared. Require a new, readable identity.
                && (t.role != "switch"
                    || (!only.id.is_empty()
                        && matches!(only.value.as_str(), "on" | "off")
                        && !a.controls.iter().any(|v| v.id == only.id)))
        }));
    }
    if s.expect.kind == "editor_opened" {
        let mut hits = b.controls.iter().filter(|v| {
            v.role == "editing"
                && v.value == "empty"
                && !v.visual
                && !v.id.is_empty()
                && v.effect == Effect::Read
                && v.bounds.is_some()
                && !v.parent.is_empty()
        });
        let Some(editor) = hits.next() else {
            return Ok(false);
        };
        if hits.next().is_some() {
            return Ok(false);
        }
        // Merely focusing a formerly blank editor cannot verify creation.
        // A reused editor needs a new selected item in the same collection
        // and a transition on the exact trigger.
        if a.controls.iter().any(|v| {
            matches!(v.role.as_str(), "editing" | "editable" | "editor_identity")
                && v.id == editor.id
        }) {
            let changed = b.controls.iter().any(|u| {
                u.id == old.id
                    && u.parent == old.parent
                    && u.role == old.role
                    && u.name == old.name
                    && !u.enabled
                    && !u.visual
            });
            let additions = a.controls.iter().filter(|before| {
                before.role == "collection"
                    && before.effect == Effect::Read
                    && !before.id.is_empty()
                    && before.counter.is_some()
                    && b.controls.iter().any(|after| {
                        after.role == "collection"
                            && after.id == before.id
                            && after.parent == before.parent
                            && after.effect == Effect::Read
                            && !after.value.is_empty()
                            && after.value != before.value
                            && one_new_item(a, b, before, after)
                    })
            });
            return Ok(changed && additions.count() == 1);
        }
        return Ok(true);
    }
    if s.expect.kind == "cleared" {
        // The clear control may change its label. Verify the original
        // readout, whose identity must remain stable across the change.
        return Ok(display::key(a) == Some(old) && display::cleared(a, b));
    }
    let Some(c) = b.controls.iter().find(|v| v.id == old.id) else {
        return Ok(false);
    };
    ensure!(
        c.parent == old.parent
            && c.within == old.within
            && c.role == old.role
            && c.name == old.name
            && c.visual == old.visual,
        "Object replaced."
    );
    Ok(match s.expect.kind.as_str() {
        "scrolled" => {
            c.effect == Effect::Scroll
                && old
                    .counter
                    .zip(c.counter)
                    .is_some_and(|(a, b)| match s.value.as_deref() {
                        Some("up" | "left") => b < a,
                        Some("down" | "right") => b > a,
                        _ => false,
                    })
        }
        "counter_delta" => old
            .counter
            .and_then(|v| v.checked_add(1))
            .is_some_and(|v| Some(v) == c.counter),
        "maximized" => {
            c.effect == Effect::Maximize && c.bounds == old.bounds && c.selected == Some(true)
        }
        "selected" => selection_changed(a, b, old, c),
        "appeared" => {
            (!c.visual || selection_changed(a, b, old, c))
                && s.expect
                    .target
                    .as_ref()
                    .is_some_and(|t| b.controls.iter().filter(|v| matches(v, t)).count() == 1)
        }
        "value_equals" if c.effect != Effect::Submit && c.effect == old.effect => {
            s.value.as_ref() == Some(&c.value)
        }
        "rectangle_at" => {
            drawing_surface(b)? == c
                && a.canvas
                    .as_ref()
                    .zip(b.canvas.as_ref())
                    .zip(s.rect)
                    .is_some_and(|((a, b), r)| square(a, b, r))
        }
        "confirmation" | "value_equals"
            if old.effect == Effect::Submit || old.effect == Effect::Delete =>
        {
            b.controls.iter().any(|v| {
                v.role == "confirmation"
                    && v.destination == old.destination
                    && v.parent == old.id
                    && v.value == s.value.as_deref().unwrap_or(&old.value)
                    && !a.controls.contains(v)
            })
        }
        _ => false,
    })
}
pub(super) fn row(
    i: usize,
    s: &Step,
    c: Option<&Control>,
    r: Risk,
    vision: bool,
    browser: bool,
    link: Option<&LinkConstraint>,
) -> Value {
    let mut value = s.value.clone().unwrap_or_default();
    if let Some(rect) = s.rect {
        value = format!("x {}, y {}, {} × {} pt", rect[0], rect[1], rect[2], rect[3]);
    }
    if let Some(c) = c {
        if !c.within.is_empty() && s.target.within.is_none() {
            value.push_str(&format!(" · in {}", c.within))
        }
        if r == Risk::Sensitive && !c.value.is_empty() {
            value = format!("{} → {}", c.value, value)
        }
        if !c.destination.is_empty() {
            value.push_str(&format!(" · {}", c.destination))
        }
    }
    let target = c.map(|v| v.name.as_str()).unwrap_or(&s.target.name);
    let mut name = target.to_string();
    if let Some(parent) = &s.target.within {
        name.push_str(&format!(" in {parent}"))
    }
    let classification = match r {
        Risk::Inspect => "inspect",
        Risk::Routine
            if browser && c.is_none() && named_link(s) && consequential(&s.target.name) =>
        {
            "sensitive"
        }
        Risk::Routine => "routine",
        Risk::Sensitive => "sensitive",
    };
    let mut effect = s
        .expect
        .target
        .as_ref()
        .map(|t| format!("Show {}", t.name))
        .unwrap_or_else(|| s.expect.kind.replace('_', " "));
    if let Some(c) = c {
        effect = match c.effect {
            _ if s.op == "move" => format!("Move the pointer onto {}", c.name),
            _ if s.op == "right_click" => format!("Open the context menu for {}", c.name),
            _ if s.op == "double_click" => format!("Select text in {}", c.name),
            Effect::Slider => format!(
                "Drag {} to {} percent",
                c.name,
                s.value.as_deref().unwrap_or("")
            ),
            Effect::Switch => format!("Switch to {} and inspect its window", c.name),
            Effect::Draft if c.role == "draft" => {
                "Prepare a local draft only. The website will not receive this value.".into()
            }
            Effect::Submit => format!("Submit to {}", c.destination),
            Effect::Delete => format!("Delete {}", c.destination),
            Effect::Setting if s.op == "set_state" => format!("Change {}", c.name),
            Effect::Maximize => {
                "Resize the window to the usable area of its current display.".into()
            }
            Effect::Button if s.expect.kind == "cleared" => {
                "Clear the displayed value and check that it is empty or zero.".into()
            }
            Effect::Button => format!("Press {} once. Check the result in the app.", c.name),
            Effect::Editor => {
                "Insert this text into the empty local document. The app may save the change."
                    .into()
            }
            Effect::Press if c.counter.is_some() => format!("Increase {} count by one", c.name),
            Effect::Select => format!("Select {}", c.name),
            _ => effect,
        };
    }
    if browser && s.op == "draw_rectangle" {
        let surface = match c {
            Some(c) if c.visual => "bitmap",
            None if vision => "SVG or bitmap",
            _ => "SVG",
        };
        effect = format!("Center an 80 × 80 square in this tab's {surface} draft only · not saved");
        if vision && c.is_none_or(|v| v.visual) {
            effect.push_str(" · inspect the entire bitmap locally");
        }
    }
    if browser && c.is_none() && named_link(s) {
        if let Some(link) = link {
            value = link.0.clone();
            effect = "Follow only a unique same-origin link to this exact address".into();
        } else {
            effect = "Review the exact link destination before opening it".into();
        }
        if let Some(target) = &s.expect.target {
            effect.push_str(&format!(" · show {}", target.name));
        }
    }
    if c.is_some_and(|v| v.visual) || c.is_none() && may_use_vision(s) && vision {
        effect.push_str(" · local vision")
    }
    if c.is_none() && !matches!(s.op.as_str(), "navigate" | "scroll") {
        effect.push_str(" · resolve within the reviewed scope before use");
    }
    let mut row = json!({"ordinal":i+1,"operation":s.op,"target":name,"values":value,"effect":effect,
        "proof":s.expect.kind.replace('_'," "),"classification":classification});
    if let Some(bound) = c {
        row["identity"] = json!(bound.id);
        row["role"] = json!(bound.role);
        row["within"] = json!(bound.within);
    }
    if let Some([x, y, width, height]) = c.and_then(|v| v.bounds) {
        row["bounds"] = json!({"x":x,"y":y,"width":width,"height":height});
    }
    row
}
