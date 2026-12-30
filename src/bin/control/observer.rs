//! A controller owns one AX observer for the lifetime of a pinned window.
//! Scope invalidation is monotonic, including while Swift presents a review.
use super::{
    Result, Snapshot, Window,
    ax::Element,
    cf::{Object, Raw},
};
use block2::RcBlock;
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use std::{
    ffi::c_void,
    ptr::null,
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXObserverCreate(
        pid: i32,
        callback: extern "C" fn(Raw, Raw, Raw, *mut c_void),
        out: *mut Raw,
    ) -> i32;
    fn AXObserverAddNotification(
        observer: Raw,
        element: Raw,
        name: Raw,
        context: *mut c_void,
    ) -> i32;
    fn AXObserverGetRunLoopSource(observer: Raw) -> Raw;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: Raw;
    fn CFRunLoopGetCurrent() -> Raw;
    fn CFRunLoopAddSource(run_loop: Raw, source: Raw, mode: Raw);
    fn CFRunLoopRemoveSource(run_loop: Raw, source: Raw, mode: Raw);
    fn CFRunLoopRunInMode(mode: Raw, seconds: f64, once: bool) -> i32;
    fn CFRunLoopSourceIsValid(source: Raw) -> bool;
}

extern "C" fn invalidate(_: Raw, _: Raw, _: Raw, context: *mut c_void) {
    // SAFETY: the retained counter outlives the observer and its source.
    // Callback delivery and removal happen on the controller's main thread.
    let generation = unsafe { &*context.cast::<AtomicU64>() };
    generation.fetch_add(1, Ordering::AcqRel);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSWorkspaceDidActivateApplicationNotification: *mut AnyObject;
    static NSWorkspaceApplicationKey: *mut AnyObject;
}

struct Activation {
    center: Retained<AnyObject>,
    token: Retained<AnyObject>,
}

impl Activation {
    fn observe(target: i32, reviewer: i32, generation: Arc<AtomicU64>) -> Result<Self> {
        // SAFETY: AppKit supplies NSNotification and NSRunningApplication
        // through its documented key. The block owns only the counter and
        // two PID values. No unrelated app data leaves this callback.
        unsafe {
            let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            if workspace.is_null() {
                return Err("no_workspace");
            }
            let center: Retained<AnyObject> = msg_send![workspace, notificationCenter];
            let on_activation = RcBlock::new(move |notification: *mut AnyObject| {
                let details: *mut AnyObject = msg_send![notification, userInfo];
                let app: *mut AnyObject = msg_send![details,objectForKey:NSWorkspaceApplicationKey];
                let pid: i32 = msg_send![app, processIdentifier];
                if pid != target && pid != reviewer {
                    generation.fetch_add(1, Ordering::AcqRel);
                }
            });
            let nil = std::ptr::null_mut::<AnyObject>();
            let token: Retained<AnyObject> = msg_send![&*center,
                addObserverForName:NSWorkspaceDidActivateApplicationNotification,
                object:nil,queue:nil,usingBlock:&*on_activation];
            Ok(Self { center, token })
        }
    }
}

impl Drop for Activation {
    fn drop(&mut self) {
        // SAFETY: the registration and center are retained until removal.
        unsafe {
            let _: () = msg_send![&*self.center,removeObserver:&*self.token];
        }
    }
}

pub(super) struct Scope {
    observer: Object,
    generation: Arc<AtomicU64>,
    titles: Box<AtomicU64>,
    geometry: Box<[AtomicU64; 2]>,
    _activation: Activation,
    window: Window,
    root: Element,
    title: String,
    document: String,
    continuous: bool,
}

impl Scope {
    pub fn attach(pid: i32, id: Option<u32>, reviewer: i32) -> Result<Self> {
        Self::attach_at(pid, id, reviewer, 1)
    }

