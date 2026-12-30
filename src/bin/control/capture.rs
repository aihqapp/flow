//! ScreenCaptureKit single-window capture. Never fall back to a desktop crop.
use super::{
    Result, Window,
    cf::{Object, Raw},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use block2::RcBlock;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use serde_json::{Value, json};
use std::{
    ptr::null,
    sync::mpsc::{self, Sender},
    time::{Duration, Instant},
};

#[link(name = "ScreenCaptureKit", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGImageGetWidth(image: Raw) -> usize;
    fn CGImageGetHeight(image: Raw) -> usize;
}
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageDestinationCreateWithData(data: Raw, kind: Raw, count: usize, options: Raw) -> Raw;
    fn CGImageDestinationAddImage(dest: Raw, image: Raw, properties: Raw);
    fn CGImageDestinationFinalize(dest: Raw) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreateMutable(alloc: Raw, capacity: isize) -> Raw;
    fn CFDataGetLength(data: Raw) -> isize;
    fn CFDataGetBytePtr(data: Raw) -> *const u8;
}

pub(super) fn allowed() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

// A single-use permission query may run alongside the AX read in the
// same request. Do not persist permission or let a late result authorize
// another request. ScreenCaptureKit itself also requires permission.
pub(super) struct Preflight(mpsc::Receiver<bool>);

impl Preflight {
    #[cfg(feature = "computer-plans")]
    pub(super) fn start() -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("flow-preflight".into())
            .spawn(move || {
                let _ = tx.send(allowed());
            })
            .map_err(|_| "preflight_unavailable")?;
        Ok(Self(rx))
    }

    fn confirmed(self, until: Instant) -> bool {
        self.0
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .unwrap_or(false)
            && Instant::now() < until
    }
}

// CGImage is borrowed only for the duration of Apple's completion handler.
pub(super) unsafe fn png(image: Raw, width: usize, height: usize) -> Result<Value> {
    unsafe {
        if image.is_null() || CGImageGetWidth(image) != width || CGImageGetHeight(image) != height {
            return Err("invalid_image");
        }
        let data = Object::own(CFDataCreateMutable(null(), 0)).ok_or("image_failed")?;
        let dest = Object::own(CGImageDestinationCreateWithData(
            data.raw(),
            Object::string("public.png").raw(),
            1,
            null(),
        ))
        .ok_or("image_failed")?;
        CGImageDestinationAddImage(dest.raw(), image, null());
        if !CGImageDestinationFinalize(dest.raw()) {
            return Err("image_failed");
        }
        let len = CFDataGetLength(data.raw());
        if !(1..=11 * 1024 * 1024).contains(&len) {
            return Err("image_too_large");
        }
        let bytes = std::slice::from_raw_parts(CFDataGetBytePtr(data.raw()), len as usize);
        Ok(json!({"png":STANDARD.encode(bytes),"width":width,"height":height}))
    }
}

#[derive(Clone, Copy)]
struct Selection {
    pid: i32,
    id: u32,
    width: usize,
    height: usize,
    #[cfg(feature = "computer-plans")]
    region: Option<super::Bounds>,
    #[cfg(feature = "computer-plans")]
    native_scale: bool,
}

/// Resolve only the approved window. The shareable-content list never
/// leaves its callback. Retain only the matching SCWindow descriptor.
unsafe fn resolve(content: *mut AnyObject, id: u32, pid: i32) -> Result<Retained<AnyObject>> {
    unsafe {
        if !content.is_null() {
            let windows: *mut AnyObject = msg_send![content, windows];
            let count: usize = msg_send![windows, count];
            for index in 0..count {
                let window: *mut AnyObject = msg_send![windows,objectAtIndex:index];
                let candidate_id: u32 = msg_send![window, windowID];
                if candidate_id != id {
                    continue;
                }
                let owner: *mut AnyObject = msg_send![window, owningApplication];
                if owner.is_null() {
                    break;
                }
                let candidate_pid: i32 = msg_send![owner, processID];
                if candidate_pid != pid {
                    break;
                }
                return Retained::retain(window).ok_or("no_shareable_window");
            }
        }
        Err("no_shareable_window")
    }
}

#[cfg(feature = "computer-plans")]
struct Descriptor(Retained<AnyObject>);

