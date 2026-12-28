//! Editor-only destination. OpenCode's resolver, saved rules and send queue
//! never receive a Flow draft, including when opening a draft fails.
use super::{Editor, Listen, Sessions, Tx};

unsafe extern "C" {
    fn flow_review_annotation(png: *const u8, size: usize, text: *const u8, len: usize) -> bool;
}

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Ask,
    OpenCode,
}

impl Destination {
    pub(super) const ALL: [Self; 2] = [Self::Ask, Self::OpenCode];

    pub(super) fn label(self, sheet: bool) -> &'static str {
        match self {
            Self::Ask if sheet => "Flow Ask · Codex · Contact sheet…",
            Self::Ask => "Flow Ask · Codex draft…",
            Self::OpenCode => "OpenCode sessions…",
        }
    }
}

impl Editor {
    pub(super) fn destination(&mut self, index: usize, tx: &mut Tx) {
        if !matches!(
            self.send.as_ref().map(|list| &list.sessions),
            Some(Sessions::Destination { .. })
        ) {
            return;
        }
        let Some(destination) = Destination::ALL.get(index) else {
            return;
        };
        self.send = None;
        match destination {
            Destination::Ask => self.prepare_ask(tx),
            Destination::OpenCode => self.open_opencode(),
        }
        tx.animated();
    }

    fn prepare_ask(&mut self, tx: &mut Tx) {
        if self.listen != Listen::Idle || self.waiting.is_some() {
            self.note("Finish narration or the pending send first.".into(), tx);
            return;
        }
        if !self.on || self.preparing_ask || self.exporting.is_some() || self.saving.is_some() {
            return;
        }
        let Some(overlay) = self.overlay.clone() else {
            return;
        };
        let generation = self.generation;
        let words = self.words().into_owned();
        let trim = self.clip.as_ref().map(|clip| clip.trim);
        let marks = self.export_marks();
        let crop = self.crop;
        let render: Box<dyn FnOnce() -> anyhow::Result<Vec<u8>> + Send> =
            if let Some(clip) = &self.clip {
                // sheet_frames falls back to the playhead if the trim has no
                // samples. Never include an out-of-range frame in a draft.
                let [start, end] = clip.trim;
                if !clip.frames.iter().any(|(at, _)| (start..=end).contains(at)) {
                    self.note("Extend the trim to include a frame.".into(), tx);
                    return;
                }
                let Some((w, h, rgba)) = super::clip::sheet(&clip.sheet_frames()) else {
                    self.note("Couldn't prepare a contact sheet.".into(), tx);
                    return;
                };
                Box::new(move || crate::screenshots::save::encode(w, h, &rgba, 1.0))
            } else if let Some(job) = self.still_export() {
                let file = self.file.clone();
                Box::new(move || job.render_still(file.as_deref(), false))
            } else {
                self.note("Wait for the image to load.".into(), tx);
                return;
            };
        self.preparing_ask = true;
        self.note("Preparing the Ask draft…".into(), tx);
        let work = std::thread::Builder::new()
            .name("flow-ask-still".into())
            .spawn(move || {
                let result = render();
                overlay.update(move |s, tx| {
                    if s.generation != generation || !s.on {
                        return;
                    }
                    s.preparing_ask = false;
                    if s.listen != Listen::Idle
                        || s.waiting.is_some()
                        || s.typing.is_some()
                        || s.draft.is_some()
                        || s.saving.is_some()
                        || s.exporting.is_some()
                        || s.clip.as_ref().map(|clip| clip.trim) != trim
                        || s.words() != words
                        || s.crop != crop
                        || s.export_marks() != marks
                    {
                        s.note("The annotation changed. Choose Ask again.".into(), tx);
                        return;
                    }
                    let Ok(png) = result else {
                        s.note("Couldn't render the edited image.".into(), tx);
                        return;
                    };
                    if png.len() > 1024 * 1024 || words.len() > 64 * 1024 {
                        s.note(
                            "Shorten the narration or reduce the image to 1 MiB.".into(),
                            tx,
                        );
                        return;
                    }
                    // SAFETY: Rune dispatches the update on AppKit. Swift copies
                    // both buffers synchronously and never owns the source data.
                    let accepted = objc2_foundation::MainThreadMarker::new().is_some()
                        && unsafe {
                            flow_review_annotation(
                                png.as_ptr(),
                                png.len(),
                                words.as_ptr(),
                                words.len(),
                            )
                        };
                    if accepted {
                        s.close(tx);
                        crate::macos_rune::Workspace::Ask.open();
                    } else {
                        s.note("Finish the current draft in Ask first.".into(), tx);
                    }
                });
            });
        if work.is_err() {
            self.preparing_ask = false;
            self.note("Couldn't prepare the Ask draft.".into(), tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Clip;
    use super::*;

    #[test]
    fn editor_requires_provider_choice_before_loading_opencode() {
        let mut s = Editor::default();
        for sheet in [false, true] {
            if sheet {
                s.clip = Some(Clip::new("fixture.mp4".into(), 1000, vec![], vec![]));
            }
            s.open_send();
            let list = s.send.as_ref().unwrap();
            assert_eq!(list.sessions, Sessions::Destination { sheet });
            // A blocked handoff never falls through to OpenCode.
            s.listen = Listen::Recording;
            s.destination(0, &mut Tx::default());
            assert!(s.send.is_none() && s.waiting.is_none() && !s.preparing_ask);
            s.listen = Listen::Idle;
            s.open_send();
            s.destination(1, &mut Tx::default());
            assert_eq!(s.send.take().unwrap().sessions, Sessions::Loading);
        }
    }
}
