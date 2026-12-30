//! Local, bounded integer arithmetic on an observed keypad. The requested
//! expression determines the actions. Each key must produce its own prefix
//! on the *same* display before the following action can be dispatched.
use super::{
    compiler::{self, Plan, norm},
    *,
};
use anyhow::{Context, ensure};

fn number(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.starts_with('-') || s.ends_with('-') || s.contains("--") {
        return None;
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse().ok();
    }
    let words = s.replace('-', " ");
    fn pair(words: &[&str]) -> Option<i64> {
        let units = [
            "zero",
            "one",
            "two",
            "three",
            "four",
            "five",
            "six",
            "seven",
            "eight",
            "nine",
            "ten",
            "eleven",
            "twelve",
            "thirteen",
            "fourteen",
            "fifteen",
            "sixteen",
            "seventeen",
            "eighteen",
            "nineteen",
        ];
        let tens = [
            "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
        ];
        let (&first, rest) = words.split_first()?;
        if let Some(i) = units.iter().position(|&w| w == first) {
            return rest.is_empty().then_some(i as i64);
        }
        let base = 20 + 10 * tens.iter().position(|&w| w == first)? as i64;
        match rest {
            [] => Some(base),
            [one] => Some(base + units[1..10].iter().position(|w| w == one)? as i64 + 1),
            _ => None,
        }
    }
    let tokens = words.split_whitespace().collect::<Vec<_>>();
    match tokens.as_slice() {
        [h, "hundred", rest @ ..] => {
            let count = pair(&[h]).filter(|n| (1..=9).contains(n))?;
            let after = if rest.is_empty() {
                0
            } else {
                pair(rest.strip_prefix(&["and"]).unwrap_or(rest))?
            };
            Some(100 * count + after)
        }
        words => pair(words),
    }
}

fn expression(raw: &str) -> Option<(String, i64)> {
    let text = norm(compiler::instruction(raw).trim_end_matches(['.', '?', '!']));
    let text = ["calculate ", "compute ", "evaluate ", "what is ", "what's "]
        .iter()
        .find_map(|&p| text.strip_prefix(p))
        .unwrap_or(&text);
    let mut normalized = text
        .replace(['×', '✕'], "*")
        .replace('÷', "/")
        .replace('−', "-");
    for (verb, joiner, op) in [
        ("multiply ", " by ", "*"),
        ("divide ", " by ", "/"),
        ("add ", " and ", "+"),
        ("subtract ", " from ", "-"),
    ] {
        if let Some(args) = normalized.strip_prefix(verb) {
            let (a, b) = args.split_once(joiner)?;
            normalized = if op == "-" {
                format!("{b}-{a}")
            } else {
                format!("{a}{op}{b}")
            };
            break;
        }
    }
    for (word, symbol) in [
        (" multiplied by ", "*"),
        (" times ", "*"),
        (" plus ", "+"),
        (" minus ", "-"),
        (" divided by ", "/"),
        (" x ", "*"),
    ] {
        normalized = normalized.replace(word, symbol);
    }
    if normalized
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'x' || b == b' ')
    {
        normalized = normalized.replace('x', "*");
    }
    let op = normalized.char_indices().find(|&(i, c)| {
        matches!(c, '+' | '/' | '*')
            || (c == '-' && normalized[..i].ends_with(|x: char| x.is_ascii_digit() || x == ' '))
    })?;
    let a = number(&normalized[..op.0])?;
    let b = number(&normalized[op.0 + 1..])?;
    let result = match op.1 {
        '+' => a.checked_add(b)?,
        '-' => a.checked_sub(b)?,
        '*' => a.checked_mul(b)?,
        '/' if b != 0 && a % b == 0 => a / b,
        _ => return None,
    };
    // Longer integers may be silently rounded by a floating point display.
    (a.max(b).max(result.unsigned_abs() as i64) < 1_000_000_000_000)
        .then(|| (format!("{a}{}{b}", op.1), result))
}

fn symbol(c: &Control) -> Option<char> {
    if !c.enabled
        || c.role != "button"
        || c.effect != Effect::Button
        || c.bounds.is_none()
        || c.visual
    {
        return None;
    }
    match norm(&c.name).as_str() {
        "+" | "add" | "plus" => Some('+'),
        "-" | "−" | "subtract" | "minus" => Some('-'),
        "×" | "*" | "multiply" | "times" => Some('*'),
        "÷" | "/" | "divide" => Some('/'),
        "=" | "equal" | "equals" => Some('='),
        digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => digit.chars().next(),
        _ => None,
    }
}

fn typed(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<String>()
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-")
}

