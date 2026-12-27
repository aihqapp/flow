//! Sample only aggregate HID counts between approval and dispatch. No event
//! tap, key contents, cursor coordinates or persistent monitoring.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct InputStamp([u32; 9]);

impl InputStamp {
    pub(crate) fn now() -> Self {
        #[cfg(target_os = "macos")]
        {
            #[link(name = "CoreGraphics", kind = "framework")]
            unsafe extern "C" {
                fn CGEventSourceCounterForEventType(state: i32, event: u32) -> u32;
            }
            // Mouse down, move, drag, key down, scrolling and other buttons.
            // Exclude key and button releases from the approval gesture.
            Self([1, 3, 5, 6, 7, 10, 22, 25, 27].map(|kind| {
                // SAFETY: the HID state table and the event types are public
                // CoreGraphics integer constants. No pointers are involved.
                unsafe { CGEventSourceCounterForEventType(1, kind) }
            }))
        }
        #[cfg(not(target_os = "macos"))]
        Self([0; 9])
    }

    pub(crate) fn check(self) -> Result<(), &'static str> {
        if self.0 == Self::now().0 {
            Ok(())
        } else {
            Err("manual_takeover")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn intervening_hardware_input_invalidates_dispatch() {
        let mut stamp = InputStamp::now();
        stamp.0[0] = stamp.0[0].wrapping_sub(1);
        assert_eq!(stamp.check(), Err("manual_takeover"));
    }
}
