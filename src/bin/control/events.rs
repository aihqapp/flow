//! Quartz events go to a single PID. No global event taps, synthetic
//! modifier-down state or clipboard changes. Only an explicit planned Move
//! can reposition the cursor, after checking the actual window and AX hit.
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

#[cfg(feature = "computer-plans")]
pub(super) fn prepare_mouse() -> Result<()> {
    use objc2::runtime::Bool;
    // SAFETY: the controller services requests on its main thread. AppKit
    // needs a screen context for windowNumberAtPoint. This helper must
    // never activate or create its own windows.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        if app.is_null() {
            return Err("no_mouse_route");
        }
        let policy: isize = msg_send![app, activationPolicy];
        if policy != 2 {
            let changed: Bool = msg_send![app, setActivationPolicy:2isize];
            if !changed.as_bool() {
                return Err("no_mouse_route");
            }
        }
    }
    Ok(())
}

#[cfg(feature = "computer-plans")]
pub(super) fn check_mouse_window(window_id: u32, x: f64, y: f64) -> Result<()> {
    prepare_mouse()?;
    // SAFETY: the screen point has AppKit's (bottom-left) orientation,
    // with the primary display as origin. Zero excludes no windows.
    unsafe {
        let point = Point {
            x,
            y: CGDisplayBounds(CGMainDisplayID()).height - y,
        };
        let hit: isize = msg_send![class!(NSWindow),windowNumberAtPoint:point,belowWindowWithWindowNumber:0isize];
        if hit != window_id as isize || hit <= 0 {
            return Err("obscured_surface");
        }
    }
    Ok(())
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

#[cfg(feature = "computer-plans")]
pub(super) fn draw(
    state: &Snapshot,
    index: usize,
    rect: [i32; 4],
    input: crate::takeover::InputStamp,
    scope: &super::observer::Scope,
    generation: u64,
    permit: &mut super::revoke::Dispatch<'_>,
) -> Result<()> {
    let [x, y, w, h] = rect;
    let area = state.nodes[index].bounds.ok_or("unknown_canvas")?;
    let expected = state.drawing(index)?;
    if rect
        != [
            area.x as i32 + (area.width as i32 - 80) / 2,
            area.y as i32 + (area.height as i32 - 80) / 2,
            80,
            80,
        ]
        || expected["objects"]
            .as_array()
            .is_none_or(|items| !items.is_empty())
    {
        return Err("unsafe_shape");
    }
    let path = (0..=8)
        .map(|i| Point {
            x: f64::from(x + w * i / 8),
            y: f64::from(y + h * i / 8),
        })
        .collect::<Vec<_>>();
    // Allocate every down, drag and matching release before attempting any
    // input. Cleanup never has to allocate or move to an unvisited point.
    let events = path
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            state.routed_target(index, p.x, p.y)?;
            Ok((
                state.mouse(if i == 0 { 1 } else { 6 }, p, 1)?,
                state.mouse(2, p, 1)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    super::revoke::gesture(
        permit,
        8,
        |i| {
            state.check()?;
            state.front()?;
            if expected["sparse"] == true {
                state.window.uncovered(area)?;
            } else {
                state.routed_region(index)?;
            }
            if super::Window::select(state.window.pid, None)? != state.window {
                return Err("ambiguous_window");
            }
            state.routed_target(index, path[i].x, path[i].y)?;
            if scope.check(state)? != generation {
                return Err("target_changed");
            }
            input.check()
        },
        |i, release| {
            if release {
                state.check()?;
            }
            let event = if release { &events[i].1 } else { &events[i].0 };
            // SAFETY: the retained NSEvent records the selected window number.
            // No system-wide input or global button state is used.
            unsafe {
                CGEventSetFlags(event.raw(), 0);
                for field in [91, 92] {
                    CGEventSetIntegerValueField(
                        event.raw(),
                        field,
                        i64::from(state.window.window_id),
                    );
                }
                CGEventPostToPid(state.window.pid, event.raw());
            }
            Ok(())
        },
    )
}

#[cfg(feature = "computer-plans")]
mod live_pointer {
    use super::super::{observer::Scope, revoke::Dispatch};
    use super::*;
    use crate::takeover::InputStamp;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWarpMouseCursorPosition(position: Point) -> i32;
        fn CGEventCreate(source: Raw) -> Raw;
        fn CGEventGetLocation(event: Raw) -> Point;
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }

    fn center(state: &Snapshot, index: usize) -> Result<Point> {
        let b = state.nodes[index].bounds.ok_or("missing_bounds")?;
        if !state.window.bounds.contains(b) || b.width < 3. || b.height < 3. {
            return Err("outside_window");
        }
        Ok(Point {
            x: b.x + b.width / 2.,
            y: b.y + b.height / 2.,
        })
    }

    pub(in super::super) fn pointer_at(state: &Snapshot, index: usize) -> Result<bool> {
        let p = center(state, index)?;
        // SAFETY: a new, retained event reports the current Quartz cursor
        // location, independent of the result of any earlier move.
        let actual = unsafe {
            let event = Object::own(CGEventCreate(null())).ok_or("unknown_position")?;
            CGEventGetLocation(event.raw())
        };
        if (actual.x - p.x).abs() > 1. || (actual.y - p.y).abs() > 1. {
            return Ok(false);
        }
        state.routed_target(index, actual.x, actual.y)?;
        Ok(true)
    }

    // Check both aggregate physical input and held state. A user may have
    // started dragging before Flow sampled the first aggregate counter.
    fn idle(input: InputStamp) -> Result<()> {
        input.check()?;
        // SAFETY: HIDSystemState and the public CGMouseButton constants.
        if (0..=4).any(|button| unsafe { CGEventSourceButtonState(1, button) }) {
            return Err("manual_takeover");
        }
        Ok(())
    }

    fn post(state: &Snapshot, event: &Object) {
        // SAFETY: the retained NSEvent specifies the verified window, and
        // both down and up target only its owning process.
        unsafe {
            CGEventSetFlags(event.raw(), 0);
            for field in [91, 92] {
                CGEventSetIntegerValueField(event.raw(), field, i64::from(state.window.window_id));
            }
            CGEventPostToPid(state.window.pid, event.raw());
        }
    }

    pub(in super::super) fn pointer_action(
        state: &Snapshot,
        index: usize,
        kind: &str,
        scope: &Scope,
        generation: u64,
        input: InputStamp,
        guard: &mut Dispatch<'_>,
    ) -> Result<()> {
        let p = center(state, index)?;
        let check = || guard_input(state, index, scope, generation, p, input);
        if kind == "move" {
            check()?;
            guard.check()?;
            guard.started();
            // SAFETY: CGWarpMouseCursorPosition takes a display point by
            // value. Only an explicit Move command may reposition the
            // cursor. It never posts a mouse down or drag.
            let sent = unsafe { CGWarpMouseCursorPosition(p) } == 0;
            guard.released(!sent);
            return if sent {
                Ok(())
            } else {
                Err("position_rejected")
            };
        }
        let (button, pairs) = match kind {
            "right_click" => (3, 1),
            "double_click" => (1, 2),
            _ => return Err("unsupported_operation"),
        };
        let events = (1..=pairs)
            .map(|count| {
                Ok((
                    state.mouse(button, p, count)?,
                    state.mouse(button + 1, p, count)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        for (down, up) in events {
            check()?;
            guard.check()?;
            guard.started();
            post(state, &down);
            // Never perform a fallible operation while a button is held.
            post(state, &up);
            guard.released(false);
        }
        Ok(())
    }

    fn guard_input(
        state: &Snapshot,
        index: usize,
        scope: &Scope,
        generation: u64,
        p: Point,
        input: InputStamp,
    ) -> Result<()> {
        state.check()?;
        state.routed_target(index, p.x, p.y)?;
        let node = &state.nodes[index];
        let live = super::super::Node::read(&state.elements[index], index)?;
        if live.bounds != node.bounds
            || live.role != node.role
            || live.name != node.name
            || live.subrole != node.subrole
            || live.value != node.value
            || live.secure
            || live.incomplete_text
            || live.enabled != node.enabled
            || scope.check(state)? != generation
        {
            return Err("element_changed");
        }
        idle(input)
    }
}
#[cfg(feature = "computer-plans")]
pub(super) use live_pointer::{pointer_action, pointer_at};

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
