//! One recording and one History entry. Only finished, non-overlapping
//! segments reach the field. Never block audio on inference or insertion.
use super::context::ContextSnapshot;
use super::processor::Source;
use crate::transcription::engine::{LiveStream, PendingTranscript, TranscriptionEngine};
use crate::transcription::models::TranscriptionSelection;
use crate::transcription::pause_segmenter::{FRAME_SAMPLES, PauseSegmenter, SpeechFrames};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::Duration;

use crate::flow_pin::Field;

enum Phrase {
    Decode(PendingTranscript),
    Stop(String),
}

pub(crate) struct Session {
    recording: u64,
    pub(crate) tail_failed: bool,
    clock: Pauses,
    selection: TranscriptionSelection,
    stream: Option<LiveStream>,
    live: Option<super::live_text::Publisher>,
    _demand: super::live_text::Demand,
    sender: SyncSender<Phrase>,
    in_flight: Arc<AtomicUsize>,
    cancelled: Arc<AtomicBool>,
    writer: Option<thread::JoinHandle<Result<Draft, String>>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        Field::invalidate(self.recording);
    }
}

impl Session {
    pub(crate) fn start(mut context: ContextSnapshot, origin: Option<i32>) -> Option<Box<Self>> {
        use crate::labs;
        let recording = Field::recording(&mut context);
        let profiles = super::config::dictation_profiles();
        // Rewrites, prompts and scripts need the entire thought.
        if !labs::continuous_dictation()
            || profiles.needs_full_capture(&context)
            || labs::paste_dictation_audio()
            || labs::voice_prompt()
            || labs::clipboard_phrase()
            || labs::copy_only()
            || labs::signature()
            || labs::voice_remote()
            || labs::stop_phrase()
            || (labs::local_ocr() && super::vocabulary::uses_ocr_prompt())
        {
            return None;
        }

        let mut field = Field::capture(recording)?;
        let mut session = Self::start_with(context, profiles, move |words, last| {
            if !labs::continuous_dictation() || labs::copy_only() {
                return Delivery::Blocked;
            }
            if let Some(pid) = origin.filter(|_| labs::return_to_app() && field.unpinned()) {
                if !last && super::context::frontmost_pid() != Some(pid) {
                    return Delivery::Wait;
                }
                if last && crate::paste::return_to_app::bring_to_front(Some(pid)).is_err() {
                    return Delivery::Blocked;
                }
            }
            if field.insert(words) {
                Delivery::Delivered
            } else {
                Delivery::Blocked
            }
        })?;
        session.recording = recording;
        crate::rune_ui::live_text::show_notice(
            "Listening. Pause to insert text.".into(),
            Duration::from_millis(1400),
        );
        Some(session)
    }

    #[cfg(test)]
    pub(crate) fn with_test_editor(send: mpsc::Sender<String>) -> Box<Self> {
        Self::start_with(
            ContextSnapshot::default(),
            super::config::dictation_profiles(),
            move |text, _| {
                send.send(text.to_owned()).unwrap();
                Delivery::Delivered
            },
        )
        .unwrap()
    }

    fn start_with(
        mut context: ContextSnapshot,
        profiles: super::processor::Profiles,
        mut insert: impl FnMut(&str, bool) -> Delivery + Send + 'static,
    ) -> Option<Box<Self>> {
        let (_, selection) = crate::app_settings::transcription_selection();
        let language = selection.language.clone();
        let (sender, receiver) = mpsc::sync_channel(3);
        let cancelled = Arc::new(AtomicBool::new(false));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let abort = cancelled.clone();
        let pending = in_flight.clone();
        let writer = thread::Builder::new()
            .name("continuous-dictation".into())
            .spawn(move || {
                let mut draft = Draft::default();
                while let Ok(phrase) = receiver.recv() {
                    if abort.load(Ordering::Acquire) {
                        break;
                    }
                    let last = matches!(phrase, Phrase::Stop(_));
                    let text = match phrase {
                        Phrase::Decode(job) => {
                            let result = job.wait();
                            pending.fetch_sub(1, Ordering::Release);
                            let Ok(result) = result else {
                                draft.failed = true;
                                draft.state = Delivery::Blocked;
                                notice("Couldn't transcribe a phrase. Insertion paused.");
                                continue;
                            };
                            context.transcription_model = result.model;
                            context.heard_language = result.language;
                            result.text
                        }
                        Phrase::Stop(text) => text,
                    };
                    if abort.load(Ordering::Acquire) {
                        break;
                    }
                    if !text.trim().is_empty() {
                        let processed = profiles.process_cancellable_with(
                            text.trim(),
                            &language,
                            &context,
                            &abort,
                            Source::Dictation,
                            None,
                        );
                        draft.append(&text, &processed.text);
                    }
                    if abort.load(Ordering::Acquire) {
                        break;
                    }
                    let before = draft.state;
                    draft.flush(last, &mut insert);
                    if draft.state != before {
                        match draft.state {
                            Delivery::Blocked => {
                                notice("Insertion paused. Check the field before using Paste last.")
                            }
                            Delivery::Wait => {
                                notice("Remaining text will go to the original app when you stop.")
                            }
                            Delivery::Delivered => {}
                        }
                    }
                    if last {
                        return Ok(draft);
                    }
                }
                Err("Continuous dictation cancelled.".into())
            })
            .ok()?;
        Some(Box::new(Self {
            recording: 0,
            tail_failed: false,
            clock: Pauses::new(),
            selection,
            stream: None,
            live: None,
            _demand: super::live_text::demand(),
            sender,
            in_flight,
            cancelled,
            writer: Some(writer),
        }))
    }
    pub(super) fn has_sealed_audio(&self) -> bool {
        self.clock.sealed > 0
    }

