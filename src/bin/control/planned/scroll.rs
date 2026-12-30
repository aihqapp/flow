//! A native scrollbar reports its range as a fraction. Bind to a real,
//! writable bar instead of sending wheel input to the pointer's location.
use super::{Dispatch, InputStamp, Result, Scope, Snapshot, Value};

pub(super) fn position(state: &Snapshot, index: usize) -> Option<(&'static str, i64)> {
    let node = &state.nodes[index];
    if node.role != "AXScrollBar"
        || !node.enabled
        || node.secure
        || node.incomplete_text
        || !node.bounds.is_some_and(|b| state.window.bounds.contains(b))
    {
        return None;
    }
    let parent = state.parents[index]?;
    let target = &state.elements[index];
    let container = &state.elements[parent];
    let (axis, key) = match target.text("AXOrientation").as_str() {
        "AXVerticalOrientation" => ("vertical", "AXVerticalScrollBar"),
        "AXHorizontalOrientation" => ("horizontal", "AXHorizontalScrollBar"),
        _ => return None,
    };
    if state.nodes[parent].role != "AXScrollArea"
        || container.element(key).as_ref() != Some(target)
        || target.element("AXParent").as_ref() != Some(container)
        || target.flag("AXHidden")
        || container.flag("AXHidden")
    {
        return None;
    }
    Some((axis, target.scroll_position()?))
}

fn destination(axis: &str, direction: &str, from: i64) -> Option<i64> {
    let delta = match (axis, direction) {
        ("vertical", "up") | ("horizontal", "left") => -200_000,
        ("vertical", "down") | ("horizontal", "right") => 200_000,
        _ => return None,
    };
    if !(0..=1_000_000).contains(&from) {
        return None;
    }
    let next = (from + delta).clamp(0, 1_000_000);
    (next != from).then_some(next)
}

pub(super) fn apply(
    state: &Snapshot,
    index: usize,
    action: &Value,
    scope: &Scope,
    generation: u64,
    input: InputStamp,
    guard: &mut Dispatch<'_>,
) -> Result<()> {
    let direction = action["direction"].as_str().ok_or("missing_direction")?;
    state.check()?;
    state.front()?;
    let (axis, from) = position(state, index).ok_or("missing_scrollbar")?;
    let next = destination(axis, direction, from).ok_or("invalid_scroll")?;
    if action["from"] != from || scope.check(state)? != generation {
        return Err("scroll_changed");
    }
    input.check()?;
    guard.check()?;
    guard.started();
    let result = state.elements[index].set_scroll_position(next);
    guard.released(result.is_err());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_each_scroll_to_its_observed_axis_and_reject_no_op() {
        assert_eq!(destination("vertical", "up", 1000), Some(0));
        assert_eq!(destination("horizontal", "right", 500_000), Some(700_000));
        assert_eq!(destination("vertical", "down", 1_000_000), None);
        assert_eq!(destination("horizontal", "up", 10), None);
        assert_eq!(destination("horizontal", "left", i64::MAX), None);
    }
}
