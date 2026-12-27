//! Shared limits and Quartz key mapping for offline, model and native input.

pub(crate) fn key(text: &str) -> Result<(u16, u64), &'static str> {
    if text.len() > 64 {
        return Err("invalid_key");
    }
    // ANSI virtual key codes from HIToolbox Events.h
    let lower = text.to_ascii_lowercase();
    let mut parts = lower.split('+');
    let code = match parts.next_back().unwrap_or_default() {
        "return" | "enter" => 36,
        "tab" => 48,
        "space" => 49,
        "delete" | "backspace" => 51,
        "escape" | "esc" => 53,
        "home" => 115,
        "pageup" => 116,
        "end" => 119,
        "pagedown" => 121,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        single
            if single.len() == 1
                && (single.as_bytes()[0].is_ascii_alphanumeric()
                    || b"-[]/.,=".contains(&single.as_bytes()[0])) =>
        {
            "asdfhgzxcv bqwerty123465=97-80]ou[ip lj'k;\\,/nm."
                .find(single)
                .ok_or("invalid_key")? as u16
        }
        _ => return Err("invalid_key"),
    };
    let mut flags = 0;
    for modifier in parts {
        let mask = match modifier {
            "shift" => 1 << 17,
            "ctrl" | "control" => 1 << 18,
            "alt" | "option" => 1 << 19,
            "command" | "cmd" => 1 << 20,
            _ => return Err("invalid_key"),
        };
        if flags & mask != 0 {
            return Err("invalid_key");
        }
        flags |= mask;
    }
    Ok((code, flags))
}

pub(crate) fn valid_scroll(x: i32, y: i32) -> bool {
    (x != 0 || y != 0) && x.unsigned_abs() <= 100 && y.unsigned_abs() <= 100
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_scroll_in_both_directions() {
        assert!(valid_scroll(-100, 100));
        assert!(valid_scroll(100, -100));
        assert!(!valid_scroll(0, 0));
        assert!(!valid_scroll(101, 0));
        assert!(!valid_scroll(0, -101));
        assert!(!valid_scroll(i32::MIN, 1));
    }
    #[test]
    fn only_one_supported_key_with_unique_modifiers() {
        assert_eq!(key("cmd+Shift+z"), Ok((6, 0x120000)));
        assert_eq!(key("option+return"), Ok((36, 0x80000)));
        assert_eq!(key("cmd+v"), Ok((9, 0x100000)));
        assert_eq!(key("ctrl+c"), Ok((8, 0x40000)));
        for text in [
            "cmd+q+w",
            "cmd+command+x",
            "cmd+",
            "+",
            "meta+tab",
            "script",
            "ctrl+control+w",
            "cmd+é",
            "cmd+ ",
        ] {
            assert!(key(text).is_err());
        }
    }
}
