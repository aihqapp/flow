//! Read only the linked Codex exec session. No second transcript database.
//! Codex CLI 0.174 persists user items and the final answer in event_msg.
//! response_item also contains injected context, commentary and tool traces.
use crate::input::display_text;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub struct Turn {
    question: String,
    answer: String,
}

#[derive(Default)]
pub struct Page {
    pub turns: Vec<Turn>,
    pub next: Option<usize>,
}

// Never follow symlinks or fall back to another thread, even if its title
// or checkout matches. Only open a unique sessions/YYYY/MM/DD/rollout file.
fn locate(
    dir: &Path,
    components: &[usize],
    suffix: &str,
    found: &mut Option<PathBuf>,
) -> Result<()> {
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
                locate(&entry.path(), rest, suffix, found)?;
            }
        } else if name.starts_with("rollout-") && name.ends_with(suffix) {
            ensure!(found.is_none(), "Ambiguous session");
            *found = Some(entry.path());
        }
    }
    Ok(())
}

pub(super) fn read(home: &Path, directory: &Path, thread: &str, offset: usize) -> Result<Page> {
    let mut path = None;
    locate(
        &home.join("sessions"),
        &[4, 2, 2],
        &format!("-{thread}.jsonl"),
        &mut path,
    )?;
    let path = path.context("Missing session")?;
    ensure!(path.canonicalize()? == path, "Invalid session path");
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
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
                ensure!(
                    parts.len() == 1 && parts[0]["type"] == "text",
                    "Unsupported user item"
                );
                turn.user = Some(
                    parts[0]["text"]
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
                let Some(question) = user.strip_prefix(super::INSTRUCTIONS) else {
                    return Ok(None);
                };
                let answer = data["last_agent_message"]
                    .as_str()
                    .context("Missing answer")?;
                ensure!(
                    !question.trim().is_empty() && !answer.trim().is_empty(),
                    "Empty turn"
                );
                return Ok(Some(Turn {
                    question: display_text(question),
                    answer: display_text(answer),
                }));
            }
            _ => {}
        }
        Ok(None)
    }
}
