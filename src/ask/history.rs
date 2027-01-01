//! Read only the linked Codex exec session. No second transcript database.
//! Codex CLI 0.174 persists user items and the final answer in event_msg.
//! response_item also contains injected context, commentary and tool traces.
use crate::input::display_text;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

// Match previously saved user messages only. Never send the old instruction again.
const LEGACY_PREFIX: &str = "Answer this question about the current Git worktree. Follow applicable project instructions, relevant local skills and conventions. Inspect current files including uncommitted changes. Cite repository-relative paths for verified facts, distinguish inferences, and disclose missing access or unavailable skills. Answer only. Do not modify files, take external actions, request additional permissions or disclose secrets.\n\nQuestion:\n";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub(super) question: String,
    pub(super) answer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) grill: Option<super::Grill>,
}

impl Turn {
    pub(super) fn new(question: &str, answer: &str) -> Self {
        let (question, grill) = match super::grill::restore(question) {
            Some((text, action)) => (display_text(&text), Some(action)),
            None => (display_text(question), None),
        };
        Self {
            question,
            answer: display_text(answer),
            grill,
        }
    }
}

#[derive(Default)]
pub struct Page {
    pub turns: Vec<Turn>,
    pub next: Option<usize>,
}

// One traversal per request. Track only linked IDs, and never substitute a
// session based on its title, checkout or date.
pub(super) struct Sessions<'a> {
    paths: HashMap<&'a str, Option<PathBuf>>,
}

impl<'a> Sessions<'a> {
    pub(super) fn find(home: &Path, threads: impl IntoIterator<Item = &'a str>) -> Result<Self> {
        let paths = threads.into_iter().map(|id| (id, None)).collect();
        let mut sessions = Self { paths };
        sessions.locate(&home.join("sessions"), &[4, 2, 2])?;
        Ok(sessions)
    }

    fn locate(&mut self, dir: &Path, components: &[usize]) -> Result<()> {
        let meta = dir.symlink_metadata()?;
        ensure!(meta.is_dir(), "Invalid sessions directory");
        for entry in dir.read_dir()? {
            ensure!(!crate::interrupted(), "Cancelled");
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if let Some((width, rest)) = components.split_first() {
                if name.len() == *width
                    && name.bytes().all(|b| b.is_ascii_digit())
                    && entry.file_type()?.is_dir()
                {
                    self.locate(&entry.path(), rest)?;
                }
            } else if let Some(stem) = name.strip_suffix(".jsonl")
                && let Some((prefix, thread)) = stem.split_at_checked(stem.len().saturating_sub(36))
                && prefix.starts_with("rollout-")
                && prefix.ends_with('-')
                && let Some(path) = self.paths.get_mut(thread)
            {
                if path.is_some() {
                    // Discard ambiguous IDs permanently, even on a third match.
                    self.paths.remove(thread);
                } else {
                    *path = Some(entry.path());
                }
            }
        }
        Ok(())
    }

    pub(super) fn read(&self, directory: &Path, thread: &str, offset: usize) -> Result<Page> {
        let path = self
            .paths
            .get(thread)
            .and_then(Option::as_deref)
            .context("Missing or ambiguous session")?;
        ensure!(path.canonicalize()? == path, "Invalid session path");
        let file = {
            #[cfg(windows)]
            {
                crate::private_fs::read(path)
            }
            #[cfg(unix)]
            {
                std::fs::File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(path)
            }
        }?;
        let meta = file.metadata()?;
        #[cfg(unix)]
        // SAFETY: geteuid takes no arguments and has no preconditions.
        ensure!(
            meta.is_file()
                && meta.nlink() == 1
                && meta.uid() == unsafe { libc::geteuid() }
                && meta.mode() & 0o022 == 0,
            "Unsafe session file"
        );
        let page = parse(BufReader::new(&file), directory, thread, offset)?;
        let after = file.metadata()?;
        ensure!(
            after.len() == meta.len() && after.modified()? == meta.modified()?,
            "Session changed"
        );
        Ok(page)
    }
}

