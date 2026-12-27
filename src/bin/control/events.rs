//! Quartz events go to a single PID. No global event taps, synthetic
//! modifier-down state, clipboard changes or cursor warps.
use super::{
    Bounds, Result, Snapshot,
    cf::{Object, Raw},
    input_text,
};
use objc2::{Encode, Encoding, RefEncode, class, msg_send, runtime::AnyObject};
use serde_json::Value;
use std::ptr::null;

unsafe impl Encode for Point {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]);
}
enum CGEvent {}
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(source: Raw, key: u16, down: bool) -> Raw;
    fn CGEventSetType(event: Raw, kind: u32);
    fn CGEventSetIntegerValueField(event: Raw, field: u32, value: i64);
    fn CGDisplayBounds(id: u32) -> Bounds;
    fn CGMainDisplayID() -> u32;
    fn CGEventSetFlags(event: Raw, flags: u64);
    fn CGEventPostToPid(pid: i32, event: Raw);
}

fn coordinate(action: &Value, key: &str) -> Result<i32> {
    action[key]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or("invalid_coordinate")
}

fn point(frame: Bounds, x: i32, y: i32) -> Result<Point> {
    if x < 0 || y < 0 || x as f64 >= frame.width || y as f64 >= frame.height {
        return Err("outside_window");
    }
    Ok(Point {
        x: frame.x + x as f64,
        y: frame.y + y as f64,
    })
}

impl Snapshot {
    fn validate_point(&self, p: Point) -> Result<super::Element> {
        let hit = self.app.hit(p.x, p.y)?;
        self.verify_element(&hit)?;
        Ok(hit)
    }

    fn mouse(&self, event: usize, p: Point, count: isize) -> Result<Object> {
        let frame = self.window.bounds;
        unsafe {
            // NSEvent sets the destination window number. For another process
            // it flips y against the main display, then the destination app
            // interprets the Quartz point relative to its own top-left corner.
            let local = Point {
                x: p.x - frame.x,
                y: CGDisplayBounds(CGMainDisplayID()).height - (p.y - frame.y),
            };
            let context: *mut AnyObject = std::ptr::null_mut();
            let ns: *mut AnyObject = msg_send![
                class!(NSEvent), mouseEventWithType: event,
                location: local, modifierFlags: 0usize, timestamp: 0f64,
                windowNumber: self.window.window_id as isize, context: context,
                eventNumber: 1isize, clickCount: count, pressure: 1f32
            ];
            if ns.is_null() {
                return Err("mouse_failed");
            }
            let raw: *mut CGEvent = msg_send![ns, CGEvent];
            Object::borrow(raw.cast()).ok_or("mouse_failed")
        }
    }

    fn pointer(
        &self,
        kind: &str,
        a: &Value,
        hits: &mut Vec<(Point, super::Element)>,
    ) -> Result<Vec<Object>> {
        let frame = self.window.bounds;
        let start = point(frame, coordinate(a, "x")?, coordinate(a, "y")?)?;
        hits.push((start, self.validate_point(start)?));
        let mut events = Vec::new();
        let mut add = |event: usize, p: Point, count: isize| {
            let e = self.mouse(event, p, count)?;
            events.push(e);
            Ok::<(), &str>(())
        };
        match kind {
            "move" => add(5, start, 0)?,
            "drag" => {
                let end = point(frame, coordinate(a, "x2")?, coordinate(a, "y2")?)?;
                add(1, start, 1)?;
                for i in 1..=8 {
                    let t = f64::from(i) / 8.;
                    let p = Point {
                        x: start.x + (end.x - start.x) * t,
                        y: start.y + (end.y - start.y) * t,
                    };
                    hits.push((p, self.validate_point(p)?));
                    add(6, p, 1)?;
                }
                add(2, end, 1)?;
            }
            "right_click" => {
                add(3, start, 1)?;
                add(4, start, 1)?
            }
            "click" | "double_click" => {
                for count in 1..=if kind == "double_click" { 2 } else { 1 } {
                    add(1, start, count)?;
                    add(2, start, count)?;
                }
            }
            _ => return Err("invalid_action"),
        }
        Ok(events)
    }
}