// SAFETY: only the immutable SCWindow returned by resolve() travels from
// the completion queue to the controller. No NSWindow, AX object, capture
// filter or pixels cross this channel. Only the controller uses it later.
#[cfg(feature = "computer-plans")]
unsafe impl Send for Descriptor {}

#[cfg(feature = "computer-plans")]
pub(super) struct Prepared {
    window: Descriptor,
    binding: Binding,
}

#[cfg(feature = "computer-plans")]
#[derive(Clone, Copy, PartialEq)]
struct Binding {
    pid: i32,
    id: u32,
    bounds: super::Bounds,
    display: u32,
    scale: usize,
}

#[cfg(feature = "computer-plans")]
impl Binding {
    fn current(window: &Window) -> Result<Self> {
        let display = single_display(window.bounds)?;
        Ok(Self {
            pid: window.pid,
            id: window.window_id,
            bounds: window.bounds,
            display,
            scale: display_scale(display)?,
        })
    }

    fn validate(self, current: Self) -> Result<()> {
        if self != current {
            return Err("capture_target_changed");
        }
        Ok(())
    }
}

#[cfg(feature = "computer-plans")]
pub(super) fn prepare_labels(
    window: &Window,
    until: std::time::Instant,
) -> Result<Option<Prepared>> {
    use std::time::Instant;
    if !allowed() || !objc2::available!(macos = 14.0) || Instant::now() >= until {
        return Err("capture_unavailable");
    }
    // Resolve the capture address concurrently with synthetic OCR. The
    // descriptor cannot prove ownership, visibility or contents. Only use
    // it within the same continuously observed scope and display mode.
    let (id, pid) = (window.window_id, window.pid);
    let (tx, rx) = mpsc::channel();
    let ready = RcBlock::new(move |content: *mut AnyObject, error: *mut AnyObject| {
        let result = if error.is_null() && Instant::now() < until {
            // SAFETY: the completion handler owns the SCShareableContent.
            unsafe { resolve(content, id, pid) }.map(Descriptor)
        } else {
            Err("capture_unavailable")
        };
        let _ = tx.send(result);
    });
    // SAFETY: the callback captures only owned IDs, deadline and sender.
    unsafe {
        let _: () = msg_send![class!(SCShareableContent),getShareableContentExcludingDesktopWindows:Bool::YES,onScreenWindowsOnly:Bool::YES,completionHandler:&*ready];
    }
    let mut mouse = Some(super::events::prepare_mouse);
    crate::visual::prepare(until, || {
        if let Some(initialize) = mouse.take() {
            initialize().map_err(anyhow::Error::msg)?;
        }
        // Keep delivering invalidation callbacks while the model loads.
        // The caller checks the exact scope and generation again afterward.
        super::observer::drain().map_err(anyhow::Error::msg)
    })
    .map_err(|_| "recognition_unavailable")?;
    let descriptor = rx
        .recv_timeout(until.saturating_duration_since(Instant::now()))
        .map_err(|_| "capture_timeout")??;
    let bounds = window.bounds;
    // A window spanning displays needs a fresh enumeration at each lookup.
    let binding = match Binding::current(window) {
        Ok(binding) => binding,
        Err("incomplete_display") => return Ok(None),
        Err(e) => return Err(e),
    };
    // SAFETY: the descriptor is an SCWindow. Its frame is in Quartz points.
    let frame: super::Bounds = unsafe { msg_send![&*descriptor.0, frame] };
    if frame != bounds {
        return Err("capture_target_changed");
    }
    Ok(Some(Prepared {
        window: descriptor,
        binding,
    }))
}

enum Capture<T> {
    Acquired,
    Processed(T, Instant),
}

