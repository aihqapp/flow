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

// Launch Services can omit launchDate for an app started directly via
// Process. Require the kernel's full start timestamp in that case. A PID,
// window title or current time alone cannot establish process identity.
#[cfg(feature = "computer-plans")]
fn kernel_start(pid: i32) -> Option<u64> {
    if pid <= 0 {
        return None;
    }
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let len = i32::try_from(std::mem::size_of_val(&info)).ok()?;
    // SAFETY: the buffer is aligned, writable and sized for PROC_PIDTBSDINFO.
    // Only read its integer fields after a complete reply.
    let info = unsafe {
        if libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            len,
        ) != len
        {
            return None;
        }
        info.assume_init()
    };
    if info.pbi_pid != pid as u32 || info.pbi_start_tvsec == 0 || info.pbi_start_tvusec >= 1_000_000
    {
        return None;
    }
    info.pbi_start_tvsec
        .checked_mul(1_000_000)?
        .checked_add(info.pbi_start_tvusec)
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
            #[cfg(feature = "computer-plans")]
            {
                kernel_start(pid).unwrap_or(0)
            }
            #[cfg(not(feature = "computer-plans"))]
            {
                0
            }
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
            root.check_pid(self.pid)?;
            if root.bounds() != Some(self.bounds) || root.flag("AXMinimized") {
                continue;
            }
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
            let same_title = self.title.is_empty() || self.title == title;
            #[cfg(feature = "computer-plans")]
            let same_title = same_title
                || (crate::privacy::owner_title(&self.app_name, &self.title, &title)
                    && root.flag("AXMain")
                    && !root.flag("AXModal")
                    && app.element("AXFocusedWindow").as_ref() == Some(&root));
            if found.is_some()
                || root.text("AXRole") != "AXWindow"
                || root.text("AXSubrole") != "AXStandardWindow"
                || !same_title
                || !root.elements("AXSheets", 1)?.is_empty()
            {
                return Err("ambiguous_window");
            }
            found = Some(root);
        }
        found.ok_or("no_matching_ax_window")
    }
}

#[cfg(feature = "computer-plans")]
impl Window {
    pub(super) fn same_except_title(&self, other: &Self) -> bool {
        self.launched != 0
            && self.pid == other.pid
            && self.window_id == other.window_id
            && self.bounds == other.bounds
            && self.app_name == other.app_name
            && self.bundle_id == other.bundle_id
            && self.launched == other.launched
    }

    pub(super) fn title(&self) -> &str {
        &self.title
    }

    /// Even a mouse-ignoring overlay can conceal the entire surface.
    /// Input routing and visual visibility are independent requirements.
    pub(super) fn uncovered(&self, region: Bounds) -> Result<()> {
        if !self.bounds.contains(region) {
            return Err("outside_window");
        }
        // SAFETY: retain the list for the complete traversal.
        let info = unsafe { Object::own(CGWindowListCopyWindowInfo(1 | 16, 0)) }
            .ok_or("windows_unavailable")?;
        for row in info.entries().ok_or("invalid_list")? {
            let id = row
                .get(&Object::string("kCGWindowNumber"))
                .and_then(|v| v.integer())
                .ok_or("unknown_window")?;
            let value = row
                .get(&Object::string("kCGWindowBounds"))
                .ok_or("unknown_bounds")?;
            let mut b = Bounds::default();
            // SAFETY: b has CGRect layout and the value is retained.
            if !unsafe { CGRectMakeWithDictionaryRepresentation(value.raw(), &mut b) } {
                return Err("unknown_bounds");
            }
            if id == self.window_id as i64 {
                if b != self.bounds
                    || row
                        .get(&Object::string("kCGWindowOwnerPID"))
                        .and_then(|p| p.integer())
                        != Some(i64::from(self.pid))
                {
                    return Err("target_changed");
                }
                return Ok(());
            }
            clear_of(b, region)?;
        }
        Err("no_window")
    }
}

#[cfg(feature = "computer-plans")]
fn clear_of(b: Bounds, region: Bounds) -> Result<()> {
    if ![b.x, b.y, b.width, b.height].iter().all(|n| n.is_finite()) || b.width < 0. || b.height < 0.
    {
        return Err("unknown_bounds");
    }
    if b.x >= region.x + region.width
        || b.x + b.width <= region.x
        || b.y >= region.y + region.height
        || b.y + b.height <= region.y
    {
        return Ok(());
    }
    Err("obscured_surface")
}

