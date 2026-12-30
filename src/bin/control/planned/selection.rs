//! Support bounded selection shortcuts by reading and setting an AX range.
//! No global keystroke, copied text or user-supplied offset is involved.
use super::{Dispatch, InputStamp, Result, Scope, Snapshot, Value};

#[derive(PartialEq)]
pub(super) struct Selection {
    index: usize,
    pub name: &'static str,
    before: [isize; 2],
    target: [isize; 2],
}

fn range(name: &str, len: isize) -> Option<(&'static str, [isize; 2])> {
    if len <= 0 {
        return None;
    }
    match name {
        "all" => Some(("all", [0, len])),
        "start" => Some(("start", [0, 0])),
        "end" => Some(("end", [len, 0])),
        _ => None,
    }
}

impl Selection {
    pub(super) fn observe(state: &Snapshot, index: usize, name: &str) -> Option<Self> {
        let node = &state.nodes[index];
        if !node.focused
            || !node.enabled
            || node.secure
            || node.incomplete_text
            || !matches!(node.role.as_str(), "AXTextArea" | "AXTextField")
            || !node.bounds.is_some_and(|b| state.window.bounds.contains(b))
        {
            return None;
        }
        let n = isize::try_from(node.value.encode_utf16().count()).ok()?;
        let (name, target) = range(name, n)?;
        let element = &state.elements[index];
        state.front().ok()?;
        if element.flag("AXHidden")
            || state.app.element("AXFocusedUIElement").as_ref() != Some(element)
        {
            return None;
        }
        let before = element.selection()?;
        if before[0] < 0 || before[1] < 0 || before[0].checked_add(before[1])? > n {
            return None;
        }
        Some(Self {
            index,
            name,
            before,
            target,
        })
    }

    pub(super) fn selected(&self) -> bool {
        self.before == self.target
    }

    pub(super) fn apply(
        self,
        state: &Snapshot,
        index: usize,
        request: &Value,
        scope: &Scope,
        input: InputStamp,
        dispatch: &mut Dispatch<'_>,
    ) -> Result<()> {
        if request["action"]["selection"] != self.name || self.selected() || self.index != index {
            return Err("unbound_selection");
        }
        state.check()?;
        if Self::observe(state, index, self.name).as_ref() != Some(&self)
            || request["generation"] != scope.check(state)?
        {
            return Err("selection_changed");
        }
        input.check()?;
        dispatch.check()?;
        dispatch.started();
        let result = state.elements[index].select_range(self.target);
        dispatch.released(result.is_err());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_selection_targets_in_nonempty_text() {
        let n = "a🌒".encode_utf16().count() as isize;
        assert_eq!(range("all", n), Some(("all", [0, 3])));
        assert_eq!(range("end", n), Some(("end", [3, 0])));
        assert_eq!(range("start", 0), None);
        assert_eq!(range("copy", n), None);
    }
}
