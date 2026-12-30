#[cfg(feature = "computer-plans")]
mod batch;
use super::{
    Bounds, Result,
    cf::{Kind, Object, Raw, kCFBooleanTrue},
};
use std::{ffi::c_void, ptr::null};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> Raw;
    #[cfg(feature = "computer-plans")]
    fn AXUIElementCreateSystemWide() -> Raw;
    fn AXUIElementGetPid(element: Raw, pid: *mut i32) -> i32;
    fn AXUIElementGetTypeID() -> Kind;
    fn AXUIElementSetMessagingTimeout(element: Raw, timeout: f32) -> i32;
    fn AXUIElementCopyElementAtPosition(element: Raw, x: f32, y: f32, out: *mut Raw) -> i32;
    #[cfg(feature = "computer-plans")]
    fn AXUIElementCopyActionNames(element: Raw, out: *mut Raw) -> i32;
    fn AXUIElementCopyAttributeValue(element: Raw, name: Raw, out: *mut Raw) -> i32;
    fn AXUIElementSetAttributeValue(element: Raw, name: Raw, value: Raw) -> i32;
    #[cfg(feature = "computer-plans")]
    fn AXUIElementIsAttributeSettable(element: Raw, name: Raw, settable: *mut u8) -> i32;
    #[cfg(feature = "computer-plans")]
    fn AXValueCreate(kind: u32, value: *const c_void) -> Raw;
    fn AXUIElementPerformAction(element: Raw, action: Raw) -> i32;
    fn AXValueGetTypeID() -> Kind;
    fn AXValueGetValue(value: Raw, kind: u32, out: *mut c_void) -> bool;
}

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

#[derive(Clone, PartialEq)]
pub struct Element(Object);

fn attribute_error(key: &str, code: i32) -> Result<Option<Object>> {
    match code {
        // Unsupported attribute, or a supported attribute with no value.
        -25205 | -25212 => Ok(None),
        -25200 if key == "AXDescription" => Err("unknown_description"),
        -25200 if key == "AXSubrole" => Err("unknown_subrole"),
        _ => Err("ax_read_failed"),
    }
}

fn protected_content(value: Option<Object>) -> Result<bool> {
    // Unsupported and absent are normal. A present value must be a
    // CFBoolean before the outline can request labels, values or children.
    match value {
        None => Ok(false),
        Some(flag) => flag.boolean().ok_or("invalid_protected_content"),
    }
}

pub(super) struct Observation<'a> {
    pub(super) element: &'a Element,
    #[cfg(feature = "computer-plans")]
    fields: Vec<batch::Field>,
}

impl<'a> Observation<'a> {
    pub(super) fn new(element: &'a Element) -> Self {
        Self {
            element,
            #[cfg(feature = "computer-plans")]
            fields: Vec::new(),
        }
    }

    fn read(&self, key: &str) -> Result<Option<Object>> {
        #[cfg(feature = "computer-plans")]
        if let Some((_, value)) = self.fields.iter().find(|(name, _)| *name == key) {
            return value.clone();
        }
        self.element.read(key)
    }

    fn attr(&self, key: &str) -> Option<Object> {
        self.read(key).ok().flatten()
    }

