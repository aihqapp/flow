//! One short-lived AX read per phase of a single outline element.
//! No result is shared between snapshots, elements or dispatch checks.
use super::*;

use super::super::cf::kCFNull;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCopyMultipleAttributeValues(
        element: Raw,
        names: Raw,
        options: u32,
        out: *mut Raw,
    ) -> i32;
    fn AXValueGetType(value: Raw) -> u32;
}

pub(super) type Field = (&'static str, Result<Option<Object>>);

const AX_ERROR: u32 = 5;

fn decode(key: &str, value: Object) -> Result<Option<Object>> {
    // SAFETY: type-check the retained value before accessing its AXError payload.
    unsafe {
        if value.is(AXValueGetTypeID()) && AXValueGetType(value.raw()) == AX_ERROR {
            let mut code = 0i32;
            if !AXValueGetValue(value.raw(), AX_ERROR, (&raw mut code).cast()) {
                return Err("ax_read_failed");
            }
            return attribute_error(key, code);
        }
    }
    Ok(Some(value))
}

fn unpack(names: &[&'static str], values: Object) -> Result<Vec<Field>> {
    let entries = values
        .entries()
        .filter(|v| v.len() == names.len())
        .ok_or("invalid_attributes")?;
    // CFNull conveys no error code. Leave its entry absent so the normal
    // single-attribute reader recovers the exact value or error on demand.
    Ok(names
        .iter()
        .zip(entries)
        .filter(|(_, v)| v.raw() != unsafe { kCFNull })
        .map(|(&name, v)| (name, decode(name, v)))
        // Some AX implementations return a number here but a CFBoolean
        // for a single read. Never infer permission or protection from a
        // type mismatch. Preserve explicit AX errors for the normal checks.
        .filter(|(name, result)| {
            !matches!(
                (*name, result),
                ("AXEnabled" | "AXFocused" | "AXHidden" | "AXProtectedContent", Ok(Some(value)))
                    if value.boolean().is_none()
            )
        })
        .collect())
}

impl Observation<'_> {
    pub(in super::super) fn prefetch(&mut self, names: &[&'static str]) -> Result<()> {
        let keys = Object::array(&names.iter().map(|k| Object::string(k)).collect::<Vec<_>>());
        let mut out = null();
        // SAFETY: retained AX element, CFString array and writable output.
        // Options zero reports each error at the corresponding index.
        let values = unsafe {
            match AXUIElementCopyMultipleAttributeValues(
                self.element.raw(),
                keys.raw(),
                0,
                &mut out,
            ) {
                0 => Object::own(out).ok_or("invalid_attributes")?,
                // Some providers implement only single attribute reads.
                -25208 => return Ok(()),
                _ => return Err("ax_read_failed"),
            }
        };
        self.fields.extend(unpack(names, values)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(code: i32) -> Object {
        // SAFETY: kAXValueTypeAXError copies one AXError (signed 32-bit).
        unsafe { Object::own(AXValueCreate(5, (&raw const code).cast())).unwrap() }
    }

    #[test]
    fn per_attribute_errors_keep_the_same_safety_semantics_as_single_reads() {
        for code in [-25205, -25212] {
            assert!(decode("AXTitle", failure(code)).unwrap().is_none());
        }
        assert!(matches!(
            decode("AXDescription", failure(-25200)),
            Err("unknown_description")
        ));
        assert!(matches!(
            decode("AXSubrole", failure(-25200)),
            Err("unknown_subrole")
        ));
        for key in ["AXProtectedContent", "AXRole", "AXValue", "AXChildren"] {
            assert!(matches!(
                decode(key, failure(-25204)),
                Err("ax_read_failed")
            ));
        }
    }

    #[test]
    fn numeric_flags_are_reread_instead_of_assumed_false() {
        let keys = ["AXEnabled", "AXHidden", "AXProtectedContent", "AXFocused"];
        let numbers = keys.map(|_| Object::number(1.).unwrap());
        assert!(unpack(&keys, Object::array(&numbers)).unwrap().is_empty());
    }

    #[test]
    fn null_requires_a_fresh_read_and_does_not_shift_neighboring_fields() {
        // SAFETY: kCFNull is a process-lifetime CF singleton.
        let null = unsafe { Object::borrow(kCFNull).unwrap() };
        let fields = unpack(
            &["AXProtectedContent", "AXValue"],
            Object::array(&[null, failure(-25204)]),
        )
        .unwrap();
        assert!(matches!(
            fields.as_slice(),
            [("AXValue", Err("ax_read_failed"))]
        ));
    }

    #[test]
    fn values_are_bound_by_position_and_malformed_results_are_rejected() {
        let fields = ["AXRole", "AXSubrole", "AXProtectedContent"];
        let data = Object::array(&[Object::string("AXButton"), failure(-25200), failure(-25205)]);
        let decoded = unpack(&fields, data).unwrap();
        assert_eq!(
            decoded[0]
                .1
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .text()
                .as_deref(),
            Some("AXButton")
        );
        assert!(matches!(decoded[1], ("AXSubrole", Err("unknown_subrole"))));
        assert!(matches!(decoded[2], ("AXProtectedContent", Ok(None))));
        assert!(unpack(&fields, Object::array(&[Object::string("AXButton")])).is_err());
        assert!(unpack(&fields, Object::string("wrong type")).is_err());
    }
}
