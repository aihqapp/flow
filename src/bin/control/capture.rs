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
    time::Duration,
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

// CGImage is borrowed only for the duration of Apple's completion handler.
unsafe fn png(image: Raw, width: usize, height: usize) -> Result<Value> {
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
}

impl Selection {
    // Only called with SCShareableContent in its completion block. Both blocks
    // own all captures, including the channel, even if the receiver times out.
    unsafe fn start(self, content: *mut AnyObject, tx: Sender<Result<Value>>) {
        unsafe {
            if !content.is_null() {
                let windows: *mut AnyObject = msg_send![content, windows];
                let count: usize = msg_send![windows, count];
                for index in 0..count {
                    let window: *mut AnyObject = msg_send![windows,objectAtIndex:index];
                    let id: u32 = msg_send![window, windowID];
                    if id != self.id {
                        continue;
                    }
                    let owner: *mut AnyObject = msg_send![window, owningApplication];
                    if owner.is_null() {
                        break;
                    }
                    let pid: i32 = msg_send![owner, processID];
                    if pid != self.pid {
                        break;
                    }
                    let filter: objc2::rc::Allocated<AnyObject> =
                        msg_send![class!(SCContentFilter), alloc];
                    let filter: Retained<AnyObject> =
                        msg_send![filter,initWithDesktopIndependentWindow:window];
                    let config: Retained<AnyObject> = msg_send![class!(SCStreamConfiguration), new];
                    let _: () = msg_send![&*config,setWidth:self.width];
                    let _: () = msg_send![&*config,setHeight:self.height];
                    let _: () = msg_send![&*config,setShowsCursor:Bool::NO];
                    let _: () = msg_send![&*config,setIgnoreShadowsSingleWindow:Bool::YES];
                    let done = RcBlock::new(move |image: Raw, error: *mut AnyObject| {
                        let result = if error.is_null() {
                            png(image, self.width, self.height)
                        } else {
                            Err("capture_failed")
                        };
                        let _ = tx.send(result);
                    });
                    let _: () = msg_send![class!(SCScreenshotManager),captureImageWithFilter:&*filter,configuration:&*config,completionHandler:&*done];
                    return;
                }
            }
            let _ = tx.send(Err("no_shareable_window"));
        }
    }
}

pub(super) fn image(window: &Window) -> Result<Value> {
    if !allowed() {
        return Err("screen_capture_denied");
    }
    if !objc2::available!(macos = 14.0) {
        return Err("unsupported_platform");
    }
    let target = Selection {
        pid: window.pid,
        id: window.window_id,
        width: window.bounds.width as usize,
        height: window.bounds.height as usize,
    };
    if target.width.saturating_mul(target.height) > 16_777_216 {
        return Err("image_too_large");
    }
    let (tx, rx) = mpsc::channel();
    let ready = RcBlock::new(move |content: *mut AnyObject, error: *mut AnyObject| {
        if error.is_null() {
            unsafe { target.start(content, tx.clone()) }
        } else {
            let _ = tx.send(Err("capture_failed"));
        }
    });
    unsafe {
        let _: () = msg_send![class!(SCShareableContent),getShareableContentExcludingDesktopWindows:Bool::YES,onScreenWindowsOnly:Bool::YES,completionHandler:&*ready];
    }
    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "capture_timeout")?
}
