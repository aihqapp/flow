//! Hands-free Ask uses an independent Silero stream. A dictation check resets
//! the shared detector's state, so its session cannot span microphone taps.
use super::{THRESHOLD, VadSession, load, transcription_models as models};
use crate::dictation::StreamingResampler;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

struct Detector {
    session: VadSession,
    input: Option<(u32, StreamingResampler)>,
}

impl Detector {
    fn open() -> Option<Self> {
        // Never let an interruption check initiate a download.
        let path = models::speech_detector_path().ok()?;
        if !models::speech_detector_installed()
            || models::sha256_hex(&path, None).ok()? != models::SPEECH_DETECTOR_ARTIFACT.sha256
        {
            return None;
        }
        Some(Self {
            session: load(&path).ok()?,
            input: None,
        })
    }

    fn feed(&mut self, samples: &[f32], rate: u32) -> Option<i32> {
        if !(8_000..=192_000).contains(&rate) || samples.iter().any(|n| !n.is_finite()) {
            return None;
        }
        if self.input.is_none() {
            self.input = Some((rate, StreamingResampler::new(rate).ok()?));
        }
        let (initial, resampler) = self.input.as_mut()?;
        if *initial != rate {
            return None;
        }
        let mono = resampler.push(samples);
        if mono.is_empty() {
            return Some(2);
        }
        // stream_feed retains partial 512-sample frames across calls. Swift
        // times speech and silence against the original microphone clock.
        let frames = self.session.stream_feed(&mono).ok()?;
        Some(match frames.probs.last() {
            Some(&p) if p.is_finite() => i32::from(f64::from(p) >= THRESHOLD),
            Some(_) => return None,
            None => 2,
        })
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn flow_vad_open() -> *mut c_void {
    catch_unwind(Detector::open)
        .ok()
        .flatten()
        .map_or(ptr::null_mut(), |d| Box::into_raw(Box::new(d)).cast())
}

/// # Safety
/// The worker exclusively owns a live handle and supplies readable mono
/// samples for this call only. A failed feed requires closing the handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flow_vad_feed(
    session: *mut c_void,
    samples: *const f32,
    count: isize,
    rate: u32,
) -> i32 {
    if session.is_null() || samples.is_null() || count <= 0 || count > isize::MAX / 4 {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the serial worker keeps the session and buffer live.
        let detector = unsafe { &mut *session.cast::<Detector>() };
        let pcm = unsafe { std::slice::from_raw_parts(samples, count as usize) };
        detector.feed(pcm, rate).unwrap_or(-1)
    }))
    .unwrap_or(-1)
}

/// # Safety
/// Close each non-null handle exactly once, after its last feed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn flow_vad_close(session: *mut c_void) {
    if !session.is_null() {
        // SAFETY: this is the matching Box::into_raw from flow_vad_open.
        drop(unsafe { Box::from_raw(session.cast::<Detector>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_detector_does_not_download_or_mark_speech() {
        models::set_test_models_dir(Some(std::env::temp_dir().join("absent-flow-vad")));
        let handle = flow_vad_open();
        models::set_test_models_dir(None);
        assert!(handle.is_null());
        unsafe {
            assert_eq!(flow_vad_feed(handle, ptr::null(), 0, 16_000), -1);
            flow_vad_close(handle);
        }
    }

    #[test]
    #[ignore = "requires the pinned Silero model in the disposable profile"]
    fn real_detector_keeps_state_across_uneven_taps() {
        let wav = include_bytes!("../../../tests/fixtures/vocabulary/audio/term-gpui-1.wav");
        let speech: Vec<_> = hound::WavReader::new(&wav[..])
            .unwrap()
            .samples::<i16>()
            .map(|s| f32::from(s.unwrap()) / 32768.0)
            .collect();
        for rate in [16_000, 44_100, 48_000] {
            let handle = flow_vad_open();
            assert!(!handle.is_null());
            let feed = |pcm: &[f32]| unsafe {
                flow_vad_feed(handle, pcm.as_ptr(), pcm.len() as isize, rate)
            };
            assert_eq!(feed(&[0.0; 127]), 2);
            assert_eq!(feed(&vec![0.0; rate as usize / 2]), 0);
            let native: Vec<_> = (0..speech.len() * rate as usize / 16_000)
                .map(|i| speech[i * 16_000 / rate as usize])
                .collect();
            let mut run = 0;
            let mut longest = 0;
            for chunk in native.chunks(317) {
                match feed(chunk) {
                    1 => run += 1,
                    0 => run = 0,
                    2 => continue,
                    error => panic!("Unexpected detector status {error}"),
                }
                longest = longest.max(run);
            }
            assert!(longest >= 4, "No sustained speech at {rate} Hz");
            assert_eq!(feed(&[f32::NAN]), -1);
            unsafe { flow_vad_close(handle) };
        }
    }
}
