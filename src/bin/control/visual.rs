//! A local label can complete an already known operation. It never
//! supplies coordinates to an input command or invents an operation.
use super::{Bounds, Node, Result, Snapshot, capture};
use crate::visual::Label;
use serde_json::Value;
use std::time::{Duration, Instant};

pub(super) struct Candidate {
    pub index: usize,
    pub handle: u64,
    selector: Value,
    parent: usize,
    label: Bounds,
    acquired: Instant,
    pub(super) icon: bool,
}

use crate::visual::normalized;

fn label_bounds(labels: &[Label], requested: &str, region: Bounds) -> Result<Option<Bounds>> {
    let requested = normalized(requested);
    let mut matches = labels.iter().filter(|l| normalized(&l.text) == requested);
    let Some(label) = matches.next() else {
        return Ok(None);
    };
    if matches.next().is_some() {
        return Err("ambiguous_label");
    }
    let [x, y, w, h] = label.bounds;
    let bounds = Bounds {
        x: region.x + x * region.width,
        y: region.y + y * region.height,
        width: w * region.width,
        height: h * region.height,
    };
    if !region.contains(bounds) || bounds.width < 3. || bounds.height < 4. {
        return Err("unreliable_label");
    }
    Ok(Some(bounds))
}

// OCR may veto a numeric AX reading, never supply one. The approved
// parent crop contains the row. An independent, exact state cue anywhere
// in it must agree. A word in the control's own name is not a state cue.
fn verify_state_text(labels: &[Label], requested: &str, value: i64) -> Result<()> {
    let requested = normalized(requested);
    for label in labels {
        let text = normalized(&label.text);
        if text == requested {
            continue;
        }
        match text.as_str() {
            "on" | "enabled" | "checked" if value != 1 => return Err("conflicting_state"),
            "off" | "disabled" | "unchecked" if value != 0 => return Err("conflicting_state"),
            "mixed" | "indeterminate" | "partially checked" => return Err("ambiguous_state"),
            _ => {}
        }
    }
    Ok(())
}

/// Require unobscured coverage even for read-only switch labels. Verify
/// routing and the binary AX value independently from recognition.
fn visible_parent(
    state: &Snapshot,
    parent: usize,
    region: Bounds,
    read_switch: bool,
) -> Result<Option<(usize, i64)>> {
    state.window.uncovered(region)?;
    if !read_switch {
        return Ok(None);
    }
    let mut switches = state.nodes.iter().enumerate().filter(|(i, n)| {
        state.parents[*i] == Some(parent)
            && matches!(n.role.as_str(), "AXSwitch" | "AXCheckBox")
            && n.name.is_empty()
            && n.enabled
    });
    let (index, switch) = switches.next().ok_or("missing_switch")?;
    let bounds = switch
        .bounds
        .filter(|b| region.contains(*b))
        .ok_or("missing_bounds")?;
    let Some(value @ (0 | 1)) = state.elements[index].numeric_state("AXValue")? else {
        return Err("ambiguous_switch");
    };
    if switches.next().is_some() {
        return Err("ambiguous_switch");
    }
    state.routed_target(
        index,
        bounds.x + bounds.width / 2.,
        bounds.y + bounds.height / 2.,
    )?;
    Ok(Some((index, value)))
}

