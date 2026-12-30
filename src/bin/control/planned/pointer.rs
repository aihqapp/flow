//! Bind pointer requests to a live AX element. Only discrete observations
//! cross the controller boundary, never a cursor position or selected text.
use super::super::{Element, events};
use super::{Dispatch, InputStamp, Result, Scope, Snapshot, Value, json};
use crate::visual::normalized;

#[derive(Clone, PartialEq)]
pub(super) enum Target {
    Move(bool),
    Menu(bool),
    Select([isize; 2]),
    Slider([f64; 3]),
}

fn context_menu(state: &Snapshot, index: usize) -> bool {
    let target = &state.elements[index];
    let Some(b) = state.nodes[index].bounds else {
        return false;
    };
    let focus = state.app.element("AXFocusedUIElement");
    let menu = focus.and_then(|e| match e.text("AXRole").as_str() {
        "AXMenu" => Some(e),
        "AXMenuItem" => e.element("AXParent"),
        _ => None,
    });
    // Some applications retain keyboard focus on the original editor and
    // attach an AXMenu child while the contextual menu is open.
    let children = target.inventory().ok().flatten().unwrap_or_default();
    menu.into_iter()
        .chain(children)
        .any(|e| visible_menu(&e, state, b))
}

fn visible_menu(menu: &Element, state: &Snapshot, b: super::super::Bounds) -> bool {
    if menu.check_pid(state.window.pid).is_err()
        || menu.text("AXRole") != "AXMenu"
        || menu.flag("AXHidden")
    {
        return false;
    }
    let Some(m) = menu.bounds() else { return false };
    // A menu may open to either side to fit on screen. Require it to
    // touch the target, and have an actual visible item under the cursor
    // hit-test system. Ignore unrelated or dormant menu objects.
    if m.width <= 0.
        || m.height <= 0.
        || m.x > b.x + b.width
        || m.x + m.width < b.x
        || m.y > b.y + b.height
        || m.y + m.height < b.y
    {
        return false;
    }
    menu.inventory().ok().flatten().is_some_and(|items| {
        items.into_iter().any(|item| {
            item.text("AXRole") == "AXMenuItem"
                && item.element("AXParent").as_ref() == Some(menu)
                && item.bounds().is_some_and(|i| {
                    m.contains(i)
                        && item
                            .system_hit(i.x + i.width / 2., i.y + i.height / 2.)
                            .is_ok()
                })
        })
    })
}

fn position([min, value, max]: [f64; 3]) -> i64 {
    ((value - min) / (max - min) * 1_000_000.).round() as i64
}

fn destination([min, value, max]: [f64; 3], percent: u64) -> Option<f64> {
    let next = min + (max - min) * (percent as f64 / 100.);
    (percent <= 100 && min < max && (min..=max).contains(&next) && value != next).then_some(next)
}

impl Target {
    pub(super) fn query(
        state: &Snapshot,
        index: usize,
        request: &Value,
        item: &mut Value,
    ) -> Option<Self> {
        let kind = request["op"].as_str()?;
        let name = request["name"].as_str()?;
        if name.is_empty()
            || normalized(item["name"].as_str()?) != normalized(name)
            || item["bounds"].is_null()
        {
            return None;
        }
        let target = Self::observe(state, index, kind)?;
        match &target {
            Self::Move(on_target) => item["pointer_at"] = json!(on_target),
            Self::Menu(open) => item["menu_at"] = json!(open),
            Self::Select(range) => item["selection_at"] = json!(range[1] > 0),
            Self::Slider(range) => {
                item["operation"] = json!("adjust_slider");
                item["state"] = json!(position(*range));
            }
        };
        if matches!(
            state.nodes[index].role.as_str(),
            "AXTextField" | "AXTextArea"
        ) {
            item["operation"] = json!("pointer_text");
        }
        Some(target)
    }

    fn observe(state: &Snapshot, index: usize, kind: &str) -> Option<Self> {
        let node = &state.nodes[index];
        let element = &state.elements[index];
        if node.secure
            || node.incomplete_text
            || node.name.trim().is_empty()
            || crate::privacy::blocked("Control", "", &node.name)
            || !matches!(
                node.role.as_str(),
                "AXButton"
                    | "AXMenuButton"
                    | "AXSwitch"
                    | "AXCheckBox"
                    | "AXRadioButton"
                    | "AXTextArea"
                    | "AXTextField"
                    | "AXStaticText"
                    | "AXSlider"
            )
            || (!node.enabled && node.role != "AXStaticText")
            || element.flag("AXHidden")
            || !node.bounds.is_some_and(|b| state.window.bounds.contains(b))
        {
            return None;
        }
        state.front().ok()?;
        match kind {
            "move" => Some(Self::Move(events::pointer_at(state, index).ok()?)),
            "right_click"
                if element.actions().ok()?.iter().any(|a| a == "AXShowMenu")
                    || matches!(node.role.as_str(), "AXTextArea" | "AXTextField") =>
            {
                Some(Self::Menu(context_menu(state, index)))
            }
            "double_click"
                if matches!(
                    node.role.as_str(),
                    "AXTextArea" | "AXTextField" | "AXStaticText"
                ) =>
            {
                let range = element.selected_range()?;
                let n = isize::try_from(node.value.encode_utf16().count()).ok()?;
                if range[0] < 0 || range[1] < 0 || range[0].checked_add(range[1])? > n || n == 0 {
                    return None;
                }
                if range[1] > 0 && state.app.element("AXFocusedUIElement").as_ref() != Some(element)
                {
                    return None;
                }
                Some(Self::Select(range))
            }
            "drag" if node.role == "AXSlider" => Some(Self::Slider(element.slider()?)),
            _ => None,
        }
    }

    pub(super) fn apply(
        &self,
        state: &Snapshot,
        index: usize,
        request: &Value,
        scope: &Scope,
        input: InputStamp,
        guard: &mut Dispatch<'_>,
    ) -> Result<()> {
        let generation = request["generation"]
            .as_u64()
            .ok_or("invalid_observation")?;
        let action = &request["action"];
        let kind = action["kind"].as_str().ok_or("unsupported_operation")?;
        if Self::observe(state, index, kind).as_ref() != Some(self) {
            return Err("element_changed");
        }
        match self {
            Self::Move(false) | Self::Menu(false) | Self::Select([_, 0]) => {
                events::pointer_action(state, index, kind, scope, generation, input, guard)
            }
            Self::Slider(range) if action["from"] == position(*range) => {
                let next = destination(
                    *range,
                    action["percent"].as_u64().ok_or("invalid_position")?,
                )
                .ok_or("invalid_position")?;
                let b = state.nodes[index].bounds.ok_or("missing_bounds")?;
                state.check()?;
                state.routed_target(index, b.x + b.width / 2., b.y + b.height / 2.)?;
                if scope.check(state)? != generation
                    || state.elements[index].slider() != Some(*range)
                {
                    return Err("element_changed");
                }
                input.check()?;
                guard.check()?;
                guard.started();
                // A slider exposes a continuous AX range. Set its requested
                // position without guessing a thumb coordinate or direction.
                let result = state.elements[index].set_position(next);
                guard.released(result.is_err());
                result
            }
            _ => Err("stale_pointer_action"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_converts_its_real_range_and_rejects_repeats_or_overshoot() {
        assert_eq!(position([-10., 0., 10.]), 500_000);
        assert_eq!(destination([-10., 0., 10.], 75), Some(5.));
        assert_eq!(destination([-10., 0., 10.], 101), None);
        assert_eq!(destination([-10., 0., 10.], 50), None);
        assert_eq!(destination([3., 3., 3.], 50), None);
    }
}
