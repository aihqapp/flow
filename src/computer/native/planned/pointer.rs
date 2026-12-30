//! The planner names an object and an effect. All hit testing, menu
//! visibility, text selection and slider limits stay in the controller.
use super::{Control, Effect, Frame, Step, Value, json, normalized};

pub(super) fn request(step: &Step) -> bool {
    if step.rect.is_some() || step.expect.target.is_some() || step.target.name.trim().is_empty() {
        return false;
    }
    match (
        step.op.as_str(),
        step.target.role.as_str(),
        step.expect.kind.as_str(),
    ) {
        ("move", "any", "pointer_at")
        | ("right_click", "any", "menu_opened")
        | ("double_click", "any", "text_selected") => step.value.is_none(),
        ("drag", "slider", "position") => percent(step).is_some(),
        _ => false,
    }
}

fn percent(step: &Step) -> Option<u8> {
    let text = step.value.as_deref()?;
    let v = text.parse::<u8>().ok()?;
    (v <= 100 && v.to_string() == text).then_some(v)
}

pub(super) fn action(frame: &Frame, step: &Step, c: &Control, reference: &str) -> Option<Value> {
    if !request(step)
        || c.visual
        || !c.enabled
        || c.bounds.is_none()
        || !matches!(
            c.role.as_str(),
            "button" | "switch" | "tab" | "tool" | "text" | "field" | "slider"
        )
        || normalized(&c.name) != normalized(&step.target.name)
        || frame
            .controls
            .iter()
            .filter(|v| normalized(&v.name) == normalized(&step.target.name))
            .count()
            != 1
    {
        return None;
    }
    match step.op.as_str() {
        "move" if frame.pointer_at.is_none() => Some(json!({"kind":"move","ref":reference})),
        "right_click" if frame.menu_at.is_none() => {
            Some(json!({"kind":"right_click","ref":reference}))
        }
        "double_click"
            if frame.selection_at.is_none() && matches!(c.role.as_str(), "text" | "field") =>
        {
            Some(json!({"kind":"double_click","ref":reference}))
        }
        "drag" if c.role == "slider" && c.effect == Effect::Slider => {
            let target = percent(step)?;
            let from = c.counter.filter(|v| (0..=1_000_000).contains(v))?;
            (from != i64::from(target) * 10_000)
                .then(|| json!({"kind":"drag","ref":reference,"from":from,"percent":target}))
        }
        _ => None,
    }
}

pub(super) fn observed(answer: &Value, frame: &mut Frame, step: &Step) -> anyhow::Result<()> {
    let Some(nodes) = answer["outline"].as_array() else {
        return Ok(());
    };
    let key = match step.op.as_str() {
        "move" => "pointer_at",
        "right_click" => "menu_at",
        "double_click" => "selection_at",
        _ => return Ok(()),
    };
    // A missing field means the controller couldn't bind the requested
    // operation. Never treat missing evidence as a negative observation.
    let mut seen = nodes.iter().filter(|n| n.get(key).is_some());
    let Some(node) = seen.next() else {
        anyhow::ensure!(
            !frame
                .controls
                .iter()
                .any(|c| normalized(&c.name) == normalized(&step.target.name)),
            "Pointer operation unavailable for this target."
        );
        return Ok(());
    };
    anyhow::ensure!(
        seen.next().is_none() && frame.continuous && node[key].is_boolean(),
        "Ambiguous pointer evidence."
    );
    let mut hits = frame.controls.iter().filter(|c| {
        node["identity"] == c.id
            && normalized(&c.name) == normalized(&step.target.name)
            && c.bounds.is_some()
            && !c.visual
    });
    let control = hits
        .next()
        .ok_or_else(|| anyhow::anyhow!("Unbound pointer evidence."))?;
    anyhow::ensure!(hits.next().is_none(), "Ambiguous pointer target.");
    if node[key] == false {
        return Ok(());
    }
    match key {
        "pointer_at" => frame.pointer_at = Some(control.id.clone()),
        "menu_at" => frame.menu_at = Some(control.id.clone()),
        "selection_at" => frame.selection_at = Some(control.id.clone()),
        _ => unreachable!(),
    }
    Ok(())
}