    pub(super) fn attach_at(
        pid: i32,
        id: Option<u32>,
        reviewer: i32,
        initial: u64,
    ) -> Result<Self> {
        let app = Element::app(pid)?;
        let window = Window::select(pid, id)?;
        let root = window.resolve(&app)?;
        let title = root.title()?;
        let document = root.outline_text("AXDocument")?;
        let mut raw = null();
        // SAFETY: the only source is scheduled and removed on this thread.
        // The observer and its callback context are retained together.
        unsafe {
            if AXObserverCreate(pid, invalidate, &mut raw) != 0 {
                return Err("observer_failed");
            }
            let observer = Object::own(raw).ok_or("observer_failed")?;
            let source = AXObserverGetRunLoopSource(raw);
            if source.is_null() {
                return Err("observer_failed");
            }
            let generation = Arc::new(AtomicU64::new(initial));
            let activation = Activation::observe(pid, reviewer, generation.clone())?;
            let geometry = Box::new([AtomicU64::new(0), AtomicU64::new(0)]);
            let context = (&*generation as *const AtomicU64).cast_mut().cast();
            let subscribe = |element: &Element, name| {
                AXObserverAddNotification(raw, element.raw(), Object::string(name).raw(), context)
                    == 0
            };
            let mut continuous = true;
            for event in [
                "AXFocusedWindowChanged",
                "AXWindowCreated",
                "AXSheetCreated",
                "AXApplicationHidden",
            ] {
                continuous &= subscribe(&app, event);
            }
            continuous &= subscribe(&root, "AXUIElementDestroyed");
            // Title notifications still invalidate normal scope checks. Count
            // them separately so an inspection cannot mask any other event.
            let titles = Box::new(AtomicU64::new(0));
            continuous &= AXObserverAddNotification(
                raw,
                root.raw(),
                Object::string("AXTitleChanged").raw(),
                (&*titles as *const AtomicU64).cast_mut().cast(),
            ) == 0;
            // Keep motion receipts separate. They invalidate the scope
            // like any other event except for an exact, checked AX write.
            for (event, count) in ["AXWindowMoved", "AXWindowResized"]
                .into_iter()
                .zip(geometry.iter())
            {
                let context = (count as *const AtomicU64).cast_mut().cast();
                continuous &= AXObserverAddNotification(
                    raw,
                    root.raw(),
                    Object::string(event).raw(),
                    context,
                ) == 0;
            }
            if !document.is_empty() {
                // There is no universal document-swap notification. Require
                // explicit support on document targets, or stay read-only.
                continuous &= subscribe(&root, "AXDocumentChanged");
            }
            CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopDefaultMode);
            Ok(Self {
                observer,
                titles,
                geometry,
                _activation: activation,
                generation,
                window,
                root,
                title,
                document,
                continuous,
            })
        }
    }

    pub fn check(&self, snapshot: &Snapshot) -> Result<u64> {
        self.check_root(&snapshot.window, &snapshot.root)
    }

    pub(super) fn titles(&self) -> u64 {
        self.titles.load(Ordering::Acquire)
    }

    // Only for reading the result of an acknowledged activation. Do not
    // rebind the window or consume its title event. A subsequent write must
    // still satisfy the original, strictly pinned scope.
    pub(super) fn check_inspection(
        &self,
        snapshot: &Snapshot,
        before_titles: u64,
        generation: u64,
    ) -> Result<u64> {
        if !self.continuous
            || self.root != snapshot.root
            || !self.window.same_except_title(&snapshot.window)
            || self.root.outline_text("AXDocument")? != self.document
        {
            return Err("target_changed");
        }
        snapshot.check()?;
        snapshot.front()?;
        let title = self.root.title()?;
        let observed = self.observed_generation()?;
        inspection_generation(
            generation,
            observed,
            [before_titles, self.titles()],
            [&self.title, &title],
            [self.window.title(), snapshot.window.title()],
            !self.document.is_empty(),
        )
    }

    pub(super) fn check_root(&self, window: &Window, root: &Element) -> Result<u64> {
        if &self.window != window
            || &self.root != root
            || self.root.outline_text("AXDocument")? != self.document
        {
            return Err("target_changed");
        }
        self.observed_generation()
    }

    fn observed_generation(&self) -> Result<u64> {
        drain()?;
        // SAFETY: the observer is live until this Scope drops.
        if !unsafe { CFRunLoopSourceIsValid(AXObserverGetRunLoopSource(self.observer.raw())) } {
            return Err("observer_lost");
        }
        Ok(self.generation.load(Ordering::Acquire)
            + self.motion().iter().sum::<u64>()
            + self.titles())
    }

    pub(super) fn motion(&self) -> [u64; 2] {
        self.geometry.each_ref().map(|n| n.load(Ordering::Acquire))
    }

    // The caller has read back the expected frame from both the retained
    // AX object and the original Window Server ID. Consume at most one
    // matching change. A focus, title or document event stays fatal.
    pub(super) fn accept_geometry(
        &mut self,
        state: &Snapshot,
        generation: u64,
        before: [u64; 2],
        moving: bool,
    ) -> Result<()> {
        let index = usize::from(!moving);
        let prior = self.window.bounds;
        self.window.bounds = state.window.bounds;
        let observed = self.check(state);
        self.window.bounds = prior;
        let mut expected = before;
        expected[index] += 1;
        let now = self.motion();
        let changed = now == expected;
        if (!changed && now != before) || observed? != generation + u64::from(changed) {
            return Err("scope_changed");
        }
        if changed {
            // Notifications run serially on the main thread.
            self.geometry[index].store(before[index], Ordering::Release);
        }
        self.window.bounds = state.window.bounds;
        Ok(())
    }

    pub fn continuous(&self) -> bool {
        self.continuous
    }

    // Keep private file URLs in the controller. A document change ends
    // this single-target controller rather than reusing its local key.
    pub fn document_id(&self) -> Option<&'static str> {
        (!self.document.is_empty()).then_some("document-1")
    }
}