pub(super) fn inspect(
    state: &Snapshot,
    r: &Value,
    parent: usize,
    deadline: Instant,
    fresh_read: Option<(i64, capture::Preflight)>,
    prepared: Option<&capture::Prepared>,
) -> Result<Option<Candidate>> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(150));
    let name = r["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 512 && !crate::privacy::sensitive(s))
        .ok_or("invalid_label")?;
    let within = r["within"].as_str().ok_or("invalid_parent")?;
    let role = r["role"].as_str().ok_or("invalid_role")?;
    let picked = r["picked"] == true;
    let container = state.nodes.get(parent).ok_or("invalid_parent")?;
    if container.name != within
        || container.secure
        || !matches!(
            (role, container.role.as_str()),
            ("tab", "AXTabGroup") | ("tool", "AXToolbar") | ("switch", "AXGroup")
        )
    {
        return Err("unsafe_parent");
    }
    if picked {
        // The retained identity and unique toolbar suffice for a local
        // picker. A name alone cannot select a toolbar or authorize input.
        if role != "tool"
            || normalized(name) != "rectangle"
            || state.nodes.iter().filter(|n| n.role == "AXToolbar").count() != 1
        {
            return Err("ambiguous_toolbar");
        }
    } else if within.trim().is_empty()
        || state
            .nodes
            .iter()
            .filter(|n| normalized(&n.name) == normalized(within))
            .count()
            != 1
    {
        return Err("ambiguous_parent");
    }
    let region = container.bounds.ok_or("missing_bounds")?;
    let read_switch = role == "switch" && r["read_only"] == true && !picked;
    // Only a single integrated ax_snapshot can supply the fresh
    // pre-capture privacy check. Separate calls always re-read the tree.
    if fresh_read.is_none() {
        state.verify_capture()?;
    }
    let routed = visible_parent(state, parent, region, read_switch)?;
    if let Some((value, _)) = fresh_read.as_ref()
        && routed.map(|v| v.1) != Some(*value)
    {
        return Err("changed_switch");
    }
    let icon_allowed = role == "tool" && normalized(name) == "rectangle";
    let (labels, acquired) = capture::labels(
        &state.window,
        region,
        deadline,
        icon_allowed,
        prepared,
        fresh_read.map(|(_, permission)| permission),
        || {
            if read_switch {
                let fresh = Snapshot::read(state.window.pid, Some(state.window.window_id), 512)?;
                if fresh.unsafe_to_capture()
                    || state.window != fresh.window
                    || state.root != fresh.root
                    || state.nodes != fresh.nodes
                    || state.parents != fresh.parents
                    || state.elements != fresh.elements
                {
                    return Err("changed_switch_scope");
                }
            } else {
                state.verify_capture()?;
            }
            Ok(())
        },
    )?;
    let icon = labels.iter().any(|l| l.icon);
    if picked && !icon {
        return Ok(None);
    }
    if visible_parent(state, parent, region, read_switch)? != routed {
        return Err("changed_visibility");
    }
    if labels.iter().any(|l| crate::privacy::sensitive(&l.text)) {
        return Err("blocked_recognition");
    }
    let Some(label) = label_bounds(&labels, name, region)? else {
        return Ok(None);
    };
    let mut candidates = state.nodes.iter().enumerate().filter(|(i, n)| {
        state.parents[*i] == Some(parent) && n.bounds.is_some_and(|b| b.contains(label))
    });
    let Some((index, node)) = candidates.next() else {
        return Ok(None);
    };
    if icon {
        // A radio control's own border or a neighboring shape must never
        // count as a tool glyph. Require an inset, centered symbol.
        let cell = node.bounds.ok_or("missing_bounds")?;
        if !icon_allowed
            || label.width > cell.width * 0.8
            || label.height > cell.height * 0.8
            || (label.x + label.width / 2. - cell.x - cell.width / 2.).abs() > cell.width * 0.1
            || (label.y + label.height / 2. - cell.y - cell.height / 2.).abs() > cell.height * 0.1
        {
            return Err("uncertain_tool");
        }
    }
    if candidates.next().is_some()
        || !node.enabled
        || !node.name.is_empty()
        || !matches!(
            (role, node.role.as_str()),
            ("tab" | "tool", "AXRadioButton") | ("switch", "AXCheckBox" | "AXSwitch")
        )
    {
        return Err("ambiguous_visual_target");
    }
    let target = &state.elements[index];
    if let Some((expected, value)) = routed {
        if expected != index {
            return Err("wrong_switch");
        }
        verify_state_text(&labels, name, value)?;
        state.routed_target(
            index,
            label.x + label.width / 2.,
            label.y + label.height / 2.,
        )?;
    } else if state
        .app
        .hit(label.x + label.width / 2., label.y + label.height / 2.)?
        != *target
    {
        return Err("unexpected_hit");
    }
    if Node::read(target, index)? != *node
        || Node::read(&state.elements[parent], parent)? != *container
        || Instant::now() > deadline
    {
        return Err("stale_visual_target");
    }
    let handle = r["id"].as_u64().ok_or("missing_id")?;
    Ok(Some(Candidate {
        index,
        handle,
        selector: r.clone(),
        parent,
        label,
        acquired,
        icon,
    }))
}

pub(super) fn recheck(
    state: &Snapshot,
    previous: Candidate,
    deadline: Instant,
    prepared: Option<&capture::Prepared>,
) -> Result<Instant> {
    let current = inspect(
        state,
        &previous.selector,
        previous.parent,
        deadline,
        None,
        prepared,
    )?
    .ok_or("missing_visual_target")?;
    let a = current.label;
    let b = previous.label;
    if current.index != previous.index
        || current.icon != previous.icon
        || [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height]
            .iter()
            .any(|d| d.abs() > 1.)
    {
        return Err("changed_visual_target");
    }
    Ok(current.acquired + Duration::from_millis(100))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a18_state_text_can_veto_a_switch_read_but_its_name_is_not_a_state() {
        let label = |text: &str| Label {
            text: text.into(),
            bounds: [0.25, 0.5, 0.15, 0.1],
            icon: false,
        };
        for (text, value) in [(" Off ", 0), ("ON", 1), ("Enabled", 1), ("Unchecked", 0)] {
            let row = [label("Always on"), label(text)];
            assert!(verify_state_text(&row, "Always on", value).is_ok());
            assert!(verify_state_text(&row, "Always on", 1 - value).is_err());
        }
        assert!(verify_state_text(&[label(" On ")], "on", 0).is_ok());
        assert!(verify_state_text(&[label("Alerts"), label("Mixed")], "Alerts", 0).is_err());
        let both = [label("Alerts"), label("On"), label("Off")];
        assert!(verify_state_text(&both, "Alerts", 1).is_err());
    }

    #[test]
    fn a18_reject_duplicate_or_missing_labels_and_map_offsets() {
        let region = Bounds {
            x: -150.,
            y: 50.,
            width: 200.,
            height: 100.,
        };
        let label = || Label {
            text: " Alerts ".into(),
            bounds: [0.25, 0.5, 0.15, 0.1],
            icon: false,
        };
        let b = label_bounds(&[label()], "alerts", region).unwrap().unwrap();
        assert_eq!([b.x, b.y, b.width, b.height], [-100., 100., 30., 10.]);
        assert!(label_bounds(&[label(), label()], "Alerts", region).is_err());
        assert!(label_bounds(&[label()], "Other", region).unwrap().is_none());
    }
}
