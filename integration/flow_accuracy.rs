//! The reading test lives in the enabled Lab.
use super::Ui;

unsafe extern "C" {
    fn flow_voice_accuracy();
}

pub(super) fn open(ui: &mut Ui) {
    if ui.live() && ui.settings.labs.voice_accuracy {
        // The optional developer WAV dump includes service captures too.
        if crate::dictation::diagnostics::enabled() {
            ui.error =
                Some("Turn off diagnostic audio retention to measure voice accuracy.".into());
            return;
        }
        // SAFETY: Rune dispatches Labs actions on AppKit's main thread.
        unsafe { flow_voice_accuracy() };
    }
}