fn parse(mut reader: impl BufRead, directory: &Path, thread: &str, offset: usize) -> Result<Page> {
    let mut line = Vec::new();
    let mut page = Page::default();
    let mut count = 0;
    let mut bytes = 0;
    let mut session = Session::default();
    loop {
        ensure!(!crate::interrupted(), "Cancelled");
        line.clear();
        if Read::by_ref(&mut reader)
            .take(64 * 1024 * 1024)
            .read_until(b'\n', &mut line)?
            == 0
        {
            break;
        }
        ensure!(
            line.ends_with(b"\n"),
            "Incomplete or oversized session record"
        );
        let record: Value = serde_json::from_slice(&line)
            .ok()
            .context("Invalid session record")?;
        let Some(turn) = session.accept(&record, directory, thread)? else {
            continue;
        };
        count += 1;
        if count <= offset {
            continue;
        }
        // Keep each event below the desktop bridge's 16 MiB frame limit.
        bytes += serde_json::to_vec(&turn)?.len() + 1;
        if bytes > 12 * 1024 * 1024 {
            page.next = Some(count - 1);
            break;
        }
        page.turns.push(turn);
    }
    ensure!(!page.turns.is_empty(), "No completed Ask turns");
    Ok(page)
}

#[derive(Default)]
struct Session {
    header: bool,
    pending: Option<Pending>,
}

struct Pending {
    id: String,
    context: bool,
    user: Option<String>,
}

impl Session {
    fn accept(&mut self, record: &Value, directory: &Path, thread: &str) -> Result<Option<Turn>> {
        let kind = record["type"].as_str().context("Missing record type")?;
        let data = &record["payload"];
        if !self.header {
            ensure!(
                kind == "session_meta"
                    && data["id"] == thread
                    && data["source"] == "exec"
                    && data["cwd"].as_str().map(Path::new) == Some(directory),
                "Wrong session"
            );
            self.header = true;
            return Ok(None);
        }
        ensure!(kind != "session_meta", "Multiple session headers");
        if kind == "turn_context" {
            ensure!(
                data["cwd"].as_str().map(Path::new) == Some(directory),
                "Wrong turn directory"
            );
            if let Some(turn) = self.pending.as_mut() {
                ensure!(data["turn_id"] == turn.id, "Wrong context");
                turn.context = true;
            }
        }
        if kind != "event_msg" {
            return Ok(None);
        }
        match data["type"].as_str().context("Missing event type")? {
            "task_started" => {
                // A crashed exec can leave an unfinished turn before a resume.
                self.pending = Some(Pending {
                    id: data["turn_id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .context("Missing turn ID")?
                        .to_owned(),
                    context: false,
                    user: None,
                });
            }
            "item_completed" if data["item"]["type"] == "UserMessage" => {
                let turn = self.pending.as_mut().context("Missing turn")?;
                ensure!(
                    data["thread_id"] == thread
                        && data["turn_id"] == turn.id
                        && turn.user.is_none(),
                    "Wrong user item"
                );
                let parts = data["item"]["content"]
                    .as_array()
                    .context("Invalid user item")?;
                // An Ask turn can carry one edited image. Never reopen
                // the path or copy image data from the Codex transcript.
                let image =
                    |part: &Value| matches!(part["type"].as_str(), Some("local_image" | "image"));
                let text = match parts.as_slice() {
                    [text] => text,
                    [first, text] if image(first) => text,
                    [text, last] if image(last) => text,
                    _ => anyhow::bail!("Unsupported user item"),
                };
                ensure!(text["type"] == "text", "Unsupported user item");
                turn.user = Some(
                    text["text"]
                        .as_str()
                        .context("Missing question")?
                        .to_owned(),
                );
            }
            "turn_aborted" | "task_aborted" => self.pending = None,
            "thread_rolled_back" => anyhow::bail!("Unsupported thread rollback"),
            "task_complete" => {
                let turn = self.pending.take().context("Missing turn")?;
                ensure!(
                    turn.context && data["turn_id"] == turn.id,
                    "Wrong completion"
                );
                // A failed request can still have a task_complete record
                // with an explicit null answer. Preserve surrounding turns.
                if data.get("last_agent_message") == Some(&Value::Null) {
                    return Ok(None);
                }
                let user = turn.user.context("Missing user item")?;
                let Some(question) = user
                    .strip_prefix(super::REQUEST)
                    .or_else(|| user.strip_prefix(LEGACY_PREFIX))
                else {
                    return Ok(None);
                };
                let answer = data["last_agent_message"]
                    .as_str()
                    .context("Missing answer")?;
                ensure!(
                    !question.trim().is_empty() && !answer.trim().is_empty(),
                    "Empty turn"
                );
                return Ok(Some(Turn::new(question, answer)));
            }
            _ => {}
        }
        Ok(None)
    }
}