enum Image {}
// SAFETY: SCScreenshotOutput.sdrImage returns a borrowed CGImageRef.
unsafe impl objc2::RefEncode for Image {
    const ENCODING_REF: objc2::Encoding =
        objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGImage", &[]));
}
impl Selection {
    // Every call creates a new independent-window filter and configuration.
    // Completion always owns the channel, even if the receiver times out.
    unsafe fn start<T: Send + 'static>(
        self,
        window: Retained<AnyObject>,
        expected_scale: Option<usize>,
        tx: Sender<Result<Capture<T>>>,
        signal: bool,
        process: impl Fn(Raw) -> Result<T> + Copy + Send + Sync + 'static,
    ) {
        unsafe {
            let filter: objc2::rc::Allocated<AnyObject> = msg_send![class!(SCContentFilter), alloc];
            let filter: Retained<AnyObject> =
                msg_send![filter,initWithDesktopIndependentWindow:&*window];
            #[cfg(not(feature = "computer-plans"))]
            let _ = expected_scale;
            let (width, height) = (self.width, self.height);
            #[cfg(feature = "computer-plans")]
            let (width, height) = if self.native_scale {
                let scale: f32 = msg_send![&*filter, pointPixelScale];
                if !matches!(scale, 1.0 | 2.0)
                    || expected_scale.is_some_and(|n| n != scale as usize)
                    || width * height * (scale as usize).pow(2) > 16_777_216
                {
                    let _ = tx.send(Err("unsupported_capture_scale"));
                    return;
                }
                (width * scale as usize, height * scale as usize)
            } else {
                (width, height)
            };
            // Start the age clock before requesting pixels, never at
            // callback arrival, OCR completion or a later hit test.
            let requested = Instant::now();
            let done = move |image: Raw, error: *mut AnyObject| {
                let result = if error.is_null() {
                    if image.is_null()
                        || CGImageGetWidth(image) != width
                        || CGImageGetHeight(image) != height
                    {
                        Err("invalid_image")
                    } else if signal && tx.send(Ok(Capture::Acquired)).is_err() {
                        return;
                    } else {
                        process(image).map(|v| Capture::Processed(v, requested))
                    }
                } else {
                    Err("capture_failed")
                };
                let _ = tx.send(result);
            };
            // Use the direct SDR screenshot path for label crops where
            // available. Canvas comparisons still require BGRA byte order.
            let direct = signal && objc2::available!(macos = 26.0);
            let config: Retained<AnyObject> = if direct {
                msg_send![class!(SCScreenshotConfiguration), new]
            } else {
                msg_send![class!(SCStreamConfiguration), new]
            };
            #[cfg(feature = "computer-plans")]
            if let Some(region) = self.region {
                let _: () = msg_send![&*config,setSourceRect:region];
            }
            let _: () = msg_send![&*config,setShowsCursor:Bool::NO];
            if objc2::available!(macos = 14.2) {
                let _: () = msg_send![&*config,setIncludeChildWindows:Bool::NO];
            }
            if direct {
                let _: () = msg_send![&*config,setWidth:width as isize];
                let _: () = msg_send![&*config,setHeight:height as isize];
                let _: () = msg_send![&*config,setDynamicRange:0isize]; // SDR only
                let _: () = msg_send![&*config,setIgnoreShadows:Bool::YES];
                let screenshot = RcBlock::new(move |out: *mut AnyObject, error: *mut AnyObject| {
                    let image: *const Image = if out.is_null() || !error.is_null() {
                        null()
                    } else {
                        msg_send![out, sdrImage]
                    };
                    done(image.cast(), error);
                });
                let _: () = msg_send![class!(SCScreenshotManager),captureScreenshotWithFilter:&*filter,configuration:&*config,completionHandler:&*screenshot];
            } else {
                let _: () = msg_send![&*config,setWidth:width];
                let _: () = msg_send![&*config,setHeight:height];
                let _: () = msg_send![&*config,setIgnoreShadowsSingleWindow:Bool::YES];
                let image = RcBlock::new(done);
                let _: () = msg_send![class!(SCScreenshotManager),captureImageWithFilter:&*filter,configuration:&*config,completionHandler:&*image];
            }
        }
    }
}

pub(super) fn image(window: &Window) -> Result<Value> {
    let target = Selection {
        pid: window.pid,
        id: window.window_id,
        width: window.bounds.width as usize,
        height: window.bounds.height as usize,
        #[cfg(feature = "computer-plans")]
        region: None,
        #[cfg(feature = "computer-plans")]
        native_scale: false,
    };
    capture(target, Duration::from_secs(3), move |image| {
        // SAFETY: capture only calls us with the callback’s valid CGImage.
        unsafe { png(image, target.width, target.height) }
    })
}

