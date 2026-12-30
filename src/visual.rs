//! On-device recognition. Adapters own scope, consent and hit testing.
//! A label can complete an existing binding. It never authorizes input.
use anyhow::Result;
#[cfg(target_os = "macos")]
use anyhow::ensure;
use std::time::Instant;

// Only synthetic model initialization may spend this long. No observation,
// real capture, receipt, permission or input may reuse this deadline.
#[allow(dead_code)]
pub(crate) const PREPARATION: std::time::Duration = std::time::Duration::from_secs(30);

/// Native windows can snap the bottom edge inward by a logical point.
/// Require the exact top edge, origin and width. Never accept overflow.
#[cfg(feature = "computer-plans")]
#[allow(dead_code)] // Standalone recognition tests have no window.
pub(crate) fn fills_display(actual: [f64; 4], available: [f64; 4]) -> bool {
    actual[..3] == available[..3]
        && actual[2] > 0.
        && actual[3] > 0.
        && matches!(available[3] - actual[3], 0.0 | 1.0)
}

/// Match structured and locally recognized labels using the same Unicode
/// rules. Canonically equivalent duplicates still count as separate hits.
#[allow(dead_code)] // Standalone crop tests only run recognition.
pub(crate) fn normalized(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let clean = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if clean.is_ascii() {
        clean
    } else {
        clean.nfc().collect()
    }
}

#[derive(Debug)]
pub(crate) struct Label {
    pub text: String,
    /// Normalized x, y (from top), width, height.
    pub bounds: [f64; 4],
    pub icon: bool,
}

