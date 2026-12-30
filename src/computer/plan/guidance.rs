//! Presentation only. The final observer owns the coordinates. A proposal,
//! a pre-action review, or an earlier step can never supply an arrow.
use super::*;
use serde_json::{Value, json};

pub(super) fn verified(
    window: &super::super::native::Window,
    frame: &Frame,
    step: &Step,
) -> Option<Value> {
    if !frame.url.is_empty()
        || !frame.continuous
        || frame.generation == 0
        || !(1..=i32::MAX as u32).contains(&window.pid)
        || window.window_id == 0
        || window.launched == 0
        || !matches!(
            step.op.as_str(),
            "read" | "wait_for" | "activate" | "select" | "select_tool" | "set_state" | "point"
        )
    {
        return None;
    }
    let mut matches = frame
        .controls
        .iter()
        .filter(|item| policy::matches(item, &step.target));
    let item = matches.next()?;
    if item.id.is_empty()
        || matches.next().is_some()
        || !compiler::safe(&item.name)
        || crate::privacy::blocked("Control", "", &item.name)
    {
        return None;
    }
    let [x, y, width, height] = item.bounds?;
    let b = &window.bounds;
    if ![b.x, b.y, b.width, b.height]
        .into_iter()
        .all(|v| v.is_finite() && v.abs() < 100_000.)
        || width < 1
        || height < 1
        || f64::from(x) < b.x
        || f64::from(y) < b.y
        || f64::from(x.checked_add(width)?) > b.x + b.width
        || f64::from(y.checked_add(height)?) > b.y + b.height
    {
        return None;
    }
    Some(
        json!({"pid":window.pid, "window_id":window.window_id, "launched":window.launched,
            "bounds":{"x":x, "y":y, "width":width, "height":height},
            "window_bounds":b, "label":item.name,"identity":item.id,"role":item.role,
            "generation":frame.generation,"within":item.within,"operation":step.op}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::native::{Bounds, Window};

    #[test]
    fn guidance_is_a_unique_native_binding_inside_a_live_window() {
        let mut window = Window {
            pid: 42,
            window_id: 100,
            launched: 80,
            app_name: "Fixture".into(),
            bundle_id: "fixture".into(),
            title: "".into(),
            bounds: Bounds {
                x: -500.,
                y: 50.,
                width: 400.,
                height: 200.,
            },
        };
        let mut frame = Frame {
            continuous: true,
            generation: 1,
            controls: vec![Control {
                id: "abc".into(),
                name: "Detail".into(),
                role: "tab".into(),
                bounds: Some([-488, 55, 70, 20]),
                ..Control::default()
            }],
            ..Frame::default()
        };
        let step = compiler::point("Point to Detail")
            .unwrap()
            .unwrap()
            .steps
            .remove(0);
        assert_eq!(
            verified(&window, &frame, &step).unwrap()["bounds"]["x"],
            -488
        );
        frame.controls.push(frame.controls[0].clone());
        assert!(verified(&window, &frame, &step).is_none());
        frame.controls.pop();
        frame.url = "https://fixture.invalid/".into();
        assert!(verified(&window, &frame, &step).is_none());
        frame.url.clear();
        for bad in [
            [-488, 55, 0, 20],
            [-488, 55, 20, -1],
            [-501, 55, 70, 20],
            [-488, 249, 70, 20],
            [i32::MAX, 55, 1, 1],
        ] {
            frame.controls[0].bounds = Some(bad);
            assert!(verified(&window, &frame, &step).is_none());
        }
        frame.controls[0].bounds = Some([-488, 55, 70, 20]);
        window.launched = 0;
        assert!(verified(&window, &frame, &step).is_none());
        window.launched = 1;
        window.bounds.width = f64::NAN;
        assert!(verified(&window, &frame, &step).is_none());
    }
}