fn capture<T: Send + 'static>(
    target: Selection,
    timeout: Duration,
    process: impl Fn(Raw) -> Result<T> + Copy + Send + Sync + 'static,
) -> Result<T> {
    checked_capture(target, timeout, process, None, None, None).map(|(v, _)| v)
}

fn checked_capture<T: Send + 'static>(
    target: Selection,
    timeout: Duration,
    process: impl Fn(Raw) -> Result<T> + Copy + Send + Sync + 'static,
    after: Option<&dyn Fn() -> Result<()>>,
    address: Option<(Retained<AnyObject>, usize)>,
    preflight: Option<Preflight>,
) -> Result<(T, Instant)> {
    let expires = std::time::Instant::now() + timeout;
    if !preflight.map_or_else(allowed, |p| p.confirmed(expires)) {
        return Err("screen_capture_denied");
    }
    if !objc2::available!(macos = 14.0) {
        return Err("unsupported_platform");
    }
    if target.width.saturating_mul(target.height) > 16_777_216 {
        return Err("image_too_large");
    }
    let (tx, rx) = mpsc::channel();
    let signal = after.is_some();
    if let Some((window, scale)) = address {
        if std::time::Instant::now() >= expires {
            return Err("capture_timeout");
        }
        // SAFETY: the approved descriptor is an SCWindow and the caller
        // just verified live scope, visibility, display and the crop.
        unsafe { target.start(window, Some(scale), tx, signal, process) };
        return finish_capture(&rx, expires, after);
    }
    let ready = RcBlock::new(move |content: *mut AnyObject, error: *mut AnyObject| {
        if std::time::Instant::now() >= expires {
            let _ = tx.send(Err("capture_timeout"));
        } else if error.is_null() {
            // SAFETY: the shareable-content list is valid during the block.
            unsafe {
                match resolve(content, target.id, target.pid) {
                    Ok(window) => target.start(window, None, tx.clone(), signal, process),
                    Err(e) => {
                        let _ = tx.send(Err(e));
                    }
                }
            }
        } else {
            let _ = tx.send(Err("capture_failed"));
        }
    });
    unsafe {
        let _: () = msg_send![class!(SCShareableContent),getShareableContentExcludingDesktopWindows:Bool::YES,onScreenWindowsOnly:Bool::YES,completionHandler:&*ready];
    }
    finish_capture(&rx, expires, after)
}

// The caller owns the AX objects. It can validate them on its original
// thread once the image exists, while Vision works on the borrowed crop.
// Both must finish within the same deadline, in either completion order.
fn finish_capture<T>(
    rx: &mpsc::Receiver<Result<Capture<T>>>,
    expires: std::time::Instant,
    after: Option<&dyn Fn() -> Result<()>>,
) -> Result<(T, Instant)> {
    let next = || {
        rx.recv_timeout(expires.saturating_duration_since(std::time::Instant::now()))
            .map_err(|_| "capture_timeout")?
    };
    if let Some(check) = after {
        if !matches!(next()?, Capture::Acquired) || std::time::Instant::now() >= expires {
            return Err("capture_unconfirmed");
        }
        check()?;
    }
    match next()? {
        Capture::Processed(v, requested) if Instant::now() < expires => Ok((v, requested)),
        _ => Err("capture_timeout"),
    }
}

#[cfg(feature = "computer-plans")]
// SAFETY: the four doubles have CGPoint then CGSize layout on 64-bit macOS.
unsafe impl objc2::Encode for super::Bounds {
    const ENCODING: objc2::Encoding = objc2::Encoding::Struct(
        "CGRect",
        &[
            objc2::Encoding::Struct(
                "CGPoint",
                &[objc2::Encoding::Double, objc2::Encoding::Double],
            ),
            objc2::Encoding::Struct(
                "CGSize",
                &[objc2::Encoding::Double, objc2::Encoding::Double],
            ),
        ],
    );
}

#[cfg(feature = "computer-plans")]
fn single_display(region: super::Bounds) -> Result<u32> {
    use super::Bounds;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetDisplaysWithRect(b: Bounds, max: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> Bounds;
    }
    let mut displays = [0; 2];
    let mut count = 0;
    // SAFETY: room for two display IDs and a writable result count.
    if unsafe {
        CGGetDisplaysWithRect(region, 2, displays.as_mut_ptr(), &mut count) != 0
            || count != 1
            || !CGDisplayBounds(displays[0]).contains(region)
    } {
        return Err("incomplete_display");
    }
    Ok(displays[0])
}