/// # Safety
/// The controller supplies a borrowed CGImage valid for this call.
#[cfg(target_os = "macos")]
#[allow(dead_code)] // The browser uses labels() instead.
pub(crate) unsafe fn recognize(
    image: *const std::ffi::c_void,
    deadline: Instant,
    allow_rectangle_icon: bool,
) -> Result<Vec<Label>> {
    // SAFETY: same contract as this entry point.
    unsafe { mac::recognize(image, deadline, allow_rectangle_icon) }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use anyhow::Context;
    use objc2::{
        Encode, Encoding, class, msg_send,
        rc::{Allocated, Retained},
        runtime::{AnyObject, Bool},
    };
    use std::{
        ffi::{CStr, c_char, c_void},
        ptr::{null, null_mut},
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread,
    };

    type Raw = *const c_void;

    #[link(name = "Vision", kind = "framework")]
    unsafe extern "C" {
        static VNComputeStageMain: *mut AnyObject;
    }
    // Small UI crops cannot amortize Neural Engine model compilation. Use
    // the CPU for recognition when the request explicitly supports it.
    fn use_cpu(request: &AnyObject) {
        // SAFETY: Vision provides the dictionary, stage and device objects
        // inside the request's autorelease pool. Nil leaves the default.
        if objc2::available!(macos = 14.0) {
            unsafe {
                let map: *mut AnyObject = msg_send![request,supportedComputeStageDevicesAndReturnError:null_mut::<*mut AnyObject>()];
                if map.is_null() {
                    return;
                }
                let devices: *mut AnyObject = msg_send![map,objectForKey:VNComputeStageMain];
                if devices.is_null() {
                    return;
                }
                let count: usize = msg_send![devices, count];
                for i in 0..count {
                    let device: *mut AnyObject = msg_send![devices,objectAtIndex:i];
                    let cpu: Bool = msg_send![device,isKindOfClass:class!(MLCPUComputeDevice)];
                    if cpu.as_bool() {
                        let _: () = msg_send![request,setComputeDevice:device,forComputeStage:VNComputeStageMain];
                        return;
                    }
                }
            }
        }
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(allocator: Raw, bytes: *const u8, count: isize) -> Raw;
        fn CFRetain(object: Raw) -> Raw;
        fn CFRelease(object: Raw);
    }
    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        fn CGImageSourceCreateWithData(data: Raw, options: Raw) -> Raw;
        fn CGImageSourceCreateImageAtIndex(source: Raw, index: usize, options: Raw) -> Raw;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGImageGetWidth(image: Raw) -> usize;
        fn CGImageGetHeight(image: Raw) -> usize;
        fn CGColorSpaceCreateDeviceGray() -> Raw;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits: usize,
            stride: usize,
            space: Raw,
            info: u32,
        ) -> Raw;
        fn CGBitmapContextCreateImage(context: Raw) -> Raw;
    }

    #[repr(C)]
    struct Rect(f64, f64, f64, f64);

    // SAFETY: CGFloat is double on supported 64-bit macOS architectures.
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct(
            "CGRect",
            &[
                Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]),
                Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]),
            ],
        );
    }

    enum Image {}
    // SAFETY: Vision's CGImageRef parameter points to the opaque CGImage.
    unsafe impl objc2::RefEncode for Image {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
    }

    struct OwnedImage(Raw);
    // SAFETY: CGImage is immutable. Only the private retention created below
    // crosses the thread boundary. The capture's original borrow stays local.
    unsafe impl Send for OwnedImage {}

    impl Drop for OwnedImage {
        fn drop(&mut self) {
            // SAFETY: every instance owns one non-null +1 CGImage reference.
            unsafe { CFRelease(self.0) }
        }
    }

    // One task per process. A synchronous Vision call can stall during first
    // initialization. Expire its receiver on time and refuse another job while
    // any earlier worker still owns a frame. Late results have no recipient.
    static BUSY: AtomicBool = AtomicBool::new(false);
    // Some Vision versions return confidence below our floor even on
    // synthetic text. Skip the redundant pass for small, eligible crops.
    static DIRECT_ACCURATE: AtomicBool = AtomicBool::new(false);
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release)
        }
    }
    fn bounded(
        deadline: Instant,
        mut check: impl FnMut() -> Result<()>,
        work: impl FnOnce() -> Result<Vec<Label>> + Send + 'static,
    ) -> Result<Vec<Label>> {
        ensure!(Instant::now() < deadline, "Expired image.");
        ensure!(
            BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok(),
            "Recognition still running."
        );
        let running = Running;
        let (tx, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("flow-recognition".into())
            .spawn(move || {
                let result = work();
                drop(running);
                let _ = tx.send(result);
            })?;
        let result = loop {
            check()?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            ensure!(!remaining.is_zero(), "Recognition stopped or expired.");
            match rx.recv_timeout(remaining.min(std::time::Duration::from_millis(12))) {
                Ok(result) => break result?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("Recognition stopped."),
            }
        };
        ensure!(Instant::now() <= deadline, "Expired labels.");
        Ok(result)
    }

    /// Vision initializes synchronously on its first request. Do that on a
    /// synthetic, process-owned image before requesting fresh screen evidence.
    /// The same single-worker guard covers both preparation and real lookups.
    pub(super) fn prepare(deadline: Instant, check: impl FnMut() -> Result<()>) -> Result<()> {
        static READY: AtomicBool = AtomicBool::new(false);
        ensure!(
            Instant::now() < deadline,
            "Recognition preparation expired."
        );
        if READY.load(Ordering::Acquire) {
            return Ok(());
        }
        let end = deadline.min(Instant::now() + PREPARATION);
        bounded(end, check, move || {
            // A blank image initializes only detection. Four synthetic zero
            // glyphs exercise recognition too. No result becomes evidence.
            let mut pixels = [255u8; 128 * 64];
            for x in [24, 45, 66, 87] {
                for y in 0..26 {
                    for dx in 0..17 {
                        if !(3..23).contains(&y) || !(3..14).contains(&dx) {
                            pixels[(19 + y) * 128 + x + dx] = 0;
                        }
                    }
                }
            }
            // SAFETY: the gray bitmap borrows a fully initialized buffer
            // throughout image creation and both synchronous passes.
            let image = unsafe {
                let space = CGColorSpaceCreateDeviceGray();
                ensure!(!space.is_null(), "No grayscale space.");
                let ctx =
                    CGBitmapContextCreate(pixels.as_mut_ptr().cast(), 128, 64, 8, 128, space, 0);
                CFRelease(space);
                ensure!(!ctx.is_null(), "No preparation context.");
                let image = CGBitmapContextCreateImage(ctx);
                CFRelease(ctx);
                ensure!(!image.is_null(), "No preparation image.");
                OwnedImage(image)
            };
            let ambiguous = pass(&image, end, true)?.is_none();
            let _ = pass(&image, end, false)?;
            DIRECT_ACCURATE.store(ambiguous, Ordering::Release);
            Ok(Vec::new())
        })?;
        READY.store(true, Ordering::Release);
        Ok(())
    }

    /// # Safety
    /// image must be a valid borrowed CGImage for the duration of this call.
    pub(super) unsafe fn recognize(
        image: Raw,
        deadline: Instant,
        allow_rectangle_icon: bool,
    ) -> Result<Vec<Label>> {
        ensure!(
            !image.is_null() && Instant::now() < deadline,
            "Expired image."
        );
        // SAFETY: the controller borrows a CGImage for this call. Give the
        // worker its own reference in case that callback must return early.
        let image = OwnedImage(unsafe { CFRetain(image) });
        bounded(
            deadline,
            || Ok(()),
            move || detect(image, deadline, allow_rectangle_icon),
        )
    }

    // The controller passes CGImage directly. The browser uses a clipped PNG.
    pub(super) fn decode(
        png: Vec<u8>,
        deadline: Instant,
        allow_rectangle_icon: bool,
    ) -> Result<Vec<Label>> {
        bounded(
            deadline,
            || Ok(()),
            move || {
                // SAFETY: all Create results are checked and released once after use.
                let image = unsafe {
                    let data = CFDataCreate(null(), png.as_ptr(), png.len() as isize);
                    ensure!(!data.is_null(), "Image unavailable.");
                    let source = CGImageSourceCreateWithData(data, null());
                    CFRelease(data);
                    ensure!(!source.is_null(), "Bad image.");
                    let image = CGImageSourceCreateImageAtIndex(source, 0, null());
                    CFRelease(source);
                    ensure!(!image.is_null(), "Unreadable image.");
                    OwnedImage(image)
                };
                detect(image, deadline, allow_rectangle_icon)
            },
        )
    }

    fn detect(
        image: OwnedImage,
        deadline: Instant,
        allow_rectangle_icon: bool,
    ) -> Result<Vec<Label>> {
        // SAFETY: the image remains owned until all synchronous calls return.
        let pixels = unsafe { CGImageGetWidth(image.0).saturating_mul(CGImageGetHeight(image.0)) };
        ensure!((1..=16_777_216).contains(&pixels), "Invalid image size.");
        let small = pixels <= 1_048_576;
        let initial = if small && DIRECT_ACCURATE.load(Ordering::Acquire) {
            None
        } else {
            pass(&image, deadline, true)?
        };
        let labels = match initial {
            Some(labels) => labels,
            None => {
                // Never lower the confidence requirement. Retry only the already
                // authorized small crop once under the original time budget.
                ensure!(small, "Ambiguous large region.");
                pass(&image, deadline, false)?.context("Ambiguous local text.")?
            }
        };
        if allow_rectangle_icon && labels.is_empty() {
            return rectangles(&image, deadline);
        }
        Ok(labels)
    }

    fn pass(image: &OwnedImage, deadline: Instant, fast: bool) -> Result<Option<Vec<Label>>> {
        ensure!(Instant::now() < deadline, "Expired image.");
        // SAFETY: the arguments match Vision's Objective-C selectors and the
        // pool holds observations until their labels and bounds are copied.
        objc2::rc::autoreleasepool(|_| unsafe {
            let options: Retained<AnyObject> = msg_send![class!(NSDictionary), new];
            let handler: Allocated<AnyObject> = msg_send![class!(VNImageRequestHandler), alloc];
            let handler: Retained<AnyObject> =
                msg_send![handler, initWithCGImage: image.0.cast::<Image>(), options: &*options];
            let request: Retained<AnyObject> = msg_send![class!(VNRecognizeTextRequest), new];
            let _: () = msg_send![&*request, setRecognitionLevel: isize::from(fast)];
            let _: () = msg_send![&*request, setUsesLanguageCorrection: Bool::NO];
            if !fast {
                use_cpu(&request);
            }
            let list: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: &*request];
            ensure!(Instant::now() < deadline, "Expired image.");
            let ok: Bool =
                msg_send![&*handler, performRequests: &*list, error: null_mut::<*mut AnyObject>()];
            ensure!(
                ok.as_bool() && Instant::now() <= deadline,
                "Recognition failed or expired."
            );
            let observations: *mut AnyObject = msg_send![&*request, results];
            ensure!(!observations.is_null(), "Missing recognition results.");
            let count: usize = msg_send![observations, count];
            ensure!(count <= 512, "Too many candidates.");
            if count == 0 && fast {
                return Ok(None);
            }
            let mut labels = Vec::with_capacity(count);
            for i in 0..count {
                let observation: *mut AnyObject = msg_send![observations, objectAtIndex: i];
                let matches: *mut AnyObject = msg_send![observation, topCandidates: 1usize];
                let n: usize = msg_send![matches, count];
                if n != 1 {
                    return Ok(None);
                }
                let candidate: *mut AnyObject = msg_send![matches, objectAtIndex: 0usize];
                let confidence: f32 = msg_send![candidate, confidence];
                if !(0.8..=1.).contains(&confidence) {
                    return Ok(None);
                }
                let label: *mut AnyObject = msg_send![candidate, string];
                let ptr: *const c_char = msg_send![label, UTF8String];
                ensure!(!ptr.is_null(), "Missing label.");
                let text = CStr::from_ptr(ptr).to_str()?.to_owned();
                let Rect(x, y, w, h) = msg_send![observation, boundingBox];
                ensure!(
                    x >= 0.
                        && y >= 0.
                        && w > 0.
                        && h > 0.
                        && x + w <= 1.000001
                        && y + h <= 1.000001,
                    "Invalid text bounds."
                );
                labels.push(Label {
                    text,
                    bounds: [x, (1. - y - h).max(0.), w, h],
                    icon: false,
                });
            }
            Ok(Some(labels))
        })
    }

    #[repr(C)]
    struct Point(f64, f64);
    enum Path {}
    // SAFETY: normalizedPath returns a borrowed CGPathRef.
    unsafe impl objc2::RefEncode for Path {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGPath", &[]));
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPathGetBoundingBox(path: *const Path) -> Rect;
        fn CGPathContainsPoint(
            path: *const Path,
            transform: Raw,
            point: Point,
            even_odd: bool,
        ) -> bool;
    }

    // Test both halves of a closed, unfilled rectangle. A diagonal, curved,
    // broken, filled, or nested symbol must not match this pattern.
    unsafe fn rectangular(contour: *mut AnyObject) -> Option<Rect> {
        // SAFETY: the contour observation remains alive throughout the call.
        let path: *const Path = unsafe { msg_send![contour, normalizedPath] };
        if path.is_null() {
            return None;
        }
        let Rect(x, y, w, h) = unsafe { CGPathGetBoundingBox(path) };
        if !(w > 0. && h > 0. && x > 0. && y > 0. && x + w < 1. && y + h < 1.) {
            return None;
        }
        let inside = |a: f64, b: f64| unsafe {
            CGPathContainsPoint(path, null(), Point(x + a * w, y + b * h), false)
        };
        for i in 0..=8 {
            let t = 0.08 + i as f64 * 0.105;
            if !(inside(t, 0.08)
                && inside(t, 0.92)
                && inside(0.08, t)
                && inside(0.92, t)
                && inside(t, 0.5)
                && inside(0.5, t))
            {
                return None;
            }
        }
        Some(Rect(x, y, w, h))
    }

    // Only requested for a named rectangle tool in an identified toolbar.
    // Emit all matches. The adapter refuses ambiguity and rechecks the same
    // AX radio item, hit test, shape, layout and effect before selection.
    fn rectangles(image: &OwnedImage, deadline: Instant) -> Result<Vec<Label>> {
        ensure!(Instant::now() < deadline, "Expired tool lookup.");
        // SAFETY: the observation and all descendants are borrowed inside this
        // pool. Only copied normalized rectangles leave the worker.
        objc2::rc::autoreleasepool(|_| unsafe {
            let width = CGImageGetWidth(image.0) as f64;
            let height = CGImageGetHeight(image.0) as f64;
            ensure!(width.max(height) <= 2048., "Tool strip too large.");
            let options: Retained<AnyObject> = msg_send![class!(NSDictionary), new];
            let handler: Allocated<AnyObject> = msg_send![class!(VNImageRequestHandler), alloc];
            let handler: Retained<AnyObject> =
                msg_send![handler,initWithCGImage:image.0.cast::<Image>(),options:&*options];
            let request: Retained<AnyObject> = msg_send![class!(VNDetectContoursRequest), new];
            let _: () = msg_send![&*request,setMaximumImageDimension:2048usize];
            let list: Retained<AnyObject> = msg_send![class!(NSArray),arrayWithObject:&*request];
            let ok: Bool =
                msg_send![&*handler,performRequests:&*list,error:null_mut::<*mut AnyObject>()];
            ensure!(
                ok.as_bool() && Instant::now() <= deadline,
                "Tool recognition failed or expired."
            );
            let results: *mut AnyObject = msg_send![&*request, results];
            ensure!(!results.is_null(), "Missing contours.");
            let n: usize = msg_send![results, count];
            ensure!(n == 1, "Missing contours.");
            let observation: *mut AnyObject = msg_send![results,objectAtIndex:0usize];
            let contours: *mut AnyObject = msg_send![observation, topLevelContours];
            let n: usize = msg_send![contours, count];
            ensure!(n <= 128, "Ambiguous toolbar.");
            let mut matches = Vec::new();
            for i in 0..n {
                ensure!(Instant::now() <= deadline, "Tool lookup expired.");
                let outer: *mut AnyObject = msg_send![contours,objectAtIndex:i];
                let children: isize = msg_send![outer, childContourCount];
                if children != 1 {
                    continue;
                }
                let inner: *mut AnyObject =
                    msg_send![outer,childContourAtIndex:0usize,error:null_mut::<*mut AnyObject>()];
                if inner.is_null() {
                    continue;
                }
                let nested: isize = msg_send![inner, childContourCount];
                if nested != 0 {
                    continue;
                }
                let Some(Rect(x, y, w, h)) = rectangular(outer) else {
                    continue;
                };
                let Some(Rect(a, b, c, d)) = rectangular(inner) else {
                    continue;
                };
                let primary = w * width;
                let secondary = h * height;
                let sides = [
                    (a - x) * width,
                    (x + w - a - c) * width,
                    (b - y) * height,
                    (y + h - b - d) * height,
                ];
                if (16.0..=96.).contains(&primary)
                    && (12.0..=80.).contains(&secondary)
                    && (1.15..=2.).contains(&(primary / secondary))
                    && sides
                        .into_iter()
                        .all(|s| (1.0..=8.).contains(&s) && (s - sides[0]).abs() <= 1.5)
                {
                    matches.push(Label {
                        text: "Rectangle".into(),
                        bounds: [x, 1. - y - h, w, h],
                        icon: true,
                    });
                }
            }
            Ok(matches)
        })
    }
}