#[cfg(feature = "computer-plans")]
pub(super) fn destination(windows: Vec<Window>, name: &str) -> Result<Window> {
    let name = crate::visual::normalized(name);
    let mut candidates = windows
        .into_iter()
        .filter(|w| crate::visual::normalized(&w.app_name) == name);
    let found = candidates.next().ok_or("no_visible_application")?;
    if candidates.next().is_some()
        || name.is_empty()
        || name.len() > 256
        || found.launched == 0
        || found.bundle_id.is_empty()
        || found.bundle_id == "app.aihq.flow.voice"
        || crate::privacy::blocked(&found.app_name, &found.bundle_id, &found.title)
    {
        return Err("ambiguous_or_protected_application");
    }
    Ok(found)
}

#[cfg(all(feature = "computer-plans", test))]
mod tests {
    use super::*;
    #[test]
    fn a10_process_start_is_stable_for_a_direct_child_and_unavailable_after_exit() {
        let mut child = std::process::Command::new("/bin/cat")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let start = kernel_start(pid).unwrap();
        assert!(start > 0);
        assert_eq!(kernel_start(pid), Some(start));
        // wait closes the pipe, then reaps the child.
        assert!(child.wait().unwrap().success());
        assert_ne!(kernel_start(pid), Some(start));
        assert_eq!(kernel_start(0), None);
        assert_eq!(kernel_start(-1), None);
    }

    fn row(name: &str, id: u32) -> Window {
        Window {
            pid: 92,
            window_id: id,
            app_name: name.into(),
            bundle_id: "other.app".into(),
            launched: 1,
            title: "Demo".into(),
            bounds: Bounds {
                x: 0.,
                y: 0.,
                width: 800.,
                height: 600.,
            },
        }
    }

    #[test]
    fn a18_a20_coverage_never_treats_an_overlap_as_clear() {
        let w = row("Example", 3);
        let region = Bounds {
            x: 20.,
            y: 40.,
            width: 150.,
            height: 120.,
        };
        let classify = |b| clear_of(b, region);
        assert_eq!(classify(Bounds { x: -130., ..region }), Ok(()));
        assert_eq!(classify(Bounds { x: 170., ..region }), Ok(()));
        assert!(
            classify(Bounds {
                x: 169.99,
                ..region
            })
            .is_err()
        );
        assert!(classify(region).is_err());
        assert!(
            classify(Bounds {
                y: f64::NAN,
                ..region
            })
            .is_err()
        );
        assert!(
            classify(Bounds {
                width: -1.,
                ..region
            })
            .is_err()
        );
        assert_eq!(classify(w.bounds), Err("obscured_surface"));
        assert_eq!(
            classify(Bounds {
                x: -10.,
                width: 810.,
                ..w.bounds
            }),
            Err("obscured_surface")
        );
    }

    #[test]
    fn title_transition_requires_the_same_window_process_and_bounds() {
        let original = row("Studio", 4);
        let mut updated = row("Studio", 4);
        updated.title = "Other".into();
        assert_eq!(updated.title(), "Other");
        assert!(original.same_except_title(&updated));
        assert!(!original.same_except_title(&row("Studio", 5)));
        assert!(!original.same_except_title(&row("Elsewhere", 4)));
        updated.bounds.width += 1.;
        assert!(!original.same_except_title(&updated));
        let mut changed = row("Studio", 4);
        changed.pid += 1;
        assert!(!original.same_except_title(&changed));
        let mut changed = row("Studio", 4);
        changed.bundle_id.push('x');
        assert!(!original.same_except_title(&changed));
        let mut changed = row("Studio", 4);
        changed.launched += 1;
        assert!(!original.same_except_title(&changed));
        changed.launched = 0;
        assert!(!changed.same_except_title(&changed));
    }

    #[test]
    fn owner_only_title_needs_a_separate_accessibility_qualifier() {
        assert!(crate::privacy::owner_title(
            "Studio",
            "Studio",
            "Studio – 4 documents"
        ));
        assert!(!crate::privacy::owner_title(
            "Studio",
            "Studio",
            "StudioX – 4 documents"
        ));
        assert!(!crate::privacy::owner_title(
            "Studio",
            "Studio – A",
            "Studio – B"
        ));
        assert!(!crate::privacy::owner_title("Studio", "Studio", "Other"));
        assert!(!crate::privacy::owner_title("", "", " Other"));
    }

    #[test]
    fn a05_a06_exact_running_window_or_no_switch() {
        assert!(destination(vec![row("Other", 4), row("Other App", 5)], "Other").is_ok());
        assert!(destination(vec![row("Other", 4)], "Oth").is_err());
        assert!(destination(vec![row("Other", 4), row("OTHER", 5)], "Other").is_err());
        assert!(destination(vec![row("Passwords", 4)], "Passwords").is_err());
        let mut blocked = row("Other", 4);
        blocked.title = "Sign in".into();
        assert!(destination(vec![blocked], "Other").is_err());
        let mut no_id = row("Other", 4);
        no_id.launched = 0;
        assert!(destination(vec![no_id], "Other").is_err());
    }
}
