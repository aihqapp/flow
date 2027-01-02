//! Local English Parakeet retries for the Dictation recovery Lab.
//! Retry only press-to-release audio, preserving original audio for History.
use super::{DictationClip, LevelGate, PARAKEET_SAMPLE_RATE};
use crate::transcription::engine::TranscriptionEngine;
use crate::transcription::{
    Heard,
    models::TranscriptionModelId,
    speech_detector::{SpeechDetection, contains_speech, detect_speech},
};
use color_eyre::eyre::Result;
use std::ops::Range;
use std::sync::Arc;

const MAX_SAMPLES: usize = PARAKEET_SAMPLE_RATE as usize * 15;
const MARGIN: usize = PARAKEET_SAMPLE_RATE as usize / 10;

pub(crate) struct Recovery {
    range: Range<usize>,
    mode: Mode,
}
#[derive(Debug, PartialEq)]
enum Mode {
    RetryBlank,
    Quiet(f32),
}

impl DictationClip {
    pub(crate) fn admit_dictation(&mut self, ordinary: bool) -> bool {
        let accepted = !self.is_near_silent();
        if !ordinary
            || !crate::labs::dictation_recovery()
            || self.continuous.is_some()
            || crate::labs::yolo_mode_apps().is_some()
            || crate::app_settings::transcription_selection().1.model
                != TranscriptionModelId::ParakeetUnifiedEnglish
        {
            return accepted;
        }
        self.prepare_recovery(accepted)
    }

    fn prepare_recovery(&mut self, accepted: bool) -> bool {
        let end = self.released().len();
        let range = self.press_samples.min(end)..end;
        if range.is_empty() || range.len() > MAX_SAMPLES {
            return accepted;
        }
        let mode = if accepted {
            Mode::RetryBlank
        } else {
            let audio = &self.samples[range.clone()];
            let gate = LevelGate::measure(audio);
            let Some(mode) = quiet_admission(
                audio,
                gate.passes(),
                gate.sustained_ms(),
                self.live_text_heard_words(),
            ) else {
                return false;
            };
            mode
        };
        // Keep live words through admission. For short Unified English takes,
        // finalizing the preview often costs a second decode when opening
        // coverage or punctuation fails. Use the full clip directly instead.
        // Quiet takes must also pass the two-word check in Recovery::decode.
        if self.stream.is_some() || matches!(mode, Mode::Quiet(_)) {
            self.stream = None;
            self.pause_chunks = None;
        }
        self.recovery = Some(Recovery { range, mode });
        true
    }
}

fn gain(audio: &[f32]) -> Option<f32> {
    let peak = audio.iter().map(|x| x.abs()).fold(0_f32, f32::max);
    (peak >= 0.0001 && peak.is_finite()).then(|| (0.5 / peak).clamp(1., 100.))
}

fn amplify(audio: &[f32], gain: f32) -> Vec<f32> {
    audio.iter().map(|x| x * gain).collect()
}

fn quiet_admission(audio: &[f32], passed: bool, ms: u64, live: bool) -> Option<Mode> {
    if !passed && ms >= 120 && live && contains_speech(audio) == Some(true) {
        return Some(Mode::RetryBlank);
    }
    let gain = gain(audio)?;
    if gain < 8. || (!passed && !(live && ms >= 90)) {
        return None;
    }
    (contains_speech(&amplify(audio, gain)) == Some(true)).then_some(Mode::Quiet(gain))
}

fn has_two_words(heard: &Heard) -> bool {
    heard
        .text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .nth(1)
        .is_some()
}

// Check the final transcript once, including streamed and chunked results.
// Yield to the next dictation instead of interrupting its live stream.
pub(crate) struct BlankRetry {
    engine: Arc<TranscriptionEngine>,
    audio: Vec<f32>,
}

impl BlankRetry {
    pub(crate) fn finish(self, original: String) -> String {
        if original.chars().any(char::is_alphanumeric) {
            return original;
        }
        let audio = self.audio;
        self.engine
            .background(move |model| {
                if model.model_id() != Some(TranscriptionModelId::ParakeetUnifiedEnglish) {
                    return None;
                }
                let transcriber = model.active()?;
                retry_blank(audio, |s| transcriber.transcribe_with_language(s))
                    .ok()
                    .filter(has_two_words)
                    .map(|h| h.text)
            })
            .ok()
            .flatten()
            .flatten()
            .unwrap_or(original)
    }
}

impl Recovery {
    pub(crate) fn blank_retry(
        &self,
        engine: &Arc<TranscriptionEngine>,
        samples: &[f32],
    ) -> Option<BlankRetry> {
        if self.mode != Mode::RetryBlank {
            return None;
        }
        Some(BlankRetry {
            engine: engine.clone(),
            audio: samples.get(self.range.clone())?.to_vec(),
        })
    }

    pub(crate) fn decode(
        self,
        samples: Vec<f32>,
        mut decode: impl FnMut(Vec<f32>) -> Result<Heard>,
    ) -> Result<Heard> {
        let Mode::Quiet(gain) = self.mode else {
            return decode(samples);
        };
        let Some(audio) = samples.get(self.range) else {
            return Ok(Heard::default());
        };
        let first = decode(amplify(audio, gain))?;
        if has_two_words(&first) {
            return Ok(first);
        }
        let second = decode(audio.to_vec())?;
        Ok(if has_two_words(&second) {
            second
        } else {
            Heard::default()
        })
    }
}

