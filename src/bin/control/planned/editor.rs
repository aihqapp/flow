//! A focused document can attest one empty buffer. Neither the original
//! contents nor the verification readback crosses the controller boundary.
use super::super::Element;
use super::{Node, Result, Snapshot, Value, json};

// Some text areas fail AXDescription with kAXErrorFailure even though
// AXValue, AXTitle and AXPlaceholderValue remain independently readable.
// Do not use this exception for planner layouts or screenshots.
pub(in super::super) fn omit_missing_description(
    node: &mut Node,
    element: &Element,
) -> Result<bool> {
    if node.role == "AXTextArea"
        && node.incomplete_text
        && !node.secure
        && node.name.is_empty()
        && element.outline_text("AXDescription") == Err("unknown_description")
        && element.outline_text("AXValue")? == node.value
        && element.outline_text("AXTitle")?.is_empty()
        && element.outline_text("AXPlaceholderValue")?.is_empty()
    {
        node.incomplete_text = false;
        return Ok(true);
    }
    Ok(false)
}

pub(super) struct Proof {
    identity: String,
    generation: u64,
    expected: String,
}

impl Proof {
    pub(super) fn new(identity: &str, generation: u64, text: &str) -> Self {
        Self {
            identity: identity.into(),
            generation,
            expected: text.into(),
        }
    }
}

pub(super) fn status(
    identity: &str,
    generation: u64,
    text: &str,
    proof: Option<&Proof>,
) -> Option<&'static str> {
    match proof {
        Some(written)
            if written.generation == generation
                && written.identity == identity
                && written.expected == text =>
        {
            Some("matched")
        }
        None if text.is_empty() => Some("empty"),
        _ => None,
    }
}

pub(super) fn redact(item: &mut Value, node: &Node, status: Option<&str>) {
    if matches!(
        node.role.as_str(),
        "AXTextArea" | "AXTextField" | "AXComboBox"
    ) {
        item["value"] = Value::Null;
        // Some editors mirror the buffer in their description.
        if !node.value.is_empty() && node.name.contains(&node.value) {
            item["name"] = json!("");
        }
    }
    if node.role == "AXTextArea"
        && let Some(status) = status
    {
        item["operation"] = json!("fill_editor");
        item["editor_status"] = json!(status);
    }
}

pub(super) fn payload(action: &Value) -> Result<&str> {
    action["value"]
        .as_str()
        .filter(|text| {
            !text.trim().is_empty()
                && text.len() <= 1024
                && !text.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
                && !crate::privacy::sensitive(text)
        })
        .ok_or("invalid_editor_text")
}

fn other_purpose(label: &str) -> bool {
    crate::privacy::blocked("Editor", "", label)
        || label
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| {
                matches!(
                    part,
                    "url"
                        | "address"
                        | "search"
                        | "searchfield"
                        | "addressbar"
                        | "recipient"
                        | "submit"
                        | "otp"
                        | "authentication"
                        | "chat"
                        | "comment"
                )
            })
}

// A readback for an editor-opening action, independent of AXPress. No text
// or writable handle is exported. An absent AXValue is not an empty value.
pub(super) fn blank_editor(state: &Snapshot, index: usize) -> bool {
    let node = &state.nodes[index];
    let target = &state.elements[index];
    node.role == "AXTextArea"
        && !node.secure
        && !node.incomplete_text
        && node.enabled
        && node.value.is_empty()
        && !other_purpose(&node.identifier)
        && !other_purpose(&node.name)
        && node.bounds.is_some_and(|b| state.window.bounds.contains(b))
        && state.front().is_ok()
        && (state.app.element("AXFocusedUIElement").as_ref() == Some(target)) == node.focused
        && !target.flag("AXHidden")
        && target.writable_text("") == Ok(true)
}

// Some tables flatten section headings into AXRows. Only distinguish
// them in a consistent single-column structure with nested data rows.
// A static-only table is not enough evidence for a section boundary.
fn section_rows(nodes: &[Node], parents: &[Option<usize>], rows: &[usize]) -> Option<Vec<bool>> {
    let only_child = |parent| {
        let mut hits = parents
            .iter()
            .enumerate()
            .filter(|(_, p)| **p == Some(parent));
        let (index, _) = hits.next()?;
        hits.next().is_none().then_some(index)
    };
    let mut headings = Vec::with_capacity(rows.len());
    for &index in rows {
        let cell = only_child(index)?;
        if nodes[cell].role != "AXCell" {
            return None;
        }
        let content = only_child(cell)?;
        let header = match nodes[content].role.as_str() {
            "AXStaticText" if !parents.contains(&Some(content)) => true,
            "AXRow" => false,
            _ => return None,
        };
        if header && headings.last() == Some(&true) {
            return None;
        }
        headings.push(header);
    }
    (headings.first() == Some(&true) && headings.last() == Some(&false)).then_some(headings)
}

