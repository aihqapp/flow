//! A read-only aggregate for the sync coordinator. No text, apps or paths
//! leave the host. The cursor is local to this installation.
use crate::history::{HistoryRetention, read_snapshot, stats::local_day};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read};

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

pub(super) fn report(since: u64, id: u64) -> color_eyre::Result<()> {
    let root = crate::app_paths::support_dir()?;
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
