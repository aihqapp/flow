//! A single observed transition of the same window to its own usable screen.
//! The controller chooses that frame. The request cannot supply coordinates.
use super::{Anchor, Bounds, Control, Effect, Frame, Result, Step, Value, ensure};
use serde::Deserialize;

const NAME: &str = "current window";

pub(super) fn requested(step: &Step) -> bool {
    step.op == "maximize"
        && step.target.role == "window"
        && step.target.name == NAME
        && step.target.within.is_none()
        && step.expect.kind == "maximized"
        && step.expect.target.is_none()
        && step.value.is_none()
        && step.rect.is_none()
}

pub(super) fn control(answer: &Value, anchor: &Anchor, frame: &Frame) -> Option<Control> {
    if answer["frontmost"] != true || !frame.continuous {
        return None;
    }
    let target = Bounds::deserialize(&answer["maximize"]["bounds"]).ok()?;
    let xywh = [target.x, target.y, target.width, target.height];
    if target.width < 1.
        || target.height < 1.
        || xywh.iter().any(|n| n.fract() != 0. || n.abs() > 100_000.)
    {
        return None;
    }
    let actual = &anchor.window.bounds;
    Some(Control {
        id: anchor.root.clone(),
        name: NAME.into(),
        role: "window".into(),
        enabled: true,
        effect: Effect::Maximize,
        bounds: Some(xywh.map(|v| v as i32)),
        selected: Some(crate::visual::fills_display(
            [actual.x, actual.y, actual.width, actual.height],
            xywh,
        )),
        value: serde_json::to_string(actual).ok()?,
        ..Control::default()
    })
}

pub(super) struct Pending {
    generation: u64,
    bounds: [i32; 4],
}

impl Pending {
    pub(super) fn record(c: &Control, generation: u64) -> Option<Self> {
        if c.effect != Effect::Maximize {
            return None;
        }
        Some(Self {
            generation,
            bounds: c.bounds?,
        })
    }

    pub(super) fn check(
        self,
        before: &Anchor,
        after: &Anchor,
        generation: u64,
        control: Option<&Control>,
    ) -> Result<()> {
        let mut expected = before.window.clone();
        expected.bounds = after.window.bounds.clone();
        ensure!(
            self.generation == generation
                && before.root == after.root
                && before.document == after.document
                && expected == after.window
                && control
                    .is_some_and(|c| c.bounds == Some(self.bounds) && c.selected == Some(true)),
            "Window identity or usable screen changed during resize."
        );
        Ok(())
    }
}