    pub(super) fn observe(&mut self, engine: &TranscriptionEngine, samples: &[f32]) -> bool {
        // A slow editor defers the next cut. Stop includes all unsealed audio.
        let cut = self.clock.observe(samples);
        if self.stream.is_none()
            && self.clock.last_voice > self.clock.sealed
            && engine.streams()
            && super::screen_vocabulary::live().is_empty()
        {
            self.stream = engine
                .begin_ignoring_head(0)
                .filter(|s| s.reusable_for(&[], true, true));
        }
        let start = self.clock.sealed;
        if let Some(stream) = &mut self.stream {
            let from = start + stream.fed();
            if self.clock.scanned >= from + super::STREAM_FEED_SAMPLES {
                stream.feed(&samples[from..self.clock.scanned]);
            }
            if let Some(partial) = stream.take_partial() {
                self.live
                    .get_or_insert_with(super::live_text::Publisher::new)
                    .show(&partial);
            }
        }
        if cut && self.in_flight.load(Ordering::Acquire) < 2 {
            let selection = self.selection.clone();
            let offline: crate::transcription::engine::Offline = Box::new(move |model, clip| {
                model
                    .activate(&selection)
                    .and_then(|t| t.transcribe_with_language(clip))
                    .map_err(|e| e.to_string())
            });
            // End at the observed quiet edge so the stream and the committed
            // clip cover exactly the same samples.
            let audio = samples[start..self.clock.scanned].to_vec();
            if let Ok(job) = engine.finish_with_chunks(self.stream.take(), None, audio, offline) {
                self.in_flight.fetch_add(1, Ordering::Release);
                if self.sender.try_send(Phrase::Decode(job)).is_ok() {
                    self.clock.sealed = self.clock.scanned;
                } else {
                    self.in_flight.fetch_sub(1, Ordering::Release);
                }
            }
            self.live = None;
        }
        self.clock.idle()
    }

    pub(crate) fn tail(&mut self, samples: Vec<f32>) -> Vec<f32> {
        self.live = None;
        self.stream = None;
        let offset = self.clock.sealed.min(samples.len());
        if offset == 0 {
            return samples;
        }
        let tail = &samples[offset..];
        if !super::LevelGate::measure(tail).passes() {
            return Vec::new();
        }
        tail.to_vec()
    }

    pub(crate) fn finish(mut self, text: String) -> Result<Draft, String> {
        let failure = "Could not finish continuous dictation.";
        let _ = self.sender.send(Phrase::Stop(text));
        let mut draft = self
            .writer
            .take()
            .ok_or(failure)?
            .join()
            .map_err(|_| failure)??;
        draft.failed |= self.tail_failed;
        Ok(draft)
    }
}

fn notice(text: &str) {
    crate::rune_ui::live_text::show_notice(text.into(), Duration::from_secs(4));
}

struct Pauses {
    segmenter: PauseSegmenter,
    speech: SpeechFrames,
    last_voice: usize,
    scanned: usize,
    sealed: usize,
}

impl Pauses {
    fn new() -> Self {
        Self {
            segmenter: PauseSegmenter::with_thresholds(
                Duration::from_millis(350),
                Duration::from_millis(650),
                Duration::from_secs(6),
                Duration::from_millis(480),
            ),
            speech: SpeechFrames::default(),
            last_voice: 0,
            scanned: 0,
            sealed: 0,
        }
    }

    fn observe(&mut self, samples: &[f32]) -> bool {
        while self.scanned + FRAME_SAMPLES <= samples.len() {
            let frame = &samples[self.scanned..self.scanned + FRAME_SAMPLES];
            self.scanned += FRAME_SAMPLES;
            if self.speech.is_speech(frame) {
                self.last_voice = self.scanned;
            }
            if self.segmenter.push(frame).is_some() {
                return true;
            }
        }
        false
    }

    fn idle(&self) -> bool {
        self.scanned - self.last_voice >= 120 * 16_000
    }
}

