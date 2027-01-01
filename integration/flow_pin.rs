// Only an ordinary dictation may change its destination from the recording
// bar. Freeze it before transcription so late clicks cannot retarget a job.
use crate::dictation::context::ContextSnapshot;

unsafe extern "C" {
    fn flow_pin_toggle();
    fn flow_pin_begin(allow_button: bool, continuous: bool);
    fn flow_pin_recording() -> u64;
    fn flow_pin_from_bar(recording: u64);
    fn flow_pin_refused() -> bool;
    fn flow_pin_finish() -> u64;
    fn flow_pin_token() -> u64;
    fn flow_pin_name(buffer: *mut u8, capacity: usize) -> usize;
    fn flow_pin_display_name(buffer: *mut u8, capacity: usize) -> usize;
    fn flow_pin_insert(generation: u64, bytes: *const u8, len: usize) -> bool;
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Destination {
    Application(i32),
    Field(u64),
}

pub(crate) fn toggle() {
    // SAFETY: called by the main thread's NSMenuItem action.
    unsafe { flow_pin_toggle() };
}

pub(crate) fn name() -> Option<String> {
    read_label(flow_pin_name)
}

// Window titles are for the local menu and HUD only. History and writing
// styles receive only the app name.
pub(crate) fn display_name() -> Option<String> {
    read_label(flow_pin_display_name)
}

fn read_label(read: unsafe extern "C" fn(*mut u8, usize) -> usize) -> Option<String> {
    let mut bytes = [0u8; 1024];
    // SAFETY: Swift writes at most capacity bytes and retains no pointer.
    let n = unsafe { read(bytes.as_mut_ptr(), bytes.len()) };
    (n > 0).then(|| String::from_utf8_lossy(&bytes[..n]).into_owned())
}

pub(crate) fn capture() -> Option<Destination> {
    let allow = !crate::labs::classic_indicator()
        && crate::app_settings::indicator_position() != crate::app_settings::IndicatorPosition::Hidden;
    // SAFETY: thread-safe, no borrowed buffers or UI work on this thread.
    unsafe { flow_pin_begin(allow, crate::labs::continuous_dictation()) };
    crate::paste::return_to_app::capture_start().map(Destination::Application)
}

#[cfg(test)]
pub(crate) fn begin_fixture() {
    // SAFETY: allocate an ID only. Both editor lookup and continuous capture are off.
    unsafe { flow_pin_begin(false, false) };
}

pub(crate) fn finish(ordinary: Option<Destination>) -> Option<Destination> {
    // SAFETY: atomically consumes this capture's selection.
    match unsafe { flow_pin_finish() } {
        0 => ordinary,
        token => Some(Destination::Field(token)),
    }
}

pub(crate) fn button() -> Option<(u64, bool, bool)> {
    // SAFETY: synchronized reads. The click rechecks the recording ID.
    let id = unsafe { flow_pin_recording() };
    (id != 0).then(|| unsafe { (id, flow_pin_token() != 0, flow_pin_refused()) })
}

pub(crate) fn press(id: u64) {
    // SAFETY: Rune dispatches the button on the macOS main thread.
    unsafe { flow_pin_from_bar(id) };
    crate::macos_rune::refresh_pin();
}

impl Destination {
    pub(crate) fn pid(self) -> Option<i32> {
        match self {
            Self::Application(pid) => Some(pid),
            Self::Field(_) => None,
        }
    }

    pub(crate) fn retarget(self, context: &mut ContextSnapshot) {
        if let Self::Field(token) = self {
            // Never attach the foreground app's surrounding text, URL or
            // screenshot vocabulary to a different editor's dictation.
            let app = name();
            // SAFETY: the read uses the same lock as capture.
            let valid = unsafe { flow_pin_token() } == token;
            *context = ContextSnapshot {
                application: app.filter(|_| valid),
                mode: context.mode.take(),
                transcription_model: context.transcription_model,
                heard_language: context.heard_language.take(),
                ..Default::default()
            };
        }
    }
}

pub(crate) fn insert(token: u64, text: &str) -> Result<(), String> {
    // SAFETY: borrowed UTF-8 is used synchronously. This path cannot send
    // Return or paste into a different app on failure.
    if unsafe { flow_pin_insert(token, text.as_ptr(), text.len()) } {
        crate::paste::note_paste();
        Ok(())
    } else {
        Err("Pinned paste unconfirmed. Check the field before using Paste last.".into())
    }
}

unsafe extern "C" {
    fn flow_continuous_begin(recording: u64) -> u64;
    fn flow_continuous_insert(id: u64, bytes: *const u8, len: usize) -> bool;
    fn flow_continuous_end(id: u64);
}

/// One editor snapshot. Unlike a normal Pin it expires with this recording.
pub(crate) struct Field(u64);

impl Field {
    pub(crate) fn recording(context: &mut ContextSnapshot) -> u64 {
        // SAFETY: synchronized, non-owning IDs from the current capture.
        let (id, token) = unsafe { (flow_pin_recording(), flow_pin_token()) };
        if token != 0 {
            Destination::Field(token).retarget(context);
        }
        id
    }

    pub(crate) fn capture(recording: u64) -> Option<Self> {
        // SAFETY: Swift rejects expired IDs and keeps all AX objects.
        let id = unsafe { flow_continuous_begin(recording) };
        (id != 0).then_some(Self(id))
    }

    pub(crate) fn insert(&mut self, text: &str) -> bool {
        // SAFETY: Swift reads the UTF-8 synchronously and verifies the field.
        let inserted = unsafe { flow_continuous_insert(self.0, text.as_ptr(), text.len()) };
        if inserted {
            crate::paste::note_paste();
        }
        inserted
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        // SAFETY: release only this capture's editor, including on cancel.
        unsafe { flow_continuous_end(self.0) };
    }
}

impl Field {
    pub(crate) fn invalidate(id: u64) {
        // SAFETY: Swift holds the same lock for invalidation and the AX setter.
        if id != 0 { unsafe { flow_continuous_end(id) }; }
    }

    pub(crate) fn unpinned(&self) -> bool {
        unsafe extern "C" {
            fn flow_continuous_unpinned(id: u64) -> bool;
        }
        // SAFETY: The bridge checks the recording ID and pin under its lock.
        unsafe { flow_continuous_unpinned(self.0) }
    }
}

pub(crate) fn cancel_continuous() {
    // SAFETY: Swift rejects expired recording IDs before touching the editor.
    Field::invalidate(unsafe { flow_pin_recording() });
}
