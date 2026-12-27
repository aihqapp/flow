// Only an ordinary dictation may change its destination from the recording
// bar. Freeze it before transcription so late clicks cannot retarget a job.
use crate::dictation::context::ContextSnapshot;

unsafe extern "C" {
    fn flow_pin_toggle();
    fn flow_pin_begin(allow_button: bool);
    fn flow_pin_recording() -> u64;
    fn flow_pin_from_bar(recording: u64);
    fn flow_pin_refused() -> bool;
    fn flow_pin_finish() -> u64;
    fn flow_pin_token() -> u64;
    fn flow_pin_name(buffer: *mut u8, capacity: usize) -> usize;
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
    let mut bytes = [0u8; 1024];
    // SAFETY: Swift writes at most capacity bytes and retains no pointer.
    let n = unsafe { flow_pin_name(bytes.as_mut_ptr(), bytes.len()) };
    (n > 0).then(|| String::from_utf8_lossy(&bytes[..n]).into_owned())
}

pub(crate) fn capture() -> Option<Destination> {
    let allow = crate::labs::liquid_glass_hud() && !crate::labs::classic_indicator();
    // SAFETY: thread-safe, no borrowed buffers or UI work on this thread.
    unsafe { flow_pin_begin(allow) };
    crate::paste::return_to_app::capture_start().map(Destination::Application)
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
        Err("Pinned editor unavailable. Unpin in the menu bar and use Paste last dictation to recover the text.".into())
    }
}
