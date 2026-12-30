//! Full, consented bitmap evidence. Compare every rendered pixel in the
//! browser's exact viewport clip with the live backing store. Never share
//! pixels or retain screenshots in the planning observation.
use super::*;

impl Planned {
    pub(super) fn read_bitmap(
        &mut self,
        frame: &mut Frame,
        dom: &Value,
        end: Instant,
    ) -> Result<()> {
        let canvas = frame.canvas.as_ref().context("No bitmap evidence.")?;
        let [x, y, w, h] = canvas.bounds;
        let row = frame
            .controls
            .iter()
            .position(|c| {
                c.role == "canvas" && c.effect == Effect::Draw && c.bounds == Some(canvas.bounds)
            })
            .context("Unbound bitmap.")?;
        let view = &dom["projection"];
        ensure!(
            x >= 0
                && y >= 0
                && (82..=4096).contains(&w)
                && (82..=4096).contains(&h)
                && w * h <= 1_048_576
                && view[5] == 1
                && view[2]
                    .as_i64()
                    .is_some_and(|n| i64::from(x) + i64::from(w) <= n)
                && view[3]
                    .as_i64()
                    .is_some_and(|n| i64::from(y) + i64::from(h) <= n)
                && canvas.bitmap
                && !canvas.complete
                && canvas.objects.is_empty()
                && dom["truncated"] == false,
            "Cannot inspect the full bitmap."
        );
        let offset = |index: usize, value: i32| -> Result<i64> {
            view[index]
                .as_i64()
                .filter(|n| *n >= 0)
                .and_then(|n| n.checked_add(i64::from(value)))
                .context("Invalid bitmap origin.")
        };
        let (left, top) = (offset(0, x)?, offset(1, y)?);
        self.browser.pipe.lifecycle.deadline(end)?;
        let at = Instant::now();
        let (before, inspection) = self.inspect(None, Some("capture"))?;
        ensure!(
            before == *frame && inspection == *dom,
            "Bitmap changed before capture."
        );
        let capture = self.browser.call(
            "Page.captureScreenshot",
            json!({
                "format":"png","fromSurface":true,"captureBeyondViewport":false,
                "clip":{"x":left,"y":top,"width":w,"height":h,"scale":1}
            }),
        )?;
        let (after, mut proof) = self.inspect(None, Some("verify"))?;
        let mask = proof
            .as_object_mut()
            .and_then(|obj| obj.remove("bitmapMask"))
            .context("Missing bitmap proof.")?;
        ensure!(
            after == before && proof == inspection,
            "Bitmap changed during capture."
        );
        let image = field(&capture, "data")?;
        ensure!(image.len() <= 14 * 1024 * 1024, "Oversized bitmap capture.");
        let png = STANDARD.decode(image)?;
        let bits = STANDARD.decode(mask.as_str().context("Invalid bitmap mask.")?)?;
        let pixels = match_scene(&png, &bits, w as usize, h as usize)?;
        ensure!(Instant::now() <= end, "Bitmap inspection expired.");
        let canvas = frame.canvas.as_mut().context("Missing bitmap.")?;
        canvas.pixels = Some(pixels);
        canvas.complete = true;
        frame.controls[row].visual = true;
        self.vision_time = Some(at);
        Ok(())
    }
}

fn match_scene(png: &[u8], bits: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    ensure!(
        (82..=4096).contains(&w)
            && (82..=4096).contains(&h)
            && w * h <= 1_048_576
            && bits.len() == (w * h).div_ceil(8)
            && png.len() <= 11 * 1024 * 1024,
        "Invalid bitmap evidence."
    );
    validate_crop(png, w as i32, h as i32)?;
    let width = u32::from_be_bytes(png[16..20].try_into()?) as usize;
    let height = u32::from_be_bytes(png[20..24].try_into()?) as usize;
    let scale = width / w;
    ensure!(
        matches!(scale, 1 | 2) && width == scale * w && height == scale * h,
        "Unsupported bitmap scale."
    );
    let rgba = decode(png, width, height)?;
    compare(&rgba, bits, w, h, scale)
}

fn compare(rgba: &[u8], bits: &[u8], w: usize, h: usize, scale: usize) -> Result<Vec<u8>> {
    ensure!(
        rgba.len() == w * h * scale * scale * 4 && bits.len() == (w * h).div_ceil(8),
        "Incomplete bitmap."
    );
    let mut pixels = Vec::with_capacity(w * h);
    for k in 0..w * h {
        let v = if bits[k / 8] & (1 << (k % 8)) == 0 {
            255
        } else {
            0
        };
        let base = (k / w * scale * w + k % w) * scale;
        for j in 0..scale {
            for i in 0..scale {
                let pos = (base + j * w * scale + i) * 4;
                ensure!(
                    rgba[pos..pos + 4] == [v, v, v, 255],
                    "Rendered bitmap disagrees with document."
                );
            }
        }
        pixels.push(v);
    }
    Ok(pixels)
}

#[cfg(not(target_os = "macos"))]
fn decode(_: &[u8], _: usize, _: usize) -> Result<Vec<u8>> {
    bail!("Bitmap capture unavailable on this platform.")
}

#[cfg(target_os = "macos")]
fn decode(png: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    use std::{ffi::c_void, ptr::null};
    type Raw = *const c_void;
    #[repr(C)]
    struct Rect(f64, f64, f64, f64);
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(allocator: Raw, bytes: *const u8, count: isize) -> Raw;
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
        fn CGColorSpaceCreateDeviceRGB() -> Raw;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits: usize,
            stride: usize,
            space: Raw,
            info: u32,
        ) -> Raw;
        fn CGContextDrawImage(ctx: Raw, bounds: Rect, image: Raw);
    }
    struct Owned(Raw);
    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: each object owns a non-null Create reference.
            unsafe { CFRelease(self.0) }
        }
    }
    let own = |raw: Raw| -> Result<Owned> {
        ensure!(!raw.is_null(), "Bitmap decoding failed.");
        Ok(Owned(raw))
    };
    let mut rgba = vec![0; w * h * 4];
    // SAFETY: the PNG header and dimensions were bounded before decoding.
    // All Create results are checked before use. The RGBA buffer outlives
    // the borrowed CGContext with a matching stride and premultiplied alpha.
    unsafe {
        let data = own(CFDataCreate(null(), png.as_ptr(), png.len() as isize))?;
        let source = own(CGImageSourceCreateWithData(data.0, null()))?;
        let image = own(CGImageSourceCreateImageAtIndex(source.0, 0, null()))?;
        ensure!(
            CGImageGetWidth(image.0) == w && CGImageGetHeight(image.0) == h,
            "Unexpected decoded size."
        );
        let space = own(CGColorSpaceCreateDeviceRGB())?;
        let ctx = own(CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            space.0,
            1,
        ))?;
        CGContextDrawImage(ctx.0, Rect(0., 0., w as f64, h as f64), image.0);
    }
    Ok(rgba)
}