#[cfg(feature = "computer-plans")]
fn display_scale(display: u32) -> Result<usize> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCopyDisplayMode(display: u32) -> Raw;
        fn CGDisplayModeGetPixelWidth(mode: Raw) -> usize;
        fn CGDisplayModeGetWidth(mode: Raw) -> usize;
    }
    // SAFETY: Copy returns a retained CGDisplayMode. All getters borrow it.
    let (pixels, points) = unsafe {
        let mode = Object::own(CGDisplayCopyDisplayMode(display)).ok_or("unknown_display")?;
        (
            CGDisplayModeGetPixelWidth(mode.raw()),
            CGDisplayModeGetWidth(mode.raw()),
        )
    };
    if points == 0 || !matches!(pixels / points, 1 | 2) || !pixels.is_multiple_of(points) {
        return Err("unsupported_capture_scale");
    }
    Ok(pixels / points)
}

#[cfg(feature = "computer-plans")]
pub(super) fn labels(
    window: &Window,
    mut region: super::Bounds,
    deadline: std::time::Instant,
    allow_rectangle_icon: bool,
    prepared: Option<&Prepared>,
    preflight: Option<Preflight>,
    after: impl Fn() -> Result<()>,
) -> Result<(Vec<crate::visual::Label>, Instant)> {
    if !window.bounds.contains(region) || region.width < 2. || region.height < 2. {
        return Err("bad_crop");
    }
    let screen_region = region;
    let display = single_display(region)?;
    let address = prepared
        .map(|p| {
            p.binding.validate(Binding::current(window)?)?;
            Ok::<_, &'static str>((p.window.0.clone(), p.binding.scale))
        })
        .transpose()?;
    region.x -= window.bounds.x;
    region.y -= window.bounds.y;
    let target = Selection {
        pid: window.pid,
        id: window.window_id,
        width: region.width.ceil() as usize,
        height: region.height.ceil() as usize,
        region: Some(region),
        native_scale: true,
    };
    let timeout = deadline
        .checked_duration_since(std::time::Instant::now())
        .ok_or("expired")?;
    checked_capture(
        target,
        timeout,
        move |image| {
            // SAFETY: process never escapes the completion handler’s borrow.
            unsafe { crate::visual::recognize(image, deadline, allow_rectangle_icon) }
                .map_err(|_| "recognition_failed")
        },
        Some(&|| {
            after()?;
            if !allowed() {
                return Err("screen_capture_denied");
            }
            if single_display(screen_region)? != display {
                return Err("capture_target_changed");
            }
            if let Some(p) = prepared {
                p.binding.validate(Binding::current(window)?)?;
            }
            Ok(())
        }),
        address,
        preflight,
    )
}

#[cfg(feature = "computer-plans")]
pub(super) fn canvas(
    window: &Window,
    mut region: super::Bounds,
    deadline: std::time::Instant,
    previous: Option<super::drawing::Sample>,
    sent: bool,
) -> Result<super::drawing::Sample> {
    use std::time::Instant;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGImageGetBitmapInfo(image: Raw) -> u32;
        fn CGImageGetBytesPerRow(image: Raw) -> usize;
        fn CGImageGetBitsPerPixel(image: Raw) -> usize;
        fn CGImageGetBitsPerComponent(image: Raw) -> usize;
        fn CGImageGetDataProvider(image: Raw) -> Raw;
        fn CGDataProviderCopyData(provider: Raw) -> Raw;
    }
    if !window.bounds.contains(region) {
        return Err("incomplete_display");
    }
    single_display(region)?;
    region.x -= window.bounds.x;
    region.y -= window.bounds.y;
    let target = Selection {
        pid: window.pid,
        id: window.window_id,
        width: region.width as usize,
        height: region.height as usize,
        region: Some(region),
        native_scale: true,
    };
    let timeout = deadline
        .checked_duration_since(Instant::now())
        .ok_or("expired")?;
    capture(target, timeout, move |image| {
        // SAFETY: the callback borrows a non-null CGImage. Retain the
        // copied provider data only for this bounded in-memory comparison.
        unsafe {
            let w = CGImageGetWidth(image);
            let h = CGImageGetHeight(image);
            let stride = CGImageGetBytesPerRow(image);
            let size = stride.checked_mul(h).ok_or("oversized_buffer")?;
            let provider = CGImageGetDataProvider(image);
            if provider.is_null()
                || CGImageGetBitsPerPixel(image) != 32
                || CGImageGetBitsPerComponent(image) != 8
                || CGImageGetBitmapInfo(image) != 0x2002
                || stride < w * 4
                || size > 64 * 1024 * 1024
                || Instant::now() >= deadline
            {
                return Err("unsupported_pixel_format");
            }
            let data = Object::own(CGDataProviderCopyData(provider)).ok_or("no_pixels")?;
            let ptr = CFDataGetBytePtr(data.raw());
            if ptr.is_null() || CFDataGetLength(data.raw()) != size as isize {
                return Err("invalid_pixels");
            }
            let bytes = std::slice::from_raw_parts(ptr, size);
            super::drawing::sample(
                bytes,
                stride,
                [w, h],
                [target.width, target.height],
                previous,
                sent,
                deadline,
            )
        }
    })
}