fn shows(raw: &str, expected: &str) -> bool {
    let text = typed(raw);
    if text == expected {
        return true;
    }
    // Accept grouping only for the exact, independently calculated integer.
    let digits = expected.trim_start_matches('-');
    if !digits.bytes().all(|c| c.is_ascii_digit()) || digits.len() < 4 {
        return false;
    }
    [',', '.'].into_iter().any(|sep| {
        let mut grouped = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i != 0 && (digits.len() - i).is_multiple_of(3) {
                grouped.push(sep);
            }
            grouped.push(c);
        }
        if expected.starts_with('-') {
            grouped.insert(0, '-');
        }
        grouped == text
    })
}

pub(super) fn plan(goal: &str, frame: &Frame) -> Result<Option<Plan>> {
    let Some((expr, result)) = expression(goal) else {
        return Ok(None);
    };
    let readout = display::readout(frame).context("I need a single visible numeric display.")?;
    let mut steps = Vec::new();
    if !shows(&readout.value, "0") {
        let clear =
            display::key(frame).context("I couldn't verify how to start a fresh calculation.")?;
        steps.push(compiler::step("activate", "button", &clear.name, "cleared"));
    }
    for (i, key) in expr.chars().chain(['=']).enumerate() {
        if i == 0 && key == '0' {
            continue;
        }
        let mut matches = frame.controls.iter().filter(|c| symbol(c) == Some(key));
        let c = matches.next().context("A required key isn't visible.")?;
        ensure!(
            matches.next().is_none() && display::local_pad(frame, c),
            "I need a unique numeric keypad and operation keys."
        );
        let mut step = compiler::step("activate", "button", &c.name, "numeric");
        step.value = Some(if key == '=' {
            result.to_string()
        } else {
            expr[..=i].to_owned()
        });
        steps.push(step);
    }
    ensure!(steps.len() <= 32, "Calculation is too long.");
    Ok(Some(Plan {
        steps,
        outcomes: vec![],
        literal: true,
        independent_presses: false,
        clarify: false,
    }))
}

pub(super) fn valid(frame: &Frame, key: &Control, step: &Step) -> bool {
    step.value.as_deref().is_some_and(|v| {
        !v.is_empty()
            && v.len() <= 64
            && v.bytes()
                .all(|b| b.is_ascii_digit() || b"+-*/".contains(&b))
    }) && symbol(key).is_some()
        && display::local_pad(frame, key)
}

// A prior digit's readback isn't permission to append to a different
// expression. Recheck the exact prefix and object on the next observation.
pub(super) fn starts_at(prior: &Frame, now: &Frame, previous: Option<&Step>) -> bool {
    let expected = previous
        .filter(|s| s.expect.kind == "numeric")
        .and_then(|s| s.value.as_deref())
        .unwrap_or("0");
    fn unique<'a>(frame: &'a Frame, expected: &str) -> Option<&'a Control> {
        let mut values = frame.controls.iter().filter(|v| {
            v.role == "text"
                && v.effect == Effect::Read
                && !v.id.is_empty()
                && !v.visual
                && v.bounds.is_some()
                && shows(&v.value, expected)
        });
        let value = values.next()?;
        values.next().is_none().then_some(value)
    }
    unique(prior, expected)
        .zip(unique(now, expected))
        .is_some_and(|(a, b)| a.id == b.id && a.parent == b.parent)
}

pub(super) fn verified(a: &Frame, b: &Frame, step: &Step, key: &Control) -> bool {
    let Some(expected) = step.value.as_deref() else {
        return false;
    };
    // The display may also have a history line containing an earlier
    // expression. Only the current object changing to the expected value
    // counts, never a matching string elsewhere in the window.
    let mut hits = a.controls.iter().filter(|old| {
        if old.role != "text"
            || old.effect != Effect::Read
            || old.visual
            || old.id.is_empty()
            || old.bounds.is_none()
            || shows(&old.value, expected)
        {
            return false;
        }
        let prior = if symbol(key) == Some('=') {
            expression(&typed(&old.value)).is_some_and(|(_, n)| n.to_string() == expected)
        } else {
            expected
                .strip_suffix(symbol(key).unwrap_or(' '))
                .is_some_and(|s| shows(&old.value, if s.is_empty() { "0" } else { s }))
        };
        prior
            && b.controls.iter().any(|new| {
                new.id == old.id
                    && new.role == old.role
                    && new.effect == old.effect
                    && new.parent == old.parent
                    && new.bounds.is_some()
                    && !new.visual
                    && shows(&new.value, expected)
            })
    });
    hits.next().is_some() && hits.next().is_none()
}