// Byte offsets always point into our own append-only string. Never infer
// which words landed by comparing two independent recognition runs.
#[derive(Default)]
pub(crate) struct Draft {
    pub(crate) raw: String,
    pub(crate) text: String,
    pub(crate) failed: bool,
    delivered: usize,
    state: Delivery,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Delivery {
    #[default]
    Delivered,
    Wait,
    Blocked,
}

impl Draft {
    fn append(&mut self, raw: &str, phrase: &str) {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return;
        }
        if !self.text.is_empty() {
            self.raw.push(' ');
            self.text.push(' ');
        }
        self.raw.push_str(raw.trim());
        self.text.push_str(phrase);
    }

    fn flush(&mut self, last: bool, insert: impl FnOnce(&str, bool) -> Delivery) {
        if self.pending().is_empty()
            || self.state == Delivery::Blocked
            || (!last && self.state == Delivery::Wait)
        {
            return;
        }
        self.state = insert(self.pending(), last);
        if self.state == Delivery::Delivered {
            self.delivered = self.text.len();
        }
    }

    pub(crate) fn pending(&self) -> &str {
        self.text[self.delivered..].trim_start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_dictation_pastes_each_final_once_and_keeps_one_history_text() {
        let mut draft = Draft::default();
        let mut field = Vec::new();
        for text in ["First thought.", "A second one.", ""] {
            draft.append(text, text);
            draft.flush(text.is_empty(), |words, _| {
                field.push(words.to_owned());
                Delivery::Delivered
            });
        }
        assert_eq!(field, ["First thought.", "A second one."]);
        assert_eq!(draft.text, "First thought. A second one.");
        assert_eq!(draft.pending(), "");
    }

    #[test]
    fn an_unconfirmed_write_stops_insertion_and_keeps_only_the_unsure_suffix() {
        let mut draft = Draft::default();
        draft.append("un", "Été.");
        draft.flush(false, |_, _| Delivery::Delivered);
        draft.append("deux", "Deux.");
        draft.flush(false, |_, _| Delivery::Blocked);
        draft.append("trois", "Trois.");
        draft.flush(true, |_, _| panic!("must not retry"));
        assert_eq!(draft.pending(), "Deux. Trois.");
        assert_eq!(draft.raw, "un deux trois");
    }

    #[test]
    fn breaths_do_not_cut_a_phrase_and_silence_alone_cannot_insert() {
        use crate::transcription::pause_segmenter::tests::utterance;
        let mut clock = Pauses::new();
        let audio = utterance(&[(0, 200), (700, 210), (750, 950), (800, 950)], -65.0);
        assert!(!clock.observe(&audio[..16_000]));
        assert!(clock.observe(&audio));
        assert!(clock.observe(&audio));
        assert!(!clock.observe(&audio));
        assert!(!clock.idle());
        let mut quiet = Pauses::new();
        assert!(!quiet.observe(&vec![0.0; 120 * 16_000]));
        assert!(quiet.idle());
    }

    #[test]
    #[ignore = "requires HEX_STREAM_MODEL and HEX_STREAM_WAV (16 kHz mono speech)"]
    fn two_real_pauses_insert_before_stop_without_a_final_replay() {
        use crate::transcription::{Transcriber, WarmTranscriber};
        let model = std::env::var("HEX_STREAM_MODEL").unwrap();
        let model = crate::parakeet::load_test_model(std::path::Path::new(&model)).unwrap();
        let engine = TranscriptionEngine::start(WarmTranscriber::serving(Transcriber::Gguf(
            Box::new(model),
        )))
        .unwrap();
        let mut reader = hound::WavReader::open(std::env::var("HEX_STREAM_WAV").unwrap()).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(reader.spec().channels, 1);
        let speech: Vec<_> = reader
            .samples::<i16>()
            .map(|s| f32::from(s.unwrap()) / 32768.0)
            .collect();
        let (send, receive) = mpsc::channel();
        let mut session = Session::with_test_editor(send);
        let mut samples = Vec::new();
        let mut inserted = Vec::new();
        for _ in 0..2 {
            for chunk in speech
                .chunks(800)
                .chain(std::iter::repeat_n(&[0.0; 800][..], 24))
            {
                samples.extend_from_slice(chunk);
                assert!(!session.observe(&engine, &samples));
            }
            let words = receive.recv_timeout(Duration::from_secs(20)).unwrap();
            assert!(!words.is_empty());
            inserted.push(words);
        }
        assert!(session.tail(samples).is_empty());
        assert!(session.has_sealed_audio());
        let draft = session.finish(String::new()).unwrap();
        assert_eq!(draft.text, inserted.join(" "));
        assert!(draft.pending().is_empty());
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn return_to_app_waits_for_stop_and_only_inserts_the_remaining_words() {
        let mut draft = Draft::default();
        draft.append("one", "One.");
        draft.flush(false, |_, _| Delivery::Delivered);
        draft.append("two", "Two.");
        draft.flush(false, |_, _| Delivery::Wait);
        draft.append("three", "Three.");
        draft.flush(false, |_, _| panic!("do not take focus"));
        draft.flush(true, |words, last| {
            assert!(last);
            assert_eq!(words, "Two. Three.");
            Delivery::Delivered
        });
        assert!(draft.pending().is_empty());
    }
}