// The native table may be much taller than its viewport. Export only
// counts and selection evidence, never collection text.
pub(super) fn collection(state: &Snapshot, index: usize, ids: &[String], item: &mut Value) {
    let table = &state.elements[index];
    let Ok(rows) = table.elements("AXRows", 513) else {
        return;
    };
    let Ok(selected) = table.elements("AXSelectedRows", 2) else {
        return;
    };
    let indices: Vec<_> = state
        .parents
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (*p == Some(index) && state.nodes[i].role == "AXRow").then_some(i))
        .collect();
    if rows.len() > 512
        || selected.len() > 1
        || rows.len() != indices.len()
        || rows
            .iter()
            .zip(&indices)
            .any(|(row, &i)| *row != state.elements[i])
    {
        return;
    }
    let position = selected
        .first()
        .and_then(|row| rows.iter().position(|e| e == row));
    if position.is_none() && !selected.is_empty() {
        return;
    }
    if let Some(headings) = section_rows(&state.nodes, &state.parents, &indices) {
        if position.is_some_and(|i| headings[i]) {
            return;
        }
        item["group_count"] = json!(headings.iter().filter(|v| **v).count());
        item["after_group"] = json!(position.is_some_and(|i| i > 0 && headings[i - 1]));
    }
    item["row_count"] = json!(rows.len());
    item["selected_row"] = json!(position.map_or("", |p| ids[indices[p]].as_str()));
}

// Require one focused scroll-backed editor. Native toolbars may have their
// own search fields. Do not treat web views, forms or chat as documents.
fn standalone(nodes: &[Node], parents: &[Option<usize>], index: usize) -> bool {
    let node = &nodes[index];
    if node.role != "AXTextArea"
        || !matches!(node.subrole.as_str(), "" | "AXUnknown")
        || !node.enabled
        || !node.focused
        || node.bounds.is_none()
        || other_purpose(&node.name)
        || other_purpose(&node.identifier)
        || nodes[0].role != "AXWindow"
        || nodes[0].subrole != "AXStandardWindow"
        || !parents[index].is_some_and(|i| nodes[i].role == "AXScrollArea")
    {
        return false;
    }
    let in_toolbar = |mut i: usize| {
        while let Some(p) = parents[i] {
            if nodes[p].role == "AXToolbar" {
                return true;
            }
            i = p;
        }
        false
    };
    nodes.iter().enumerate().all(|(i, n)| {
        !n.secure
            && !n.incomplete_text
            && match n.role.as_str() {
                "AXWindow" => i == 0,
                "AXTextArea" => i == index && !in_toolbar(i),
                "AXTextField" => n.subrole == "AXSearchField" && !n.focused && in_toolbar(i),
                "AXWebArea" | "AXSheet" | "AXComboBox" | "AXDialog" | "AXSystemDialog" => false,
                "AXButton" => {
                    matches!(
                        n.subrole.as_str(),
                        "AXCloseButton"
                            | "AXZoomButton"
                            | "AXMinimizeButton"
                            | "AXFullScreenButton"
                    ) || ((in_toolbar(i)
                        || parents[i].is_some_and(|j| nodes[j].role == "AXScrollBar"))
                        && !n.name.split(|c: char| !c.is_alphanumeric()).any(|w| {
                            matches!(
                                w.to_ascii_lowercase().as_str(),
                                "submit" | "send" | "post" | "publish" | "execute" | "run"
                            )
                        }))
                }
                _ => true,
            }
    })
}

pub(super) fn attested(state: &Snapshot, index: usize) -> bool {
    let node = &state.nodes[index];
    let target = &state.elements[index];
    standalone(&state.nodes, &state.parents, index)
        && !state.truncated
        && node.bounds.is_some_and(|b| state.window.bounds.contains(b))
        && state
            .root
            .outline_text("AXDocument")
            .is_ok_and(|d| d.is_empty() || d.starts_with("file:///"))
        && state.root.numeric_state("AXModal") == Ok(Some(0))
        && state.front().is_ok()
        && state.app.element("AXFocusedUIElement").as_ref() == Some(target)
        && !target.flag("AXHidden")
        && target.writable_text(&node.value) == Ok(true)
}

