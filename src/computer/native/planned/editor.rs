//! The controller keeps editing buffers private. A readback can reflect only
//! the text of one acknowledged write to that same focused document.
use super::{Control, Effect, Frame, Permit, Result, Step, Value, Window, ensure, in_window};

const NAME: &str = "focused editor";

pub(super) struct Write {
    id: String,
    generation: u64,
    text: String,
}

impl Write {
    pub(super) fn record(permit: &Permit) -> Option<Self> {
        let text = input(&permit.step)?;
        Some(Self {
            id: permit.control.as_ref()?.id.clone(),
            generation: permit.generation,
            text: text.to_owned(),
        })
    }
}

pub(super) fn input(step: &Step) -> Option<&str> {
    let text = step.value.as_deref()?;
    (step.op == "set_text"
        && step.target.role == "editor"
        && step.target.name == NAME
        && step.target.within.is_none()
        && step.rect.is_none()
        && step.expect.kind == "value_equals"
        && step.expect.target.is_none()
        && !text.trim().is_empty()
        && text.len() <= 1024
        && !text.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        && !crate::privacy::sensitive(text))
    .then_some(text)
}

pub(super) fn observe(
    answer: &Value,
    window: &Window,
    frame: &mut Frame,
    write: Option<&Write>,
) -> Result<()> {
    // The complete outline, parent chain and identities were already checked
    // by decode. A field cannot opt into this operation by its name.
    let nodes = answer["outline"].as_array().map_or(&[][..], Vec::as_slice);
    let mut candidates = nodes
        .iter()
        .filter(|node| node["operation"] == "fill_editor");
    let Some(node) = candidates.next() else {
        return Ok(());
    };
    ensure!(
        candidates.next().is_none()
            && frame.continuous
            && (answer["document_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty())
                || (answer["document_id"].is_null() && node["untitled_editor"] == true))
            && nodes
                .iter()
                .any(|n| n["identity"] == node["parent"] && n["role"] == "AXScrollArea")
            && node["role"] == "AXTextArea"
            && matches!(node["subrole"].as_str(), Some("" | "AXUnknown"))
            && node["focused"] == true
            && node["enabled"] == true
            && node["secure"] == false
            && node["value"].is_null(),
        "No unique focused document editor."
    );
    let Some(bounds) = in_window(&node["bounds"], &window.bounds) else {
        return Ok(());
    };
    let value = match (node["editor_status"].as_str(), write) {
        (Some("empty"), None) => String::new(),
        (Some("matched"), Some(write))
            if node["identity"] == write.id && frame.generation == write.generation =>
        {
            write.text.clone()
        }
        _ => return Ok(()),
    };
    frame.controls.push(Control {
        id: node["identity"].as_str().unwrap_or_default().into(),
        parent: node["parent"].as_str().unwrap_or_default().into(),
        name: NAME.into(),
        role: "editor".into(),
        value,
        effect: Effect::Editor,
        enabled: true,
        bounds: Some(bounds),
        ..Control::default()
    });
    Ok(())
}