impl Snapshot {
    pub(super) fn activate(&self) -> Result<()> {
        self.app.activate()?;
        self.root.perform("AXRaise")?;
        for _ in 0..20 {
            if self.front().is_ok() {
                return self.check();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err("activation_failed")
    }

    fn verify_focus(&self) -> Result<super::Element> {
        let field = self.app.element("AXFocusedUIElement").ok_or("no_focus")?;
        self.verify_element(&field)?;
        if !self
            .elements
            .iter()
            .zip(&self.nodes)
            .any(|(e, n)| e == &field && n.focused && !n.secure)
        {
            return Err("focus_changed");
        }
        Ok(field)
    }
}

pub(super) fn send(
    state: &Snapshot,
    a: &Value,
    activate: bool,
    input: crate::takeover::InputStamp,
) -> Result<()> {
    let kind = a["kind"].as_str().ok_or("invalid_action")?;
    let mut flags = 0;
    let mut hits = Vec::new();
    let events = match kind {
        "type" => {
            let field = state.verify_focus()?;
            if !matches!(
                field.text("AXRole").as_str(),
                "AXTextArea" | "AXTextField" | "AXComboBox"
            ) || !field.flag("AXEnabled")
            {
                return Err("not_editable");
            }
            input.check()?;
            return field.set_text("AXSelectedText", input_text(a)?);
        }
        "key" => {
            state.verify_focus()?;
            let (code, modifiers) = crate::shortcut::key(input_text(a)?)?;
            flags = modifiers;
            [true, false]
                .into_iter()
                .map(|down| unsafe {
                    Object::own(CGEventCreateKeyboardEvent(null(), code, down)).ok_or("key_failed")
                })
                .collect::<Result<Vec<_>>>()?
        }
        "scroll" => {
            let x = coordinate(a, "x")?;
            let y = coordinate(a, "y")?;
            if !crate::shortcut::valid_scroll(x, y) {
                return Err("invalid_scroll");
            }
            let frame = state.window.bounds;
            let center = Point {
                x: frame.x + frame.width / 2.,
                y: frame.y + frame.height / 2.,
            };
            hits.push((center, state.validate_point(center)?));
            unsafe {
                // Preserve the window number when constructing a scroll event.
                // Set line, 16.16 fixed-point and pixel deltas on both axes.
                let event = state.mouse(5, center, 0)?;
                CGEventSetType(event.raw(), 22);
                for (offset, delta) in [(0, y), (1, x)] {
                    CGEventSetIntegerValueField(event.raw(), 11 + offset, i64::from(delta));
                    CGEventSetIntegerValueField(event.raw(), 93 + offset, i64::from(delta) << 16);
                    CGEventSetIntegerValueField(event.raw(), 96 + offset, i64::from(delta) * 10);
                }
                vec![event]
            }
        }
        _ => state.pointer(kind, a, &mut hits)?,
    };
    input.check()?;
    if activate && state.front().is_err() {
        state.activate()?
    }
    state.check()?;
    state.front()?;
    if kind == "key" {
        state.verify_focus()?;
    }
    // Activation can rearrange controls even if the frame stays unchanged.
    for (position, expected) in hits {
        if state.validate_point(position)? != expected {
            return Err("target_changed");
        }
    }
    state.front()?;
    // Once started, post the whole pair so no button or key is left down.
    input.check()?;
    for event in events {
        unsafe {
            CGEventSetFlags(event.raw(), flags);
            // kCGMouseEventWindowUnderMousePointer + ...ThatCanHandleThisEvent
            if kind != "key" {
                for field in [91, 92] {
                    CGEventSetIntegerValueField(
                        event.raw(),
                        field,
                        i64::from(state.window.window_id),
                    );
                }
            }
            CGEventPostToPid(state.window.pid, event.raw());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_out_of_bounds_and_translates_negative_display_origins() {
        let frame = Bounds {
            x: -800.,
            y: 12.,
            width: 320.,
            height: 240.,
        };
        assert_eq!(point(frame, 319, 239).unwrap().x, -481.);
        assert!(point(frame, 320, 0).is_err());
        assert!(point(frame, 0, 240).is_err());
        assert!(point(frame, -1, 0).is_err());
    }
}