    pub fn elements(&self, key: &str, limit: usize) -> Result<Vec<Element>> {
        let Some(array) = self.read(key)? else {
            return Ok(Vec::new());
        };
        array
            .entries()
            .ok_or("invalid_array")?
            .take(limit)
            .map(Element::checked)
            .collect()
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
            (v.is(AXValueGetTypeID()) && AXValueGetValue(v.raw(), kind, (&raw mut pair).cast()))
                .then_some(pair)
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
        let subrole = match self.read("AXSubrole") {
            Ok(Some(value)) => value.text().ok_or("invalid_subrole")?,
            Ok(None) => String::new(),
            // Toolbar buttons can return kAXErrorFailure even when they
            // advertise AXSubrole. Never infer a pressable button from it.
            #[cfg(feature = "computer-plans")]
            Err("unknown_subrole") if role == "AXButton" => "UnresolvedButton".into(),
            // A structural group may also advertise AXSubrole but fail
            // to return it. Retain parent identity only, with no input
            // capability. Protected-content checks still run below.
            #[cfg(feature = "computer-plans")]
            Err("unknown_subrole") if role == "AXGroup" => "UnresolvedGroup".into(),
            Err(error) => return Err(error),
        };
        let protected = protected_content(self.read("AXProtectedContent")?)?;
        let secure = protected
            || [&role, &subrole]
                .iter()
                .any(|s| s.contains("Secure") || s.contains("Password"));
        Ok((role, subrole, secure))
    }
}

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

    pub(super) fn owner_pid(&self) -> Result<i32> {
        let mut actual = 0;
        if unsafe { AXUIElementGetPid(self.0.raw(), &mut actual) } != 0 || actual <= 0 {
            Err("target_changed")
        } else {
            Ok(actual)
        }
    }

    pub fn check_pid(&self, pid: i32) -> Result<()> {
        if self.owner_pid()? != pid {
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
                code => attribute_error(key, code),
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
    #[cfg(feature = "computer-plans")]
    pub(super) fn title_element(&self, pid: i32) -> Result<Option<Self>> {
        let Some(value) = self.read("AXTitleUIElement")? else {
            return Ok(None);
        };
        let element = Self::checked(value)?;
        element.check_pid(pid)?;
        Ok(Some(element))
    }
    pub fn elements(&self, key: &str, limit: usize) -> Result<Vec<Self>> {
        Observation::new(self).elements(key, limit)
    }
    pub fn title(&self) -> Result<String> {
        match self.read("AXTitle")? {
            Some(title) => title.text().ok_or("invalid_title"),
            None => Ok(String::new()),
        }
    }

    #[cfg(feature = "computer-plans")]
    pub fn outline_text(&self, key: &str) -> Result<String> {
        Observation::new(self).outline_text(key)
    }
    pub fn text(&self, key: &str) -> String {
        Observation::new(self).text(key)
    }
    pub fn flag(&self, key: &str) -> bool {
        Observation::new(self).flag(key)
    }
    pub fn bounds(&self) -> Option<Bounds> {
        Observation::new(self).bounds()
    }
    pub fn identity(&self) -> Result<(String, String, bool)> {
        Observation::new(self).identity()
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

#[cfg(feature = "computer-plans")]
impl Element {
    pub(super) fn raw(&self) -> Raw {
        self.0.raw()
    }

    fn settable(&self, name: &str) -> bool {
        let key = Object::string(name);
        let mut settable = 0;
        // SAFETY: both AX and CF objects are retained for the call and
        // the out parameter is a writable CoreFoundation Boolean.
        let error = unsafe { AXUIElementIsAttributeSettable(self.raw(), key.raw(), &mut settable) };
        error == 0 && settable == 1
    }

    pub(super) fn resizable_window(&self) -> bool {
        self.numeric_state("AXModal") == Ok(Some(0))
            && matches!(self.numeric_state("AXFullScreen"), Ok(None | Some(0)))
            && self.settable("AXPosition")
            && self.settable("AXSize")
    }

    pub(super) fn set_window_geometry(&self, frame: Bounds, moving: bool) -> Result<()> {
        let (key, kind, pair) = if moving {
            ("AXPosition", 1, [frame.x, frame.y])
        } else {
            ("AXSize", 2, [frame.width, frame.height])
        };
        // SAFETY: CGPoint and CGSize are each two consecutive CGFloat
        // values. AXValueCreate copies the pair and returns a retained value.
        unsafe {
            let value = Object::own(AXValueCreate(kind, (&raw const pair).cast()))
                .ok_or("invalid_geometry")?;
            if AXUIElementSetAttributeValue(self.raw(), Object::string(key).raw(), value.raw()) != 0
            {
                return Err("geometry_rejected");
            }
        }
        Ok(())
    }

    pub(super) fn writable_text(&self, expected: &str) -> Result<bool> {
        if !self.settable("AXValue") {
            return Ok(false);
        }
        match self.read("AXValue")? {
            Some(value) => Ok(value.text().as_deref() == Some(expected)),
            // Some native editors publish kAXErrorNoValue for a fresh
            // document. Require independent character and selection facts.
            None => Ok(expected.is_empty()
                && self.integer("AXNumberOfCharacters")? == Some(0)
                && self.selection() == Some([0, 0])
                && self
                    .read("AXSelectedText")?
                    .and_then(|v| v.text())
                    .as_deref()
                    == Some("")),
        }
    }

    pub(super) fn writable_without_enabled(&self) -> bool {
        matches!(self.read("AXEnabled"), Ok(None))
            && self.settable("AXValue")
            && self.settable("AXSelectedTextRange")
    }

    pub(super) fn selection(&self) -> Option<[isize; 2]> {
        if !self.settable("AXSelectedTextRange") {
            return None;
        }
        self.selected_range()
    }

    pub(super) fn selected_range(&self) -> Option<[isize; 2]> {
        let value = self.attr("AXSelectedTextRange")?;
        let mut range = [0isize; 2];
        // SAFETY: kAXValueCFRangeType (4) writes two CFIndex values.
        unsafe {
            (value.is(AXValueGetTypeID())
                && AXValueGetValue(value.raw(), 4, (&raw mut range).cast()))
            .then_some(range)
        }
    }

    pub(super) fn select_range(&self, range: [isize; 2]) -> Result<()> {
        // SAFETY: AXValueCreate copies both CFIndex values. All objects
        // stay retained for the duration of AXUIElementSetAttributeValue.
        unsafe {
            let value =
                Object::own(AXValueCreate(4, (&raw const range).cast())).ok_or("invalid_range")?;
            if AXUIElementSetAttributeValue(
                self.raw(),
                Object::string("AXSelectedTextRange").raw(),
                value.raw(),
            ) != 0
            {
                return Err("selection_rejected");
            }
        }
        Ok(())
    }

    pub(super) fn scroll_position(&self) -> Option<i64> {
        if !self.settable("AXValue") {
            return None;
        }
        let fraction = self.attr("AXValue")?.double()?;
        (0.0..=1.0)
            .contains(&fraction)
            .then(|| (fraction * 1_000_000.).round() as i64)
    }

    pub(super) fn set_scroll_position(&self, position: i64) -> Result<()> {
        if !(0..=1_000_000).contains(&position) {
            return Err("invalid_position");
        }
        self.set_position(position as f64 / 1_000_000.)
    }

    pub(super) fn slider(&self) -> Option<[f64; 3]> {
        if !self.settable("AXValue") {
            return None;
        }
        let min = self.attr("AXMinValue")?.double()?;
        let max = self.attr("AXMaxValue")?.double()?;
        let value = self.attr("AXValue")?.double()?;
        (max > min && (max - min).is_finite() && (min..=max).contains(&value))
            .then_some([min, value, max])
    }

    pub(super) fn set_position(&self, value: f64) -> Result<()> {
        if !value.is_finite() {
            return Err("invalid_position");
        }
        let n = Object::number(value).ok_or("invalid_position")?;
        // SAFETY: all three CF objects remain retained during this call.
        if unsafe {
            AXUIElementSetAttributeValue(self.raw(), Object::string("AXValue").raw(), n.raw())
        } != 0
        {
            return Err("position_rejected");
        }
        Ok(())
    }

    /// AX counters must be numbers. Check box booleans are not counts.
    pub(super) fn integer(&self, key: &str) -> Result<Option<i64>> {
        Ok(self.read(key)?.and_then(|v| v.integer()))
    }

    pub(super) fn numeric_state(&self, key: &str) -> Result<Option<i64>> {
        Ok(self
            .read(key)?
            .and_then(|object| object.boolean().map(i64::from).or_else(|| object.integer())))
    }

    pub(super) fn actions(&self) -> Result<Vec<String>> {
        let mut names = null();
        // SAFETY: valid retained element, non-null out parameter, Copy rule.
        let list = unsafe {
            match AXUIElementCopyActionNames(self.0.raw(), &mut names) {
                0 => Object::own(names).ok_or("invalid_actions")?,
                -25206 => return Ok(Vec::new()),
                _ => return Err("actions_failed"),
            }
        };
        list.entries()
            .filter(|a| a.len() <= 64)
            .ok_or("invalid_actions")?
            .map(|name| name.text().ok_or("invalid_action_name"))
            .collect()
    }
}

#[cfg(feature = "computer-plans")]
impl Element {
    /// Compare the actual system hit to an already scoped AX object. Never
    /// inspect the attributes of an element belonging to another window.
    pub(super) fn system_hit(&self, x: f64, y: f64) -> Result<()> {
        // SAFETY: Create returns a retained system object or null.
        let system =
            unsafe { Object::own(AXUIElementCreateSystemWide()) }.ok_or("no_system_hit")?;
        if Self(system).hit(x, y)? != *self {
            return Err("obscured_surface");
        }
        Ok(())
    }

    /// Require the application to expose its own view transform. A drag
    /// cannot infer document geometry from screenshot scaling alone.
    pub(super) fn layout_point(&self, point: [f64; 2]) -> Result<[f64; 2]> {
        unsafe extern "C" {
            fn AXUIElementCopyParameterizedAttributeValue(
                element: Raw,
                name: Raw,
                parameter: Raw,
                out: *mut Raw,
            ) -> i32;
        }
        let mut out = null();
        let mut result = [0f64, 0f64];
        // SAFETY: kAXValueCGPointType is 1, both arrays have CGPoint layout,
        // and both +1 results are retained until after conversion.
        unsafe {
            let position = Object::own(AXValueCreate(1, (&raw const point).cast()))
                .ok_or("unknown_transform")?;
            if AXUIElementCopyParameterizedAttributeValue(
                self.raw(),
                Object::string("AXLayoutPointForScreenPoint").raw(),
                position.raw(),
                &mut out,
            ) != 0
            {
                return Err("unknown_transform");
            }
            let converted = Object::own(out).ok_or("unknown_transform")?;
            if !converted.is(AXValueGetTypeID())
                || !AXValueGetValue(converted.raw(), 1, (&raw mut result).cast())
                || !result.iter().all(|v| v.is_finite())
            {
                return Err("unknown_transform");
            }
        }
        Ok(result)
    }

    pub(super) fn inventory(&self) -> Result<Option<Vec<Element>>> {
        let Some(children) = self.read("AXChildren")? else {
            return Ok(None);
        };
        children
            .entries()
            .filter(|entries| entries.len() <= 512)
            .ok_or("invalid_object_inventory")?
            .map(Self::checked)
            .collect::<Result<Vec<_>>>()
            .map(Some)
    }

    pub(super) fn empty_selection(&self) -> Result<bool> {
        Ok(self
            .read("AXSelectedChildren")?
            .as_ref()
            .and_then(Object::entries)
            .is_some_and(|entries| entries.len() == 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_absence_is_optional_but_malformed_values_block_reads() {
        for code in [-25205, -25212] {
            let missing = attribute_error("AXProtectedContent", code).unwrap();
            assert_eq!(protected_content(missing), Ok(false));
        }
        // SAFETY: the two booleans are process-lifetime CF singletons.
        let (yes, no) = unsafe {
            (
                Object::borrow(kCFBooleanTrue),
                Object::borrow(super::super::cf::kCFBooleanFalse),
            )
        };
        assert_eq!(protected_content(yes), Ok(true));
        assert_eq!(protected_content(no), Ok(false));
        assert_eq!(
            protected_content(Some(Object::string("false"))),
            Err("invalid_protected_content")
        );
        #[cfg(feature = "computer-plans")]
        for number in [0., 1.] {
            assert_eq!(
                protected_content(Object::number(number)),
                Err("invalid_protected_content")
            );
        }
    }
}