#[cfg(all(test, feature = "computer-plans"))]
mod tests {
    use super::*;
    use std::{cell::Cell, time::Instant};

    #[test]
    fn a16_preflight_is_one_shot_and_a_late_grant_is_unusable() {
        let until = Instant::now() + Duration::from_secs(1);
        for granted in [false, true] {
            let (tx, rx) = mpsc::channel();
            tx.send(granted).unwrap();
            assert_eq!(Preflight(rx).confirmed(until), granted);
            assert!(tx.send(true).is_err());
        }
        let (tx, rx) = mpsc::channel();
        tx.send(true).unwrap();
        assert!(!Preflight(rx).confirmed(Instant::now()));
        let (tx, rx) = mpsc::channel();
        drop(tx);
        assert!(!Preflight(rx).confirmed(until));
    }

    #[test]
    fn a16_a19_prepared_window_requires_the_same_owner_frame_display_and_scale() {
        let expected = Binding {
            pid: 100,
            id: 123,
            bounds: super::super::Bounds {
                x: -150.,
                y: 50.,
                width: 100.,
                height: 40.,
            },
            display: 3,
            scale: 2,
        };
        assert!(expected.validate(expected).is_ok());
        let mut moved = expected;
        moved.bounds.x += 1.;
        let mut resized = expected;
        resized.bounds.height += 1.;
        for changed in [
            Binding {
                pid: 99,
                ..expected
            },
            Binding {
                id: 101,
                ..expected
            },
            moved,
            resized,
            Binding {
                display: 4,
                ..expected
            },
            Binding {
                scale: 1,
                ..expected
            },
        ] {
            assert_eq!(expected.validate(changed), Err("capture_target_changed"));
        }
    }

    #[test]
    fn a16_a19_a21_capture_and_post_capture_checks_share_one_deadline() {
        let requested = Instant::now();
        let expires = requested + Duration::from_secs(1);
        let (tx, rx) = mpsc::channel();
        let count = Cell::new(0);
        let check = || {
            count.set(count.get() + 1);
            Ok(())
        };
        tx.send(Ok(Capture::Processed(1, requested))).unwrap();
        assert_eq!(
            finish_capture(&rx, expires, Some(&check)),
            Err("capture_unconfirmed")
        );
        assert_eq!(count.get(), 0);
        for valid in [false, true] {
            let (tx, rx) = mpsc::channel();
            tx.send(Ok(Capture::Acquired)).unwrap();
            tx.send(Ok(Capture::Processed(1, requested))).unwrap();
            let result = finish_capture(
                &rx,
                expires,
                Some(&|| if valid { check() } else { Err("changed") }),
            );
            assert_eq!(
                result,
                if valid {
                    Ok((1, requested))
                } else {
                    Err("changed")
                }
            );
        }
        tx.send(Ok(Capture::Acquired)).unwrap();
        tx.send(Ok(Capture::Processed(1, requested))).unwrap();
        assert!(finish_capture(&rx, Instant::now(), Some(&check)).is_err());
        assert_eq!(count.get(), 1);
    }
}
