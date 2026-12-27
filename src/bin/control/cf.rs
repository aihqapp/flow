//! Ownership and checked conversions for Core Foundation objects returned by
//! the Window Server, Accessibility and ImageIO. Never trust an AX value's type.
use std::{ffi::c_void, ptr::null};

pub type Raw = *const c_void;
pub type Kind = usize;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(v: Raw) -> Raw;
    fn CFRelease(v: Raw);
    fn CFEqual(a: Raw, b: Raw) -> bool;
    fn CFGetTypeID(v: Raw) -> Kind;
    fn CFStringCreateWithBytes(
        alloc: Raw,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: bool,
    ) -> Raw;
    fn CFStringGetTypeID() -> Kind;
    fn CFStringGetLength(v: Raw) -> isize;
    fn CFStringGetCharacters(v: Raw, range: Range, out: *mut u16);
    fn CFBooleanGetTypeID() -> Kind;
    pub static kCFBooleanTrue: Raw;
    fn CFDictionaryGetTypeID() -> Kind;
    fn CFDictionaryGetValue(dict: Raw, key: Raw) -> Raw;
    fn CFNumberGetTypeID() -> Kind;
    fn CFNumberGetValue(v: Raw, kind: isize, out: *mut i64) -> bool;
    fn CFArrayGetTypeID() -> Kind;
    fn CFArrayGetCount(v: Raw) -> isize;
    fn CFArrayGetValueAtIndex(v: Raw, index: isize) -> Raw;
}

#[repr(C)]
struct Range {
    location: isize,
    length: isize,
}

pub struct Object(Raw);
impl Drop for Object {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
impl Clone for Object {
    fn clone(&self) -> Self {
        unsafe { Self(CFRetain(self.0)) }
    }
}
impl PartialEq for Object {
    fn eq(&self, other: &Self) -> bool {
        unsafe { CFEqual(self.0, other.0) }
    }
}
impl Object {
    /// Input must be null or a +1 CF object (Create/Copy rule).
    pub unsafe fn own(raw: Raw) -> Option<Self> {
        if raw.is_null() { None } else { Some(Self(raw)) }
    }
    /// Input must be null or a live CF object.
    pub unsafe fn borrow(raw: Raw) -> Option<Self> {
        if raw.is_null() {
            None
        } else {
            Some(Self(unsafe { CFRetain(raw) }))
        }
    }

    pub fn raw(&self) -> Raw {
        self.0
    }
    pub fn is(&self, kind: Kind) -> bool {
        unsafe { CFGetTypeID(self.0) == kind }
    }

    pub fn string(s: &str) -> Self {
        // kCFStringEncodingUTF8
        unsafe {
            Self::own(CFStringCreateWithBytes(
                null(),
                s.as_ptr(),
                s.len() as isize,
                0x08000100,
                false,
            ))
            .expect("UTF-8")
        }
    }

    pub fn is_string(&self) -> bool {
        unsafe { self.is(CFStringGetTypeID()) }
    }
    pub fn text(&self) -> Option<String> {
        unsafe {
            if !self.is_string() {
                return None;
            }
            let length = CFStringGetLength(self.0);
            if !(0..=1024).contains(&length) {
                return None;
            }
            let mut data = vec![0; length as usize];
            CFStringGetCharacters(
                self.0,
                Range {
                    location: 0,
                    length,
                },
                data.as_mut_ptr(),
            );
            String::from_utf16(&data).ok()
        }
    }
    pub fn yes(&self) -> bool {
        unsafe { self.is(CFBooleanGetTypeID()) && self.0 == kCFBooleanTrue }
    }
    pub fn integer(&self) -> Option<i64> {
        let mut n = 0;
        unsafe {
            (self.is(CFNumberGetTypeID()) && CFNumberGetValue(self.0, 4, &mut n)).then_some(n)
        }
    }
    pub fn get(&self, key: &Self) -> Option<Self> {
        unsafe {
            if !self.is(CFDictionaryGetTypeID()) {
                return None;
            }
            Self::borrow(CFDictionaryGetValue(self.0, key.0))
        }
    }
    pub fn entries(&self) -> Option<impl ExactSizeIterator<Item = Self> + '_> {
        unsafe {
            if !self.is(CFArrayGetTypeID()) {
                return None;
            }
            Some((0..CFArrayGetCount(self.0) as usize).map(|i| {
                Self::borrow(CFArrayGetValueAtIndex(self.0, i as isize)).expect("CF array member")
            }))
        }
    }
}
