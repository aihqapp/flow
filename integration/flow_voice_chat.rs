// Only the bundled Ask helper marks a microphone turn opened after read-aloud.
use super::{
    DictationCapture, DictationClip, PARAKEET_SAMPLE_RATE, PRE_ROLL_DURATION,
    SILENCE_RELATIVE_FLOOR_DBFS, SILENCE_WINDOW_SAMPLES, audio::DictationAudio,
    context::ContextSnapshot, samples_for, window_levels_dbfs,
};
use crate::parakeet::{DictationJobId, DictationWorker, TranscriptionTarget};
use std::sync::mpsc::SyncSender;

const ONSET_WINDOWS: usize = 10; // 300 ms at 16 kHz

type Reply = SyncSender<Result<String, String>>;

/// Lives on the authenticated capture. Cancel, lease expiry or input loss
/// drops its pending reply, so no late job can enter another conversation.
#[derive(Default)]
pub(crate) struct VoiceTurn {
    checked: usize,
    pending: Option<(DictationJobId, Reply)>,
}

impl VoiceTurn {
    pub(crate) fn check(
        &mut self,
        source: &str,
        input: &DictationAudio,
        worker: &DictationWorker,
        reply: Reply,
    ) {
        if self.pending.is_some() {
            let _ = reply.send(Err("dictation-busy".into()));
            return;
        }
        let Ok(Some((mut clip, end))) = input.voice_pause(self.checked) else {
            let _ = reply.send(Err("microphone-lost".into()));
            return;
        };
        clip.prepare_voice_reply(source);
        // Same model and output path as /finish. The live recording and its
        // resampler keep collecting the beginning of a possible reply.
        match worker.transcribe(
            clip,
            TranscriptionTarget::Service,
            ContextSnapshot::default(),
            None,
        ) {
            Ok(job) => {
                self.pending = Some((job, reply));
                self.checked = end;
            }
            Err(_) => {
                let _ = reply.send(Err("transcription-failed".into()));
            }
        }
    }

    pub(crate) fn complete(
        &mut self,
        job: DictationJobId,
        result: &Result<String, String>,
    ) -> bool {
        let Some((_, reply)) = self.pending.take_if(|(id, _)| *id == job) else {
            return false;
        };
        let _ = reply.send(
            result
                .clone()
                .map_err(|_| "transcription-failed".to_owned()),
        );
        true
    }
}

impl DictationCapture {
    /// Copy only unchecked audio plus one normal pre-roll. A syllable may
    /// straddle the cut. Keep its onset but never include the prior playback.
    pub(super) fn voice_pause(&self, checked: usize) -> Option<(DictationClip, usize)> {
        let recording = self.recording.as_ref()?;
        let start = checked.saturating_sub(samples_for(PRE_ROLL_DURATION, PARAKEET_SAMPLE_RATE));
        let samples = self.recorded_from(start);
        let press = samples_for(recording.pre_press, PARAKEET_SAMPLE_RATE);
        let mut clip = DictationClip::from_pcm(samples.to_vec());
        clip.press_samples = press.saturating_sub(start).min(samples.len());
        Some((clip, start + samples.len()))
    }
}

impl DictationClip {
    pub(crate) fn prepare_voice_reply(&mut self, source: &str) {
        if source != "Flow Voice follow-up" {
            return;
        }
        // A warm microphone can hold the end of the spoken answer. Use the
        // actual boundary, since cold starts have no pre-roll and delayed
        // starts may already have received the beginning of the reply.
        let released = self.released();
        let start = self.press_samples.min(released.len());
        let quiet = quiet_lead_in(&released[start..]);
        if quiet > 0 {
            // The retained gap already gives the model context.
            self.samples.drain(..start + quiet);
        } else {
            // At the edge of a clip, even an intact consonant can be
            // misheard. Give the model silence without delaying capture.
            self.samples.splice(
                ..start,
                std::iter::repeat_n(0., ONSET_WINDOWS * SILENCE_WINDOW_SAMPLES),
            );
        }
        self.press_samples = 0;
    }
}