pub(super) fn recheck(state: &Snapshot, index: usize) -> Result<()> {
    let target = &state.elements[index];
    let mut current = Snapshot::read(state.window.pid, Some(state.window.window_id), 512)?;
    if let Some(node) = current.nodes.get_mut(index) {
        omit_missing_description(node, &current.elements[index])?;
    }
    if current.unsafe_outline()
        || current.root != state.root
        || state.window != current.window
        || current.elements.get(index) != Some(target)
        || current.nodes[index] != state.nodes[index]
        || !attested(&current, index)
    {
        return Err("editor_changed");
    }
    let bounds = state.nodes[index].bounds.ok_or("no_editor_bounds")?;
    target.system_hit(bounds.x + bounds.width / 2., bounds.y + bounds.height / 2.)?;
    if !target.writable_text("")? {
        return Err("editor_changed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::super::Bounds;
    use super::*;

    fn node(role: &str) -> Node {
        Node {
            reference: "c3".into(),
            role: role.into(),
            subrole: String::new(),
            name: String::new(),
            value: String::new(),
            enabled: true,
            focused: role == "AXTextArea",
            hidden: false,
            secure: false,
            identifier: String::new(),
            incomplete_text: false,
            bounds: Some(Bounds {
                x: 0.,
                y: 0.,
                width: 500.,
                height: 400.,
            }),
        }
    }

    #[test]
    fn a_group_boundary_needs_one_static_cell_followed_by_nested_data_rows() {
        let mut nodes = [
            node("AXTable"),
            node("AXRow"),
            node("AXRow"),
            node("AXCell"),
            node("AXCell"),
            node("AXStaticText"),
            node("AXRow"),
        ];
        let parents = [None, Some(0), Some(0), Some(1), Some(2), Some(3), Some(4)];
        assert_eq!(
            section_rows(&nodes, &parents, &[1, 2]),
            Some(vec![true, false])
        );
        assert_eq!(section_rows(&nodes, &parents, &[2, 1]), None);
        nodes[6] = node("AXStaticText");
        assert_eq!(section_rows(&nodes, &parents, &[1, 2]), None);
        nodes[5] = node("AXRow");
        nodes[6] = node("AXRow");
        assert_eq!(section_rows(&nodes, &parents, &[1, 2]), None);
    }

    #[test]
    fn attest_only_the_empty_document_editor_without_exporting_its_value() {
        let mut nodes = vec![node("AXWindow"), node("AXScrollArea"), node("AXTextArea")];
        nodes[0].subrole = "AXStandardWindow".into();
        let parents = [None, Some(0), Some(1), Some(0)];
        assert!(standalone(&nodes, &parents, 2));
        let area = &nodes[2];
        let mut item = json!(area);
        redact(&mut item, area, status("a3", 1, &area.value, None));
        assert!(item["value"].is_null());
        assert_eq!(item["operation"], "fill_editor");
        assert_eq!(item["editor_status"], "empty");
        for other in [
            "AXWebArea",
            "AXTextField",
            "AXButton",
            "AXSheet",
            "AXTextArea",
            "AXComboBox",
        ] {
            nodes.push(node(other));
            assert!(!standalone(&nodes, &parents, 2));
            nodes.pop();
        }
        nodes[2].focused = false;
        assert!(!standalone(&nodes, &parents, 2));
        nodes[2].focused = true;
        nodes[2].secure = true;
        assert!(!standalone(&nodes, &parents, 2));
        nodes[2].secure = false;
        for label in ["Search", "Address", "Sign in", "OTP"] {
            nodes[2].name = label.into();
            assert!(!standalone(&nodes, &parents, 2));
        }
        nodes[2].name.clear();
        nodes[2].enabled = false;
        assert!(!standalone(&nodes, &parents, 2));
    }

    #[test]
    fn readback_is_bound_to_exact_value_generation_and_retained_identity() {
        let mut area = node("AXTextArea");
        area.value = "Private draft".into();
        area.name = area.value.clone();
        let proof = Proof::new("a3", 1, &area.value);
        let mut item = json!(area);
        redact(&mut item, &area, status("a3", 1, &area.value, Some(&proof)));
        assert_eq!(item["editor_status"], "matched");
        assert!(!item.to_string().contains(&area.value));
        assert!(status("a3", 1, "", Some(&proof)).is_none());
        assert!(status("a3", 1, &area.value, None).is_none());
        assert!(status("a4", 1, &area.value, Some(&proof)).is_none());
        assert!(status("a3", 2, &area.value, Some(&proof)).is_none());
        assert!(status("a3", 1, "Private draf", Some(&proof)).is_none());
        assert!(payload(&json!({"value":"Example"})).is_ok());
        for bad in ["", "a\n", "a\r", "\u{2028}", "password", &"a".repeat(1025)] {
            assert!(payload(&json!({"value":bad})).is_err());
        }
    }
}
