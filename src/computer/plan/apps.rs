//! A local, application-only surface. No controller, UI scraping, model
//! operations, URL handlers or arbitrary filesystem paths are admitted.
use super::{
    compiler::{self, Plan},
    *,
};
use crate::computer::runtime::launch::Launch;
use anyhow::{Context, ensure};
use serde_json::{Value, json};
use std::fmt;

const SCOPE: &str = "Applications on this Mac";

#[derive(Debug)]
pub(super) struct Unresolved(pub String);
impl fmt::Display for Unresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "No unique installed app named “{}”. Check its name in Applications.",
            self.0
        )
    }
}
impl std::error::Error for Unresolved {}

fn verb(words: &[&str]) -> Option<usize> {
    match words {
        ["open" | "launch" | "start" | "activate", ..] => Some(1),
        ["switch", "to", ..] | ["bring", "up", ..] => Some(2),
        _ => None,
    }
}

fn names(text: &str) -> Result<Vec<String>> {
    ensure!(compiler::safe(text), "Invalid application request.");
    let mut clauses = Vec::new();
    let sentence = text.trim().trim_end_matches(['.', '!', '?']).trim_end();
    let sentence = compiler::instruction(sentence);
    let normalized = compiler::norm(sentence).replace(',', " , ");
    let words: Vec<_> = normalized.split_whitespace().collect();
    let mut rest = words.strip_suffix(&["please"]).unwrap_or(&words);
    let mut first = true;
    while !rest.is_empty() {
        let count = verb(rest);
        ensure!(
            !first || count.is_some(),
            "Start with Open and an app name."
        );
        first = false;
        rest = &rest[count.unwrap_or(0)..];
        if matches!(rest.first(), Some(&"app" | &"application")) {
            rest = &rest[1..];
        }
        let end = (0..rest.len())
            .find(|&i| {
                matches!(rest[i], "," | "then" | "and") || (i > 0 && verb(&rest[i..]).is_some())
            })
            .unwrap_or(rest.len());
        let name = rest[..end].join(" ");
        ensure!(
            !name.is_empty()
                && name.len() <= 255
                && !name.starts_with(['-', '.'])
                && !name.contains(['/', '\\', ':'])
                && !crate::privacy::blocked(&name, "", ""),
            "Use an installed application name. Protected apps must be opened manually."
        );
        clauses.push(name);
        ensure!(clauses.len() <= 12, "Open up to 12 applications at once.");
        rest = &rest[end..];
        if rest.is_empty() {
            break;
        }
        for separator in [",", "and", "then"] {
            if rest.first() == Some(&separator) {
                rest = &rest[1..];
            }
        }
        ensure!(!rest.is_empty(), "Finish the application list.");
    }
    ensure!(!clauses.is_empty(), "Name an application to open.");
    Ok(clauses)
}

pub(super) struct Applications {
    text: String,
    pinned: Vec<(Control, Launch)>,
    process: Option<(u32, u64)>,
}

impl Applications {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            pinned: vec![],
            process: None,
        }
    }

    fn resolve(&mut self) -> Result<()> {
        let mut pinned = Vec::new();
        for name in names(&self.text)? {
            let launch = Launch::application(&name).map_err(|_| Unresolved(name))?;
            let path = launch.application_path()?;
            let label = path
                .file_stem()
                .and_then(|s| s.to_str())
                .context("Invalid application name.")?;
            let path = path.to_str().context("Invalid application location.")?;
            ensure!(
                compiler::safe(path)
                    && compiler::safe(label)
                    && !crate::privacy::blocked(label, "", ""),
                "Protected or unsafe app. Open it manually."
            );
            let target = Control {
                name: label.into(),
                id: path.into(),
                role: "application".into(),
                enabled: true,
                effect: Effect::Switch,
                ..Default::default()
            };
            ensure!(
                !pinned.iter().any(|(prior, _)| prior == &target),
                "Each app may appear only once."
            );
            pinned.push((target, launch));
        }
        self.pinned = pinned;
        Ok(())
    }
}

impl Adapter for Applications {
    fn supports(&self, step: &Step) -> bool {
        self.pinned
            .iter()
            .any(|(target, _)| *step == open_step(target))
    }

    fn observe(&mut self, step: Option<&Step>, vision: bool, deadline: Instant) -> Result<Frame> {
        ensure!(
            !vision && Instant::now() < deadline,
            "Invalid app inspection."
        );
        if self.pinned.is_empty() {
            self.resolve()?;
        }
        if let Some(step) = step {
            let (target, pin) = self
                .pinned
                .iter()
                .find(|(target, _)| *step == open_step(target))
                .context("Application is outside this plan.")?;
            ensure!(
                Launch::application(&target.name).is_ok_and(|fresh| fresh == *pin),
                "Application changed after review."
            );
        }
        Ok(Frame {
            scope: SCOPE.into(),
            continuous: true,
            controls: self.pinned.iter().map(|(c, _)| c.clone()).collect(),
            ..Default::default()
        })
    }

    fn dispatch(&mut self, permit: Permit) -> Result<Receipt> {
        self.process = None;
        let Some((_, pin)) = self.pinned.iter().find(|(target, _)| {
            permit.scope == SCOPE
                && permit.control.as_ref() == Some(target)
                && permit.step == open_step(target)
        }) else {
            return Ok(Receipt::Rejected);
        };
        if permit.check().is_err() || pin.verify().is_err() {
            return Ok(Receipt::Rejected);
        }
        let pid = pin.open_reviewed(|| permit.check())?;
        let start = verified_process(pin, pid, &permit)?;
        self.process = Some((pid, start));
        Ok(Receipt::Acknowledged)
    }

