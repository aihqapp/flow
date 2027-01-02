//! Separate local Home previews and read-only aggregate reports. The sync
//! coordinator only receives counts and a local cursor from report().
use crate::history::{HistoryRetention, read_snapshot, stats::local_day};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read};
use unicode_normalization::UnicodeNormalization;

#[derive(Default, Deserialize)]
struct Settings {
    #[serde(default)]
    history_retention: HistoryRetention,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Count {
    dictations: u64,
    words: u64,
    audio_ms: u64,
}

impl Count {
    fn add(&mut self, words: u64, audio_ms: u64) {
        self.dictations += 1;
        self.words += words;
        self.audio_ms = self.audio_ms.saturating_add(audio_ms);
    }
}

fn settings(root: &std::path::Path) -> color_eyre::Result<Settings> {
    let settings = match std::fs::File::open(root.join("settings.json")) {
        Ok(file) => {
            let mut bytes = Vec::new();
            file.take(4_194_305).read_to_end(&mut bytes)?;
            if bytes.len() > 4_194_304 {
                color_eyre::eyre::bail!("Settings exceed the read limit");
            }
            serde_json::from_slice::<Settings>(&bytes)?
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Settings::default(),
        Err(e) => return Err(e.into()),
    };
    Ok(settings)
}

// Match the Windows privacy policy in NativeControls.Sensitive before releasing an excerpt.
struct PreviewPrivacy {
    compact: regex::Regex,
    text: regex::Regex,
}

impl PreviewPrivacy {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            compact: regex::Regex::new(
                r"password|passcode|passphrase|securetext|secret|credential|authtoken|apikey|accesstoken|privatekey|recoveryphrase|seedphrase|verificationcode|securitycode|authenticator|onetime|signin|login|billing|checkout|payment|creditcard|debitcard|cardnumber|banking|accountnumber|routingnumber|socialsecurity|privatebrowsing|privatewindow|privatetab|incognito|inprivate|bitwarden|dashlane|keepass|lastpass|enpass|ledgerlive|nordpass|protonpass|onepassword|agilebits|paypal|venmo|coinbase|netbanking|robinhood|wellsfargo|bankofamerica|capitalone|americanexpress|citibank|vanguard|schwab|fidelity|chasecom|stripecom|wisecom|openrouterai|accountsgooglecom|consoleanthropiccom|hdfcbank|icicibank|keychainaccess|authy|trezor|exodus",
            )?,
            text: regex::Regex::new(
                r"\b(pin|cvv|cvc|otp|2fa|mfa|ssn|token|bearer)\b|(?:[0-9][ -]?){12}|(?:sk[-_]|gsk_|github_pat_|gh[pousr]_|akia|asia|xox[baprs]-)[a-z0-9_-]{10}|[\p{Cf}\x00-\x08\x0b\x0c\x0e-\x1f]",
            )?,
        })
    }

    fn sensitive(&self, value: &str) -> bool {
        if value.encode_utf16().take(4097).count() > 4096 {
            return true;
        }
        let lower = value.nfkc().collect::<String>().to_lowercase();
        let compact: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
        self.compact.is_match(&compact) || self.text.is_match(&lower)
    }
}

/// Match Home's four daily groups and five short excerpts per group.
/// Never include cancelled drafts, raw source, OCR, apps or recordings.
pub(super) fn recent() -> color_eyre::Result<()> {
    if std::env::var_os("FLOW_DATA_DIR").is_some()
        && std::env::var_os("FLOW_ENGINE_DIR").is_none_or(|path| path.is_empty())
    {
        color_eyre::eyre::bail!("An isolated workspace requires an isolated voice profile.");
    }
    let root = crate::app_paths::support_dir()?;
    let retention = settings(&root)?.history_retention;
    let now = crate::desktop::events::now_ms();
    let cutoff = retention.cutoff(now).unwrap_or_default();
    let mut entries = Vec::new();
    if !retention.is_off() {
        let mut rows = read_snapshot(&root.join("history.json"))?;
        rows.sort_unstable_by_key(|row| std::cmp::Reverse((row.timestamp_ms, row.id)));
        let mut days = std::collections::BTreeMap::new();
        let privacy = PreviewPrivacy::new()?;
        for row in rows {
            if row.cancelled
                || !(cutoff..=now).contains(&row.timestamp_ms)
                || row.final_text.trim().is_empty()
                || privacy.sensitive(&row.raw_text)
                || privacy.sensitive(&row.final_text)
                || row
                    .application
                    .as_deref()
                    .is_some_and(|app| privacy.sensitive(app))
            {
                continue;
            }
            let snippet: String = row.final_text.trim().chars().take(160).collect();
            if privacy.sensitive(&snippet) {
                continue;
            }
            let day = local_day(row.timestamp_ms);
            if days.len() == 4 && !days.contains_key(&day) {
                break;
            }
            let count: &mut usize = days.entry(day).or_default();
            if *count >= 5 {
                continue;
            }
            entries.push(serde_json::json!({"at":row.timestamp_ms,"text":snippet}));
            *count += 1;
        }
    }
    let output = serde_json::json!({"enabled":!retention.is_off(),"entries":entries});
    serde_json::to_writer(std::io::stdout().lock(), &output)?;
    Ok(())
}

pub(super) fn report(since: u64, id: u64) -> color_eyre::Result<()> {
    let root = crate::app_paths::support_dir()?;
    let settings = settings(&root)?;
    let now = crate::desktop::events::now_ms();
    let day = local_day(now);
    let mut total = Count::default();
    let mut today = Count::default();
    let mut last = (since, id);
    if !settings.history_retention.is_off() {
        let cutoff = settings.history_retention.cutoff(now).unwrap_or_default();
        for entry in read_snapshot(&root.join("history.json"))? {
            let stamp = (entry.timestamp_ms, entry.id);
            if entry.cancelled || stamp <= (since, id) || stamp.0 < cutoff || stamp.0 > now {
                continue;
            }
            last = last.max(stamp);
            let words = entry.final_text.split_whitespace().count() as u64;
            total.add(words, entry.audio_ms);
            if local_day(stamp.0) == day {
                today.add(words, entry.audio_ms);
            }
        }
    }
    let result = serde_json::json!({
        "day":day, "total":total, "today":today, "since":last.0, "id":last.1
    });
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    Ok(())
}
