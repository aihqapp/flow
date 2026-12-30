//! Hold both AX observers across a switch review. Resolve a name once, then
//! activate only its retained application. No shell, launch, or coordinate input.
use super::{Element, Result, Snapshot, Window, observer::Scope, revoke::Dispatch, windows};
use crate::takeover::InputStamp;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub(super) struct Candidate {
    name: String,
    window: Window,
    scope: Scope,
    generation: u64,
    handle: u64,
}

impl Candidate {
    pub fn prepare(
        prior: Option<Self>,
        name: &str,
        reviewer: i32,
        source: &Snapshot,
        generation: u64,
        handle: u64,
    ) -> Result<(Self, Value)> {
        let next = generation.checked_add(1).ok_or("expired_scope")?;
        let current = windows::destination(windows::list(None)?, name)?;
        if current.pid == reviewer || current.pid == source.window.pid && current != source.window {
            return Err("invalid_destination");
        }
        let candidate = if let Some(old) = prior.filter(|old| old.name == name) {
            if current != old.window || old.generation != next {
                return Err("changed_destination");
            }
            old
        } else {
            let scope = Scope::attach_at(current.pid, Some(current.window_id), reviewer, next)?;
            Self {
                name: name.into(),
                window: current,
                scope,
                generation: next,
                handle,
            }
        };
        // Resolve only the exact standard window and observe its identity
        // across review. Defer walking the new application's controls until
        // the person has specifically approved inspecting and switching to it.
        let app = Element::app(candidate.window.pid)?;
        let root = candidate.window.resolve(&app)?;
        if !candidate.scope.continuous()
            || candidate.scope.check_root(&candidate.window, &root)? != candidate.generation
        {
            return Err("destination_unobserved");
        }
        let selected = candidate.window == source.window && source.front().is_ok();
        let offer = json!({"window":candidate.window,"generation":next,"handle":candidate.handle,
             "continuous":true,"selected":selected});
        Ok((candidate, offer))
    }

    fn inspect(&self) -> Result<Snapshot> {
        if !self.scope.continuous() {
            return Err("destination_unobserved");
        }
        let state = Snapshot::read(self.window.pid, Some(self.window.window_id), 512)?;
        if state.window != self.window
            || state.unsafe_to_capture()
            || self.scope.check(&state)? != self.generation
            || state
                .app
                .element("AXFocusedWindow")
                .or_else(|| state.app.element("AXMainWindow"))
                .as_ref()
                != Some(&state.root)
        {
            return Err("destination_changed");
        }
        Ok(state)
    }

    pub fn activate(
        self,
        r: &Value,
        source: &Snapshot,
        current: &Scope,
        input: InputStamp,
        dispatch: &mut Dispatch<'_>,
    ) -> Result<Scope> {
        if r["action"]["handle"] != self.handle
            || r["identity"] != format!("switch-{}", self.handle)
            || windows::destination(windows::list(None)?, &self.name)? != self.window
        {
            return Err("changed_destination");
        }
        let target = self.inspect()?;
        source.check()?;
        if current.check(source)? != r["generation"]
            || self.scope.check(&target)? != self.generation
        {
            return Err("review_expired");
        }
        input.check()?;
        dispatch.check()?;
        dispatch.started();
        let result = target.app.activate();
        dispatch.released(result.is_err());
        result?;
        // Activation is the only dispatched operation. Never raise a second
        // window or send application input to try to correct a focus failure.
        let end = Instant::now() + Duration::from_millis(400);
        loop {
            dispatch.check()?;
            input.check()?;
            if self.scope.check(&target)? != self.generation {
                return Err("focus_changed");
            }
            if target.front().is_ok() {
                target.check()?;
                return Ok(self.scope);
            }
            if Instant::now() >= end {
                return Err("focus_unverified");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
