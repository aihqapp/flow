//! Local checks shared by the native observer and the task runtime.
//! Run them on complete fields before shortening anything for display or a model.

// A Window Server title can identify only the owner, while Accessibility
// appends live context (for example, a document count). Never equate two
// different document titles or accept a common application name prefix.
#[cfg(feature = "computer-plans")]
pub(crate) fn owner_title(owner: &str, server: &str, ax: &str) -> bool {
    !owner.is_empty()
        && server == owner
        && ax.strip_prefix(owner).is_some_and(|suffix| {
            suffix.starts_with([' ', '–', '—', ':', '(', '[']) && !suffix.trim().is_empty()
        })
}

pub(crate) fn blocked(app_name: &str, bundle_id: &str, title: &str) -> bool {
    if app_name.trim().is_empty() && bundle_id.trim().is_empty() {
        return true;
    }
    for field in [app_name, bundle_id] {
        let lower = field.to_ascii_lowercase();
        let compact: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
        if [
            "1password",
            "onepassword",
            "agilebits",
            "bitwarden",
            "dashlane",
            "enpass",
            "keepass",
            "keychainaccess",
            "lastpass",
            "ledgerlive",
            "nordpass",
            "protonpass",
            "securityagent",
            "authenticator",
        ]
        .iter()
        .any(|id| compact.contains(id))
            || lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| matches!(word, "passwords" | "authy" | "exodus" | "trezor"))
            || sensitive(field)
        {
            return true;
        }
    }
    let lower = title.to_ascii_lowercase();
    if sensitive(title)
        || [
            "accounts.google.com",
            "login.microsoftonline.com",
            "signin.aws.amazon.com",
            "github.com/settings/tokens",
            "openrouter.ai/keys",
            "platform.openai.com/api-keys",
            "console.anthropic.com",
            "chase.com",
            "fidelity.com",
            "paypal.com",
            "stripe.com",
            "venmo.com",
            "wise.com",
            "coinbase.com",
            "robinhood.com",
            "schwab.com",
            "vanguard.com",
            "bankofamerica",
            "wellsfargo",
            "citibank",
            "capitalone",
            "americanexpress",
            "hdfcbank",
            "icicibank",
            "netbanking",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return true;
    }
    let mut previous = "";
    for word in lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        if matches!(
            word,
            "billing"
                | "checkout"
                | "payment"
                | "payments"
                | "incognito"
                | "inprivate"
                | "signin"
                | "login"
                | "password"
                | "passwords"
                | "passcode"
                | "2fa"
                | "mfa"
                | "paypal"
                | "venmo"
                | "coinbase"
        ) || matches!(
            (previous, word),
            ("private", "browsing" | "window" | "tab")
                | ("sign" | "log", "in")
                | ("two" | "multi", "factor")
                | ("api", "key" | "keys")
                | ("credit", "card")
                | ("online", "banking")
        ) {
            return true;
        }
        previous = word;
    }
    false
}

pub(crate) fn sensitive(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("private key-----")
        || [
            "securetextfield",
            "secure_text_field",
            "secure-text-field",
            "passwordfield",
            "password_field",
            "password-field",
            "password=",
            "password:",
            "api_key=",
            "access_token=",
        ]
        .iter()
        .any(|s| lower.contains(s))
        || lower.trim() == "password"
    {
        return true;
    }
    let mut bearer = false;
    for word in lower.split_whitespace() {
        if bearer && word.len() >= 20 {
            return true;
        }
        bearer = word.rsplit(|c: char| !c.is_ascii_alphanumeric()).next() == Some("bearer");
    }
    for word in lower.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))) {
        if word.len() < 15 {
            continue;
        }
        for prefix in [
            "sk-",
            "gsk_",
            "github_pat_",
            "ghp_",
            "gho_",
            "ghu_",
            "ghr_",
            "ghs_",
            "sk_live_",
            "sk_test_",
            "akia",
            "asia",
            "xoxb-",
            "xoxa-",
            "xoxp-",
            "xoxr-",
            "xoxs-",
        ] {
            for (index, _) in word.match_indices(prefix) {
                if index > 0 && word.as_bytes()[index - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let rest = &word[index + prefix.len()..];
                let minimum = match prefix {
                    "akia" | "asia" => 16,
                    "xoxb-" | "xoxa-" | "xoxp-" | "xoxr-" | "xoxs-" => 10,
                    _ => 20,
                };
                if rest.len() >= minimum {
                    return true;
                }
            }
        }
    }
    contains_card(text.as_bytes())
}

// Test only plausible 13–19 digit runs, allowing grouped digits.
fn contains_card(text: &[u8]) -> bool {
    for (start, &byte) in text.iter().enumerate() {
        if !byte.is_ascii_digit() || (start > 0 && text[start - 1].is_ascii_digit()) {
            continue;
        }
        let mut digits = [0u8; 19];
        let mut pos = start;
        for i in 0..digits.len() {
            let Some(&digit) = text.get(pos).filter(|c| c.is_ascii_digit()) else {
                break;
            };
            digits[i] = digit - b'0';
            pos += 1;
            if text.get(pos).is_some_and(u8::is_ascii_digit) {
                continue;
            }
            if i >= 12 && luhn(&digits[..=i]) {
                return true;
            }
            if !matches!(text.get(pos), Some(b' ' | b'-')) {
                break;
            }
            pos += 1;
        }
    }
    false
}

fn luhn(digits: &[u8]) -> bool {
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    const DOUBLE: [u8; 10] = [0, 2, 4, 6, 8, 1, 3, 5, 7, 9];
    let sum: u8 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &digit)| {
            if i % 2 == 0 {
                digit
            } else {
                DOUBLE[digit as usize]
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_application_identity_and_context() {
        assert!(blocked("Keychain Access.app", "", ""));
        assert!(blocked("Other", "com.apple.Passwords", "Vault"));
        assert!(blocked("Other", "com.agilebits.onepassword7", ""));
        assert!(blocked("", "", "Unknown"));
        for title in [
            "Private Browsing",
            "Sign-in",
            "Two Factor",
            "CheckOUT",
            "Payments",
            "API keys",
            "https://accounts.google.com/",
            "github.com/settings/tokens",
        ] {
            assert!(blocked("Safari", "com.apple.Safari", title));
        }
        assert!(!blocked(
            "Flow Practice",
            "app.flow.practice",
            "Logged today, signing tomorrow"
        ));
        assert!(!blocked("ExodusNotes", "", "Blue"));
    }

    #[test]
    fn recognizes_credential_families_and_secure_roles() {
        for prefix in [
            "sk-proj-",
            "sk-or-v1-",
            "sk-ant-",
            "gsk_",
            "ghp_",
            "github_pat_",
            "AKIA",
            "xoxb-",
            "Bearer ",
        ] {
            assert!(sensitive(&format!("value: {prefix}{}", "X".repeat(20))));
        }
        assert!(sensitive("AXSecureTextField"));
        assert!(sensitive("-----BEGIN RSA PRIVATE KEY-----"));
        assert!(!sensitive("Click Blue, then Green"));
        assert!(!sensitive("task-list-for-the-next-quarter"));
        assert!(sensitive(&format!(
            r#"{{"auth":"Bearer {}"}}"#,
            "X".repeat(20)
        )));
    }

    #[test]
    fn checks_card_checksum_and_rejects_uniform_runs() {
        assert!(sensitive("card 4111-1111-1111-1111 ending here"));
        assert!(sensitive("3782 822463 10005"));
        assert!(!sensitive("4111111111111112"));
        assert!(!sensitive("0000000000000000"));
    }
}