fn retry_blank(
    audio: Vec<f32>,
    mut decode: impl FnMut(Vec<f32>) -> Result<Heard>,
) -> Result<Heard> {
    let original = Heard::default();
    let Some(gain) = gain(&audio) else {
        return Ok(original);
    };
    let normalized = amplify(&audio, gain);
    if contains_speech(&normalized) != Some(true) {
        return Ok(original);
    }
    // Change frame alignment without cutting off the opening.
    let mut shifted = vec![0.; MARGIN];
    shifted.extend_from_slice(&normalized);
    let first = decode(shifted)?;
    if has_two_words(&first) {
        return Ok(first);
    }
    if let SpeechDetection::Speech(span) = detect_speech(&normalized) {
        let mut bounded = vec![0.; MARGIN];
        bounded.extend_from_slice(
            &normalized
                [span.start.saturating_sub(MARGIN)..(span.end + MARGIN).min(normalized.len())],
        );
        let second = decode(bounded)?;
        if has_two_words(&second) {
            return Ok(second);
        }
    }
    Ok(original)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::speech_detector::{override_bounds_for_test, override_for_test};

    #[test]
    fn live_words_admit_the_take_before_recovery_releases_the_preview() {
        use crate::transcription::engine::{Command, Partial};
        let (engine, commands) = TranscriptionEngine::for_test();
        let engine = engine.with_live_text();
        let mut clip = DictationClip::for_test([0.1, -0.1].repeat(8000));
        clip.stream = Some(Box::new(engine.begin().unwrap()));
        let Command::Begin {
            partials: Some(slot),
            ..
        } = commands.try_recv().unwrap()
        else {
            panic!("missing live preview");
        };
        let _detector = override_for_test(Some(false));
        assert!(clip.is_near_silent());
        slot.publish(Partial {
            stable: "hello".into(),
            tentative: String::new(),
        });
        let accepted = !clip.is_near_silent();
        assert!(accepted);
        assert!(clip.prepare_recovery(accepted));
        assert!(clip.take_stream().is_none());
        assert!(matches!(commands.try_recv(), Ok(Command::Cancel { .. })));
        assert_eq!(clip.recovery.unwrap().mode, Mode::RetryBlank);

        let mut long = DictationClip::for_test(vec![0.1; MAX_SAMPLES + 1]);
        long.stream = Some(Box::new(engine.begin().unwrap()));
        assert!(long.prepare_recovery(true));
        assert!(long.take_stream().is_some());
    }

    #[test]
    fn live_and_gain_paths_require_speech() {
        let quiet = [0.002; 16000];
        for verdict in [None, Some(false)] {
            let _guard = override_for_test(verdict);
            assert_eq!(quiet_admission(&quiet, true, 300, false), None);
            assert_eq!(quiet_admission(&quiet, false, 120, true), None);
        }
        let _guard = override_for_test(Some(true));
        assert_eq!(
            quiet_admission(&quiet, false, 120, true),
            Some(Mode::RetryBlank)
        );
        assert_eq!(
            quiet_admission(&quiet, false, 90, true),
            Some(Mode::Quiet(100.))
        );
        assert_eq!(quiet_admission(&quiet, false, 90, false), None);
        assert_eq!(quiet_admission(&quiet, false, 60, true), None);
        assert_eq!(quiet_admission(&[0.2; 100], true, 300, false), None);
        assert_eq!(quiet_admission(&[0.; 100], true, 300, false), None);
    }

    #[test]
    fn quiet_decode_is_bounded_and_never_uses_pre_press_or_tail() {
        let mut calls = 0;
        let plan = Recovery {
            range: 1..3,
            mode: Mode::Quiet(10.),
        };
        let result = plan
            .decode(vec![1., 0.05, 0.05, 1.], |s| {
                calls += 1;
                assert_eq!(s, vec![if calls == 1 { 0.5 } else { 0.05 }; 2]);
                Ok("one ...".to_string().into())
            })
            .unwrap();
        assert_eq!(calls, 2);
        assert!(result.text.is_empty());
    }

    #[test]
    fn preserves_even_one_word_and_skips_long_takes() {
        let mut long = DictationClip::for_test(vec![0.1; MAX_SAMPLES + 1]);
        assert!(!long.prepare_recovery(false));
        assert!(long.prepare_recovery(true));
        assert!(long.recovery.is_none());
        let mut clip = DictationClip::for_test(vec![0.1; 2000]);
        assert!(clip.prepare_recovery(true));
        let mut calls = 0;
        let heard = clip
            .recovery
            .unwrap()
            .decode(clip.samples, |_| {
                calls += 1;
                Ok("yes".to_string().into())
            })
            .unwrap();
        assert_eq!(heard.text, "yes");
        assert_eq!(calls, 1);
    }

    #[test]
    fn retry_checks_the_final_result_and_ignores_an_unavailable_detector() {
        let (engine, commands) = TranscriptionEngine::for_test();
        let retry = BlankRetry {
            engine: Arc::new(engine),
            audio: vec![0.1; 1600],
        };
        assert_eq!(retry.finish("yes".into()), "yes");
        assert!(commands.try_iter().all(|command| !matches!(
            command,
            crate::transcription::engine::Command::Background { .. }
        )));
        let _guard = override_for_test(None);
        let result = retry_blank(vec![0.1; 1600], |_| panic!("unverified speech"));
        assert!(result.unwrap().text.is_empty());
    }

    #[test]
    fn blank_retry_requires_positive_detection_and_uses_context() {
        let _guard = override_for_test(Some(true));
        let _span = override_bounds_for_test(Some(3200..6400));
        let mut sizes = Vec::new();
        let heard = retry_blank(vec![0.1; 16000], |samples| {
            sizes.push(samples.len());
            Ok(if sizes.len() == 2 {
                "two words".to_string().into()
            } else {
                Heard::default()
            })
        })
        .unwrap();
        assert_eq!(sizes, [17600, 8000]);
        assert_eq!(heard.text, "two words");
    }
}
