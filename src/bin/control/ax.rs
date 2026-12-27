use super::{
    Bounds, Result,
    cf::{Kind, Object, Raw, kCFBooleanTrue},
};
use std::ptr::null;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> Raw;
    fn AXUIElementGetPid(element: Raw, pid: *mut i32) -> i32;
    fn AXUIElementGetTypeID() -> Kind;
    fn AXUIElementSetMessagingTimeout(element: Raw, timeout: f32) -> i32;
    fn AXUIElementCopyElementAtPosition(element: Raw, x: f32, y: f32, out: *mut Raw) -> i32;
    fn AXUIElementCopyAttributeValue(element: Raw, name: Raw, out: *mut Raw) -> i32;
    fn AXUIElementSetAttributeValue(element: Raw, name: Raw, value: Raw) -> i32;
    fn AXUIElementPerformAction(element: Raw, action: Raw) -> i32;
    fn AXValueGetTypeID() -> Kind;
    fn AXValueGetValue(value: Raw, kind: u32, out: *mut [f64; 2]) -> bool;
}

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

#[derive(Clone, PartialEq)]
pub struct Element(Object);

impl Element {
    pub fn app(pid: i32) -> Result<Self> {
        unsafe {
            let app = Object::own(AXUIElementCreateApplication(pid)).ok_or("app_unavailable")?;
            AXUIElementSetMessagingTimeout(app.raw(), 0.5);
            Ok(Self(app))
        }
    }

    fn checked(object: Object) -> Result<Self> {
        if object.is(unsafe { AXUIElementGetTypeID() }) {
            Ok(Self(object))
        } else {
            Err("invalid_element")
        }
    }

    pub fn check_pid(&self, pid: i32) -> Result<()> {
        let mut actual = 0;
        if unsafe { AXUIElementGetPid(self.0.raw(), &mut actual) } != 0 || actual != pid {
            Err("target_changed")
        } else {
            Ok(())
        }
    }

    fn read(&self, key: &str) -> Result<Option<Object>> {
        let mut out = null();
        unsafe {
            match AXUIElementCopyAttributeValue(self.0.raw(), Object::string(key).raw(), &mut out) {
                0 => Object::own(out).map(Some).ok_or("invalid_attribute"),
                // Unsupported attribute, or a supported attribute with no value.
                -25205 | -25212 => Ok(None),
                _ => Err("ax_read_failed"),
            }
        }
    }

    fn attr(&self, key: &str) -> Option<Object> {
        self.read(key).ok().flatten()
    }

    pub fn hit(&self, x: f64, y: f64) -> Result<Self> {
        let mut out = null();
        unsafe {
            if AXUIElementCopyElementAtPosition(self.0.raw(), x as f32, y as f32, &mut out) != 0 {
                return Err("no_hit");
            }
            Self::checked(Object::own(out).ok_or("no_hit")?)
        }
    }

    pub fn element(&self, key: &str) -> Option<Self> {
        Self::checked(self.attr(key)?).ok()
    }
    pub fn elements(&self, key: &str, limit: usize) -> Result<Vec<Self>> {
        let Some(array) = self.read(key)? else {
            return Ok(Vec::new());
        };
        array
            .entries()
            .ok_or("invalid_array")?
            .take(limit)
            .map(Self::checked)
            .collect()
    }
    pub fn title(&self) -> Result<String> {
        match self.read("AXTitle")? {
            Some(title) => title.text().ok_or("invalid_title"),
            None => Ok(String::new()),
        }
    }

    // Numeric values are valid AX attributes. An unreadable or oversized
    // string, however, cannot be screened for sensitive content in a capture.
    pub fn outline_text(&self, key: &str) -> Result<String> {
        match self.read(key)? {
            Some(value) if value.is_string() => value.text().ok_or("incomplete_text"),
            _ => Ok(String::new()),
        }
    }

    pub fn text(&self, key: &str) -> String {
        self.attr(key).and_then(|v| v.text()).unwrap_or_default()
    }
    pub fn flag(&self, key: &str) -> bool {
        self.attr(key).is_some_and(|v| v.yes())
    }

    fn pair(&self, key: &str, kind: u32) -> Option<[f64; 2]> {
        let v = self.attr(key)?;
        let mut pair = [0.; 2];
        unsafe {
            (v.is(AXValueGetTypeID()) && AXValueGetValue(v.raw(), kind, &mut pair)).then_some(pair)
        }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        // kAXValueCGPointType and kAXValueCGSizeType
        let [x, y] = self.pair("AXPosition", 1)?;
        let [width, height] = self.pair("AXSize", 2)?;
        Some(Bounds {
            x,
            y,
            width,
            height,
        })
    }

    pub fn identity(&self) -> Result<(String, String, bool)> {
        let role = self
            .read("AXRole")?
            .and_then(|o| o.text())
            .ok_or("invalid_role")?;
        let subrole = match self.read("AXSubrole")? {
            Some(value) => value.text().ok_or("invalid_subrole")?,
            None => String::new(),
        };
        let protected = self.read("AXProtectedContent")?.is_some_and(|o| o.yes());
        let secure = protected
            || [&role, &subrole]
                .iter()
                .any(|s| s.contains("Secure") || s.contains("Password"));
        Ok((role, subrole, secure))
    }

    pub fn perform(&self, action: &str) -> Result<()> {
        let status =
            unsafe { AXUIElementPerformAction(self.0.raw(), Object::string(action).raw()) };
        if status == 0 {
            Ok(())
        } else {
            Err("dispatch_failed")
        }
    }

    pub fn activate(&self) -> Result<()> {
        let status = unsafe {
            AXUIElementSetAttributeValue(
                self.0.raw(),
                Object::string("AXFrontmost").raw(),
                kCFBooleanTrue,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err("activation_failed")
        }
    }

    pub fn set_text(&self, attribute: &str, text: &str) -> Result<()> {
        let status = unsafe {
            AXUIElementSetAttributeValue(
                self.0.raw(),
                Object::string(attribute).raw(),
                Object::string(text).raw(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err("value_rejected")
        }
    }
}