#[cfg(target_os = "macos")]
#[allow(dead_code)] // Also compiled into the isolated recognition test.
pub(crate) fn prepare(deadline: Instant, check: impl FnMut() -> Result<()>) -> Result<()> {
    mac::prepare(deadline, check)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn prepare(_: Instant, _: impl FnMut() -> Result<()>) -> Result<()> {
    anyhow::bail!("Local recognition requires macOS.")
}

#[cfg(target_os = "macos")]
#[allow(dead_code)] // The native controller borrows CGImage directly.
pub(crate) fn labels(png: &[u8], deadline: Instant) -> Result<Vec<Label>> {
    ensure!(Instant::now() < deadline, "Expired image.");
    ensure!(
        png.len() >= 24
            && png.len() <= 11 * 1024 * 1024
            && png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        "Invalid PNG."
    );
    let dimension = |i| u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as u64;
    ensure!(
        (1..=16_000_000).contains(&(dimension(16) * dimension(20))),
        "Invalid image size."
    );
    let labels = mac::decode(png.to_vec(), deadline, false)?;
    ensure!(
        labels.iter().all(|label| !label.icon),
        "Unexpected browser icon."
    );
    Ok(labels)
}

#[cfg(all(target_os = "macos", test))]
#[allow(dead_code)] // Exercise native icon detection with synthetic PNGs.
pub(crate) fn toolbar_fixture(png: &[u8], deadline: Instant) -> Result<Vec<Label>> {
    mac::decode(png.to_vec(), deadline, true)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn labels(_: &[u8], _: Instant) -> Result<Vec<Label>> {
    anyhow::bail!("Local recognition requires macOS.")
}