fn quiet_lead_in(audio: &[f32]) -> usize {
    // A first word can sit below the live detector's -54 + 9 dB threshold.
    // A quiet word need not start the live pause timer. Protect sustained
    // sound at the start outright. Elsewhere require two full pause
    // intervals below the quiet speech floor (2 × 850 ms, rounded up).
    const PAUSE_WINDOWS: usize = 57;
    let mut onset = 0;
    let mut quiet = 0;
    let mut cut = 0;
    for (index, db) in window_levels_dbfs(audio).enumerate() {
        if db >= -45. {
            return cut;
        }
        if db < SILENCE_RELATIVE_FLOOR_DBFS {
            onset = 0;
            quiet += 1;
            if quiet >= PAUSE_WINDOWS {
                cut = (index + 1 - ONSET_WINDOWS) * SILENCE_WINDOW_SAMPLES;
            }
        } else {
            quiet = 0;
            if index < ONSET_WINDOWS {
                onset += 1;
                if onset >= 3 {
                    return 0;
                }
            }
        }
    }
    // A manually stopped whisper may never have crossed the threshold.
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::CaptureInstant;
    use crate::dictation::{DictationCapture, Finish};
    use std::time::Duration;

    const FOLLOW_UP: &str = "Flow Voice follow-up";

    fn tone(amplitude: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| amplitude * (i as f32 * std::f32::consts::TAU / 32.).sin())
            .collect()
    }

    fn warm_clip() -> DictationClip {
        let end = CaptureInstant::from_nanos(10_000_000_000);
        let start = end.checked_sub(Duration::from_millis(200)).unwrap();
        let mut capture = DictationCapture::new(16_000);
        let mut before = tone(0.2, 12_800);
        before.extend_from_slice(&tone(0.05, 3_200));
        capture.ingest(&before, end);
        capture.start_programmatic_at(start);
        capture.ingest(&tone(0.1, 8_000), end + Duration::from_millis(500));
        let Finish::Transcribe(clip) = capture.finish(end + Duration::from_millis(500)) else {
            panic!("expected programmatic audio");
        };
        clip
    }

    #[test]
    fn noise_check_keeps_the_start_of_a_reply_and_never_replays_the_noise() {
        let start = CaptureInstant::from_nanos(10_000_000_000);
        for rate in [16_000, 44_100, 48_000] {
            let mut capture = DictationCapture::new(rate);
            let second = rate as usize;
            capture.ingest(&tone(0.6, second), start); // playback
            capture.start_programmatic_at(start);
            let mut noise = tone(0.4, second / 2);
            noise.resize(second * 2, 0.);
            // The first 60 ms of a quick reply precede the snapshot. The
            // rest arrives while the model is checking the noise.
            let onset = second * 60 / 1_000;
            noise.extend_from_slice(&tone(0.02, onset));
            capture.ingest(&noise, start + Duration::from_millis(2_060));
            let (mut check, end) = capture.voice_pause(0).unwrap();
            check.prepare_voice_reply(FOLLOW_UP);
            assert!(check.samples.iter().all(|v| v.abs() < 0.5));
            assert!(capture.is_recording());
            let mut reply = tone(0.15, second);
            reply.resize(second * 2, 0.);
            let now = start + Duration::from_millis(4_060);
            capture.ingest(&reply, now);
            let (mut next, through) = capture.voice_pause(end).unwrap();
            next.prepare_voice_reply(FOLLOW_UP);
            assert!(next.samples.iter().all(|v| v.abs() < 0.25));
            assert!(capture.is_recording());
            let Finish::Transcribe(full) = capture.finish(now) else {
                panic!("pause ended the capture");
            };
            // Check the actual resampled audio without relying on its exact
            // group delay. Include the onset and the entire following word.
            let first = full.press_samples + 2 * 16_000;
            assert!(
                full.samples[first..first + 960]
                    .iter()
                    .any(|v| v.abs() > 0.01)
            );
            assert!(next.samples.ends_with(&full.samples[first..through]));
            assert!(capture.voice_pause(through).is_none());
        }
    }

    #[test]
    fn playback_before_the_request_never_reaches_the_reply() {
        let mut clip = warm_clip();
        let boundary = clip.press_samples;
        assert_eq!(boundary, 7_200);
        let expected = clip.samples[boundary..].to_vec();
        clip.prepare_voice_reply(FOLLOW_UP);
        // Includes 200 ms of speech in the ring when the job arrived.
        assert_eq!(clip.samples.len(), expected.len() + 4_800);
        assert!(clip.samples[..4_800].iter().all(|x| *x == 0.));
        assert!(clip.samples.ends_with(&expected));
        assert_eq!(clip.press_samples, 0);
    }

    #[test]
    fn quiet_audio_before_a_delayed_reply_is_excluded() {
        let mut samples = vec![0.; 8_000];
        samples.extend_from_slice(&tone(0.004, 16_000)); // faint room speech
        samples.extend_from_slice(&tone(0.0003, 32_000)); // quiet gap
        let mut reply = tone(0.003, 3_200); // soft onset
        reply.extend_from_slice(&tone(0.05, 16_000));
        reply.extend_from_slice(&[0.; 8_000]); // thinking pause
        reply.extend_from_slice(&tone(0.004, 5_000)); // quiet ending
        samples.extend_from_slice(&reply);
        let mut clip = DictationClip::for_test(samples);
        clip.prepare_voice_reply(FOLLOW_UP);
        assert!(clip.samples.len() < reply.len() + 8_000);
        assert!(clip.samples.ends_with(&reply));
        assert!(
            clip.samples[..clip.samples.len() - reply.len()]
                .iter()
                .all(|x| x.abs() <= 0.0003)
        );
    }

    #[test]
    fn a_delayed_quiet_word_is_not_lost_before_a_louder_explanation() {
        let mut samples = vec![0.; 9_600];
        let mut reply = tone(0.01, 4_800);
        reply.extend_from_slice(&[0.; 9_600]);
        reply.extend_from_slice(&tone(0.3, 8_000));
        samples.extend_from_slice(&reply);
        let mut clip = DictationClip::for_test(samples);
        clip.prepare_voice_reply(FOLLOW_UP);
        assert!(clip.samples.ends_with(&reply));
    }

    #[test]
    fn immediate_soft_speech_and_a_thinking_pause_survive_a_louder_word() {
        let mut samples = tone(0.012, 8_000);
        samples.extend_from_slice(&[0.; 8_000]);
        samples.extend_from_slice(&tone(0.3, 8_000));
        assert_eq!(quiet_lead_in(&samples), 0);
    }

    #[test]
    fn a_quiet_first_word_survives_until_a_louder_second_word() {
        // 420 ms below the live detector's threshold. A thinking pause
        // can exceed the auto-finish interval for an undetected word.
        for (delay, pause) in [
            (0, 60),
            (380, 60),
            (2_000, 60),
            (0, 840),
            (0, 900),
            (380, 900),
            (0, 2200),
        ] {
            let mut reply = tone(0.004, 6_720);
            reply.resize(reply.len() + pause * 16, 0.);
            reply.extend_from_slice(&tone(0.05, 8_000));
            let mut samples = vec![0.; delay * 16];
            samples.extend_from_slice(&reply);
            let mut clip = DictationClip::for_test(samples);
            clip.prepare_voice_reply(FOLLOW_UP);
            assert!(
                clip.samples.ends_with(&reply),
                "onset {delay} ms, pause {pause} ms"
            );
        }
    }

    #[test]
    fn normal_capture_and_quick_replies_keep_their_opening_words() {
        let mut manual = warm_clip();
        let original = manual.samples.clone();
        manual.prepare_voice_reply("Flow");
        assert_eq!(manual.samples, original);
        for samples in [tone(0.08, 16_000), tone(0.002, 1_600)] {
            let mut immediate = DictationClip::for_test(samples.clone());
            immediate.prepare_voice_reply(FOLLOW_UP);
            assert_eq!(immediate.samples.len(), samples.len() + 4_800);
            assert!(immediate.samples[..4_800].iter().all(|x| *x == 0.));
            assert!(immediate.samples.ends_with(&samples));
        }
    }
}
