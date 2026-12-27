//! Questions in a trusted Git worktree. Codex discovers the project's
//! instructions and skills itself. Flow never grants persistent project trust.
mod conversations;
mod history;

use crate::process::{bounded_text, capture, command, run};
use anyhow::{Context, Result, ensure};
use conversations::Conversation;
use std::{
    fs::{self, File},
    io::{Seek, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(test)]
use tempfile::tempdir;
use tempfile::tempfile;

const ASK_TIMEOUT: Duration = Duration::from_secs(180);
const INSTRUCTIONS: &str = "Answer this question about the current Git worktree. Follow applicable project instructions, relevant local skills and conventions. Inspect current files including uncommitted changes. Cite repository-relative paths for verified facts, distinguish inferences, and disclose missing access or unavailable skills. Answer only. Do not modify files, take external actions, request additional permissions or disclose secrets.\n\nQuestion:\n";

pub enum ThreadSelection<'a> {
    ByName,
    Reviewed(Option<&'a str>),
}

#[cfg_attr(test, derive(Debug))]
pub struct Answer {
    pub text: String,
    pub thread: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Workspace {
    directory: PathBuf,
    selected: (u64, u64),
    root: PathBuf,
    checkout: (u64, u64),
    git_dir: (u64, u64),
}

fn identity(path: &Path) -> Result<(u64, u64)> {
    let metadata = fs::metadata(path).context("Cannot inspect workspace")?;
    ensure!(metadata.is_dir(), "Expected a directory");
    Ok((metadata.dev(), metadata.ino()))
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(!path.as_os_str().is_empty(), "Select a Git worktree");
        let directory = path.canonicalize().context("Cannot locate workspace")?;
        ensure!(directory.is_dir(), "Select a workspace directory");
        let mut git = command(Path::new("git"), &directory);
        git.args(["rev-parse", "--show-toplevel", "--absolute-git-dir"]);
        let paths = capture(git, Duration::from_secs(5), "Git worktree check", 32768)?;
        let mut lines = paths.split_terminator('\n');
        let root = Path::new(lines.next().context("Missing worktree root")?).canonicalize()?;
        let git_dir = Path::new(lines.next().context("Missing Git directory")?);
        ensure!(
            lines.next().is_none() && directory.starts_with(&root) && git_dir.is_absolute(),
            "Git returned an unexpected workspace"
        );
        Ok(Self {
            selected: identity(&directory)?,
            directory,
            checkout: identity(&root)?,
            git_dir: identity(git_dir)?,
            root,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn ask(
        &self,
        question: &str,
        name: Option<&str>,
        selection: ThreadSelection<'_>,
    ) -> Result<Answer> {
        if let Some(name) = name {
            return self.ask_in(name, question, selection);
        }
        ensure!(
            !matches!(selection, ThreadSelection::Reviewed(Some(_))),
            "Select a conversation to resume."
        );
        self.turn(
            &conversations::codex_path(&std::env::var_os("PATH").unwrap_or_default())?,
            question,
            ASK_TIMEOUT,
            None,
        )
    }

    fn verify(&self) -> Result<()> {
        ensure!(
            Self::open(&self.directory)? == *self,
            "Workspace changed. Select it again"
        );
        Ok(())
    }

    fn turn(
        &self,
        provider: &Path,
        question: &str,
        timeout: Duration,
        conversation: Option<Conversation>,
    ) -> Result<Answer> {
        ensure!(!question.trim().is_empty(), "Enter a question");
        let mut input = tempfile()?;
        write!(input, "{INSTRUCTIONS}{question}")?;
        input.rewind()?;

        // Only the final message belongs in the answer. Keep the provider's
        // trace and diagnostics (which can include private data) out of Flow.
        let scratch = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let answer = scratch.path().join("answer");
        let mut codex = command(provider, &self.directory);
        codex
            .args([
                "exec",
                if conversation.is_some() {
                    "--json"
                } else {
                    "--ephemeral"
                },
                "--sandbox",
                "read-only",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "web_search=\"disabled\"",
                "--ignore-user-config",
                "--disable",
                "apps",
                "--disable",
                "plugins",
                "--disable",
                "hooks",
                "--cd",
            ])
            .arg(&self.directory)
            .arg("--output-last-message")
            .arg(&answer);
        if let Some(binding) = &conversation {
            binding.configure(&mut codex)?;
        }
        codex.arg("-").stdin(input);
        self.verify()?;
        let pending = if let Some(conversation) = conversation {
            Some((
                conversation,
                capture(codex, timeout, "Codex", 8 * 1024 * 1024)?,
            ))
        } else {
            run(codex, timeout, "Codex")?;
            None
        };
        let text = bounded_text(
            File::open(answer).context("Codex returned no answer")?,
            1024 * 1024,
        )?;
        ensure!(!text.trim().is_empty(), "Codex returned an empty answer");
        let thread = if let Some((conversation, events)) = pending {
            self.verify()?;
            Some(conversation.finish(self, &events)?)
        } else {
            None
        };
        Ok(Answer { text, thread })
    }
}

#[cfg(test)]
mod tests;
