//! Fill the visible frame of the display holding most of the window.
//! Geometry comes from NSScreen, never from a model, label or screenshot.
use super::super::{Bounds, Snapshot, events, windows};
use super::{Dispatch, InputStamp, Result, Scope, Value, observer};
use objc2::{class, msg_send, runtime::AnyObject};
use std::time::{Duration, Instant};

fn fills(actual: Bounds, target: Bounds) -> bool {
    let rect = |b: Bounds| [b.x, b.y, b.width, b.height];
    crate::visual::fills_display(rect(actual), rect(target))
}

fn valid(b: Bounds) -> bool {
    b.width > 0.
        && b.height > 0.
        && [b.x, b.y, b.width, b.height]
            .iter()
            .all(|n| n.is_finite() && n.abs() < 1_000_000.)
}

// NSScreen uses the bottom-left of the primary screen as origin. AX uses
// the top left, also in logical points, even on a Retina display.
fn choose(window: Bounds, screens: &[(Bounds, Bounds)]) -> Option<Bounds> {
    let primary = screens.first()?.0;
    if !valid(window) || primary.x != 0. || primary.y != 0. {
        return None;
    }
    let ax = |b: Bounds| Bounds {
        y: primary.height - b.y - b.height,
        ..b
    };
    let mut best = 0.;
    let mut selected = None;
    for &(screen, visible) in screens {
        if !valid(screen) || !valid(visible) || !screen.contains(visible) {
            return None;
        }
        let s = ax(screen);
        let overlap = |a: f64, w: f64, b: f64, v: f64| ((a + w).min(b + v) - a.max(b)).max(0.);
        let area = overlap(s.x, s.width, window.x, window.width)
            * overlap(s.y, s.height, window.y, window.height);
        if area > best {
            best = area;
            selected = Some(ax(visible));
        } else if area == best {
            selected = None;
        }
    }
    selected
}

fn visible_frame(window: Bounds) -> Result<Bounds> {
    events::prepare_mouse()?;
    let mut frames = Vec::new();
    // SAFETY: controller requests run on the main thread. NSScreen's
    // borrowed objects live for this call, and Bounds encodes CGRect.
    unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return Err("display_unavailable");
        }
        let count: usize = msg_send![screens, count];
        if !(1..=64).contains(&count) {
            return Err("display_unavailable");
        }
        for index in 0..count {
            let screen: *mut AnyObject = msg_send![screens,objectAtIndex:index];
            if screen.is_null() {
                return Err("display_unavailable");
            }
            let frame: Bounds = msg_send![screen, frame];
            let visible: Bounds = msg_send![screen, visibleFrame];
            frames.push((frame, visible));
        }
    }
    choose(window, &frames).ok_or("ambiguous_display")
}

pub(super) fn offer(state: &Snapshot) -> Result<Bounds> {
    let root = state.nodes.first().ok_or("missing_window")?;
    if root.role != "AXWindow"
        || root.subrole != "AXStandardWindow"
        || root.secure
        || root.incomplete_text
        || root.bounds != Some(state.window.bounds)
        || state.root.flag("AXMinimized")
        || !state.root.resizable_window()
    {
        return Err("window_not_resizable");
    }
    state.front()?;
    visible_frame(state.window.bounds)
}

pub(super) fn requested(action: &Value, expected: Bounds) -> bool {
    action.get("handle").is_none()
        && serde_json::from_value::<Bounds>(action["bounds"].clone()).ok() == Some(expected)
}

pub(super) fn apply(
    mut state: Snapshot,
    scope: &mut Scope,
    expected: Bounds,
    generation: u64,
    input: InputStamp,
    guard: &mut Dispatch<'_>,
) -> Result<()> {
    if state.window.bounds == expected || offer(&state)? != expected {
        return Err("window_changed");
    }
    let mut started = false;
    let result = (|| {
        // Move first so a large size cannot push the origin onto a different
        // display. Each setter is called at most once, with its own check.
        for moving in [true, false] {
            let old = state.window.bounds;
            let frame = if moving {
                Bounds {
                    x: expected.x,
                    y: expected.y,
                    ..old
                }
            } else {
                expected
            };
            if frame == old {
                continue;
            }
            state.check()?;
            state.front()?;
            if windows::unavailable()
                || !state.root.resizable_window()
                || visible_frame(old)? != expected
                || scope.check(&state)? != generation
            {
                return Err("scope_changed");
            }
            let before = scope.motion();
            input.check()?;
            guard.check()?;
            guard.started();
            started = true;
            // Some windows apply the size even though the AX setter
            // reports an error. Observe once per poll, never resend, and
            // require both independent readbacks even on a successful call.
            let write = state.root.set_window_geometry(frame, moving);
            if let Err(error) = write
                && error != "geometry_rejected"
            {
                return Err(error);
            }
            let until = Instant::now() + Duration::from_millis(80);
            let matches = |b| b == frame || (!moving && fills(b, frame));
            let applied = loop {
                guard.check()?;
                input.check()?;
                state.front()?;
                observer::drain()?;
                let current = state.root.bounds().ok_or("window_unavailable")?;
                if current != old && !matches(current) {
                    return Err("unexpected_geometry");
                }
                // AX may report completion before Window Server publishes
                // the new geometry. Wait only while both observations name
                // the same window and each frame is exactly old or requested.
                let mut visible =
                    windows::Window::select(state.window.pid, Some(state.window.window_id))?;
                let displayed = visible.bounds;
                visible.bounds = old;
                if visible != state.window || (displayed != old && !matches(displayed)) {
                    return Err("target_changed");
                }
                if matches(current)
                    && displayed == current
                    && (scope.motion() != before || Instant::now() >= until)
                {
                    break current;
                }
                if Instant::now() >= until {
                    write?;
                    return Err("geometry_unconfirmed");
                }
                std::thread::sleep(Duration::from_millis(2));
            };
            state.window.bounds = applied;
            state.check()?;
            scope.accept_geometry(&state, generation, before, moving)?;
        }
        state.front()?;
        input.check()?;
        guard.check()?;
        if !fills(state.window.bounds, expected)
            || visible_frame(state.window.bounds)? != expected
            || scope.check(&state)? != generation
        {
            return Err("geometry_unconfirmed");
        }
        Ok(())
    })();
    if started {
        guard.released(result.is_err());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn maximize_respects_dock_and_menu_bar_on_the_current_display() {
        let screens = [
            (rect(0., 0., 1512., 982.), rect(0., 54., 1512., 890.)),
            (
                rect(-1280., 100., 1280., 800.),
                rect(-1220., 100., 1220., 775.),
            ),
        ];
        assert!(choose(rect(25., 100., 850., 430.), &screens) == Some(rect(0., 38., 1512., 890.)));
        assert!(
            choose(rect(-900., 90., 650., 600.), &screens) == Some(rect(-1220., 107., 1220., 775.))
        );
        assert!(choose(rect(-400., 220., 800., 300.), &screens).is_none());
        assert!(choose(rect(-3500., -1800., 440., 440.), &screens).is_none());
    }
}