fn inspection_generation(
    generation: u64,
    observed: u64,
    [before, after]: [u64; 2],
    [old_ax, new_ax]: [&str; 2],
    [old_cg, new_cg]: [&str; 2],
    document: bool,
) -> Result<u64> {
    let changed = old_ax != new_ax;
    if changed && (document || new_ax.trim().is_empty() || new_ax != new_cg)
        || !changed && old_cg != new_cg
    {
        return Err("target_changed");
    }
    let expected = u64::from(changed);
    if after.checked_sub(before) != Some(expected)
        || observed.checked_sub(generation) != Some(expected)
    {
        return Err("scope_changed");
    }
    Ok(generation)
}

pub(super) fn drain() -> Result<()> {
    for _ in 0..128 {
        // SAFETY: zero duration drains ready callbacks in the default mode.
        // Return value 4 is kCFRunLoopRunHandledSource.
        if unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0., true) } != 4 {
            return Ok(());
        }
    }
    Err("observer_overflow")
}

impl Drop for Scope {
    fn drop(&mut self) {
        // SAFETY: both source and context are still valid and on this loop.
        unsafe {
            CFRunLoopRemoveSource(
                CFRunLoopGetCurrent(),
                AXObserverGetRunLoopSource(self.observer.raw()),
                kCFRunLoopDefaultMode,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::inspection_generation;

    #[test]
    fn inspection_accepts_only_the_single_correlated_title_change() {
        let titles = ["Overview", "Options"];
        let inspect =
            |observed, after| inspection_generation(5, observed, [2, after], titles, titles, false);
        assert_eq!(inspect(6, 3), Ok(5));
        assert!(inspect(5, 2).is_err()); // missing notification
        assert!(inspect(6, 2).is_err()); // unrelated event
        assert!(inspect(7, 3).is_err()); // title plus motion or focus
        assert!(inspect(7, 4).is_err()); // multiple transitions
        assert!(inspect(5, 1).is_err());
    }

    #[test]
    fn inspection_preserves_document_and_window_pins() {
        let same = ["Overview", "Overview"];
        let changed = ["Overview", "Options"];
        assert_eq!(inspection_generation(5, 5, [2, 2], same, same, true), Ok(5));
        assert!(inspection_generation(5, 6, [2, 3], same, same, false).is_err());
        assert!(inspection_generation(5, 6, [2, 3], changed, changed, true).is_err());
        assert!(inspection_generation(5, 6, [2, 3], changed, same, false).is_err());
        assert!(inspection_generation(5, 6, [2, 3], same, changed, false).is_err());
        let empty = ["Overview", ""];
        assert!(inspection_generation(5, 6, [2, 3], empty, empty, false).is_err());
    }
}