    fn application_process(&self) -> Option<(u32, u64)> {
        self.process
    }
}

fn open_step(target: &Control) -> Step {
    Step {
        op: "open_app".into(),
        target: Selector {
            role: "application".into(),
            name: target.name.clone(),
            within: None,
        },
        value: Some(target.id.clone()),
        rect: None,
        expect: Expect {
            kind: "activated".into(),
            target: None,
        },
    }
}

pub(super) fn plan(frame: &Frame) -> Result<Plan> {
    ensure!(
        (1..=12).contains(&frame.controls.len()) && frame.continuous,
        "No verified application list."
    );
    Ok(Plan {
        steps: frame.controls.iter().map(open_step).collect(),
        literal: true,
        independent_presses: false,
        outcomes: vec![],
        clarify: false,
    })
}

pub(super) fn row(ordinal: usize, step: &Step) -> Value {
    json!({"ordinal":ordinal,"operation":"open_app","target":step.target.name,
           "values":step.value, "effect":"Open or bring this app to the front.",
           "proof":"Verify the active app, its executable and process lifetime.", "classification":"routine"})
}

// The ordinary resolver may offer a close plural for explicit review.
// Only an exact, independently resolved request can run without that choice.
pub(super) fn exact_list(text: &str, frame: &Frame) -> bool {
    let Ok(requested) = names(text) else {
        return false;
    };
    frame.scope == SCOPE
        && frame.continuous
        && requested.len() == frame.controls.len()
        && requested.iter().zip(&frame.controls).all(|(name, target)| {
            let label = compiler::norm(&target.name).replace(' ', "");
            let key = compiler::norm(name).replace(' ', "");
            let key = key.strip_suffix(".app").unwrap_or(&key);
            !key.is_empty()
                && !label.is_empty()
                && key == label
                && target.role == "application"
                && target.enabled
                && target.effect == Effect::Switch
        })
}

#[cfg(target_os = "macos")]
fn verified_process(pin: &Launch, pid: u32, permit: &Permit) -> Result<u64> {
    use objc2::{class, msg_send, runtime::AnyObject};
    use std::{
        ffi::{CStr, OsStr},
        os::unix::ffi::OsStrExt,
        path::Path,
        time::Duration,
    };

    fn started(pid: i32) -> Result<u64> {
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
        let len = i32::try_from(std::mem::size_of_val(&info))?;
        // SAFETY: storage is aligned and sized for PROC_PIDTBSDINFO.
        let info = unsafe {
            ensure!(
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDTBSDINFO,
                    0,
                    info.as_mut_ptr().cast(),
                    len
                ) == len,
                "Could not verify application process."
            );
            info.assume_init()
        };
        ensure!(
            info.pbi_pid == pid as u32
                && info.pbi_start_tvsec > 0
                && info.pbi_start_tvusec < 1_000_000,
            "Invalid process start time."
        );
        info.pbi_start_tvsec
            .checked_mul(1_000_000)
            .and_then(|t| t.checked_add(info.pbi_start_tvusec))
            .context("Invalid process start time.")
    }

    fn foreground(pid: i32) -> bool {
        // SAFETY: NSWorkspace and its current application are queried in the
        // same pool. No borrowed Objective-C references leave the closure.
        objc2::rc::autoreleasepool(|_| unsafe {
            let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            if ws.is_null() {
                return false;
            }
            let app: *mut AnyObject = msg_send![ws, frontmostApplication];
            if app.is_null() {
                return false;
            }
            let current: i32 = msg_send![app, processIdentifier];
            current == pid
        })
    }
    let pid = i32::try_from(pid)?;
    let start = started(pid)?;
    let until = permit.deadline.min(Instant::now() + Duration::from_secs(3));
    loop {
        permit.check()?;
        ensure!(Instant::now() < until, "Activation unconfirmed.");
        if foreground(pid) {
            break;
        }
        // NSWorkspace publishes a cold application's activation through
        // the run loop. A sleeping helper can otherwise keep observing
        // the *previous* foreground process until its permit expires.
        let slice = Instant::now() + Duration::from_millis(20);
        // SAFETY: AppKit objects stay in this pool on the observing thread.
        objc2::rc::autoreleasepool(|_| unsafe {
            let current: *mut AnyObject = msg_send![class!(NSRunLoop), currentRunLoop];
            let limit: *mut AnyObject =
                msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.02f64];
            if !current.is_null() && !limit.is_null() {
                let _: () = msg_send![current, runUntilDate: limit];
            }
        });
        std::thread::sleep(slice.saturating_duration_since(Instant::now()));
    }
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: proc_pidpath writes no more than the provided buffer length.
    let len = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    ensure!(len > 0, "Cannot verify the active executable.");
    let path = Path::new(OsStr::from_bytes(
        CStr::from_bytes_until_nul(&path)?.to_bytes(),
    ))
    .canonicalize()?;
    pin.verify()?;
    ensure!(
        pin.contains_executable(&path) && started(pid)? == start && foreground(pid),
        "Active application identity changed."
    );
    permit.check()?;
    Ok(start)
}

#[cfg(not(target_os = "macos"))]
fn verified_process(_: &Launch, _: u32, _: &Permit) -> Result<u64> {
    anyhow::bail!("Application launch requires macOS.")
}
