//! Correlate a real, on-screen Window Server ID with a unique standard AX window.
//! AX has no public API to obtain that ID. Never guess among matching frames.
use super::{
    Bounds, Result,
    ax::Element,
    cf::{Object, Raw},
};
use objc2::{class, msg_send, runtime::AnyObject};
use serde::Serialize;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> Raw;
    fn CGWindowListCopyWindowInfo(options: u32, id: u32) -> Raw;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Raw, out: *mut Bounds) -> bool;
}

// Treat an explicit lock as an extra veto. Its absence never substitutes
// for an accessible, unambiguous window or the normal pre-dispatch checks.
pub(super) fn unavailable() -> bool {
    // SAFETY: CGSessionCopyCurrentDictionary returns a retained dictionary
    // or null when there is no GUI session.
    let Some(session) = (unsafe { Object::own(CGSessionCopyCurrentDictionary()) }) else {
        return true;
    };
    session
        .get(&Object::string("CGSSessionScreenIsLocked"))
        .is_some_and(|v| v.yes())
        || session
            .get(&Object::string("kCGSSessionOnConsoleKey"))
            .is_some_and(|v| !v.yes())
}

#[derive(PartialEq, Serialize)]
pub struct Window {
    pub pid: i32,
    pub window_id: u32,
    pub bounds: Bounds,
    title: String,
    app_name: String,
    bundle_id: String,
    launched: u64,
}

fn bundle(pid: i32) -> (String, u64) {
    unsafe {
        let app: *mut AnyObject =
            msg_send![class!(NSRunningApplication),runningApplicationWithProcessIdentifier:pid];
        if app.is_null() {
            return (String::new(), 0);
        }
        let name: *mut AnyObject = msg_send![app, bundleIdentifier];
        // NSString and CFString are toll-free bridged.
        let date: *mut AnyObject = msg_send![app, launchDate];
        let start = if date.is_null() {
            0
        } else {
            let seconds: f64 = msg_send![date, timeIntervalSince1970];
            (seconds * 1_000_000.) as u64
        };
        (
            Object::borrow(name.cast())
                .and_then(|o| o.text())
                .unwrap_or_default(),
            start,
        )
    }
}

pub fn list(filter: Option<i32>) -> Result<Vec<Window>> {
    // OnScreenOnly | ExcludeDesktopElements
    let info = unsafe { Object::own(CGWindowListCopyWindowInfo(1 | 16, 0)) }
        .ok_or("windows_unavailable")?;
    let mut windows = Vec::new();
    for row in info.entries().ok_or("invalid_list")? {
        let get = |key| row.get(&Object::string(key));
        let number = |key| get(key)?.integer();
        let text = |key| get(key).and_then(|o| o.text()).unwrap_or_default();
        if number("kCGWindowLayer") != Some(0) {
            continue;
        }
        let Some(pid) = number("kCGWindowOwnerPID").and_then(|p| i32::try_from(p).ok()) else {
            continue;
        };
        if pid <= 0 || filter.is_some_and(|p| p != pid) {
            continue;
        }
        let Some(window_id) = number("kCGWindowNumber").and_then(|n| u32::try_from(n).ok()) else {
            continue;
        };
        let Some(dict) = get("kCGWindowBounds") else {
            continue;
        };
        let mut bounds = Bounds::default();
        if window_id == 0
            || !unsafe { CGRectMakeWithDictionaryRepresentation(dict.raw(), &mut bounds) }
            || bounds.width <= 0.
            || bounds.height <= 0.
        {
            continue;
        }
        let (bundle_id, launched) = bundle(pid);
        windows.push(Window {
            pid,
            window_id,
            bounds,
            title: text("kCGWindowName"),
            app_name: text("kCGWindowOwnerName"),
            bundle_id,
            launched,
        });
    }
    Ok(windows)
}

impl Window {
    pub fn select(pid: i32, id: Option<u32>) -> Result<Self> {
        let windows = list(Some(pid))?;
        let mut matches = windows
            .iter()
            .filter(|w| id.is_none_or(|n| w.window_id == n));
        let target = matches.next().ok_or("no_window")?;
        if matches.next().is_some()
            || windows
                .iter()
                .any(|w| w.window_id != target.window_id && w.bounds == target.bounds)
        {
            return Err("ambiguous_window");
        }
        let id = target.window_id;
        windows
            .into_iter()
            .find(|w| w.window_id == id)
            .ok_or("no_window")
    }

    pub fn resolve(&self, app: &Element) -> Result<Element> {
        if crate::privacy::blocked(&self.app_name, &self.bundle_id, &self.title) {
            return Err("blocked_window");
        }
        let mut found = None;
        let windows = app.elements("AXWindows", 129)?;
        if windows.len() > 128 {
            return Err("ambiguous_window");
        }
        for root in windows {
            if root.bounds() != Some(self.bounds) || root.flag("AXMinimized") {
                continue;
            }
            root.check_pid(self.pid)?;
            // The Window Server can omit the title without Screen Recording access.
            let title = root.title()?;
            if crate::privacy::blocked(&self.app_name, &self.bundle_id, &title)
                || ["AXDocument", "AXURL"].iter().any(|key| {
                    let document = root.text(key);
                    (document.starts_with("https://") || document.starts_with("http://"))
                        && crate::privacy::blocked(&self.app_name, &self.bundle_id, &document)
                })
            {
                return Err("blocked_window");
            }
            if found.is_some()
                || root.text("AXRole") != "AXWindow"
                || root.text("AXSubrole") != "AXStandardWindow"
                || (!self.title.is_empty() && self.title != title)
                || !root.elements("AXSheets", 1)?.is_empty()
            {
                return Err("ambiguous_window");
            }
            found = Some(root);
        }
        found.ok_or("no_matching_ax_window")
    }
}
