//! One-off questions use the selected CLI in a trusted Git worktree.
//! Saved conversations stay bound to the checkout and their provider.
mod activity;
pub(crate) use activity::{
    Action, Stage, capture_provider, ceiling, progress, speech, subscribe, tool_completed,
    tool_started,
};
mod conversations;
mod grill;
pub(crate) use grill::Grill;
mod history;

#[cfg(test)]
use crate::process::run;
use crate::process::{bounded_text, capture, command};
use crate::provider::Cli;
use anyhow::{Context, Result, ensure};
use conversations::Conversation;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::{
    fs::{self, File},
    io::{Seek, Write},
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(test)]
use tempfile::tempdir;
use tempfile::tempfile;

const ASK_TIMEOUT: Duration = Duration::from_secs(180);
// Mark named Flow turns so reopening can distinguish them from unrelated Codex events.
const REQUEST: &str = "Flow Ask request:\n";

pub enum ThreadSelection<'a> {
    ByName,
    Reviewed {
        expected: Option<&'a str>,
        annotation: Option<&'a str>,
    },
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
    #[cfg(windows)]
    {
        Ok(crate::private_fs::identity(&crate::private_fs::directory(
            path,
        )?)?)
    }
    #[cfg(unix)]
    {
        Ok((metadata.dev(), metadata.ino()))
    }
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self> {
        ensure!(!path.as_os_str().is_empty(), "Select a Git worktree");
        let directory = path.canonicalize().context("Cannot locate workspace")?;
        ensure!(directory.is_dir(), "Select a workspace directory");
        let mut git = command(Path::new("git"), &directory);
        git.args(["rev-parse", "--show-toplevel", "--absolute-git-dir"]);
        let paths = capture(git, Duration::from_secs(5), "Git worktree check", 32768)?;
        let mut lines = paths.lines();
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

    pub fn ask_for(
        &self,
        cli: Cli,
        question: &str,
        name: Option<&str>,
        selection: ThreadSelection<'_>,
    ) -> Result<Answer> {
        if let Some(name) = name {
            ensure!(
                cli == Cli::Codex,
                "Named conversations use Codex. Choose a one-off question for this CLI."
            );
            return self.ask_in(name, question, selection);
        }
        ensure!(
            matches!(
                selection,
                ThreadSelection::ByName
                    | ThreadSelection::Reviewed {
                        expected: None,
                        annotation: None
                    }
            ),
            "Select a conversation to resume."
        );
        ensure!(!question.trim().is_empty(), "Enter a question");
        if cli != Cli::Codex {
            self.verify()?;
            let text = crate::isolated::cli_adapter::ask(
                cli,
                &cli.executable()?,
                &self.directory,
                question,
                ASK_TIMEOUT,
            )?;
            self.verify()?;
            return Ok(Answer { text, thread: None });
        }
        self.turn(
            &cli.executable()?,
            &crate::isolated::codex_home()?,
            question,
            ASK_TIMEOUT,
            None,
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
        home: &Path,
        question: &str,
        timeout: Duration,
        conversation: Option<Conversation>,
        annotation: Option<&str>,
    ) -> Result<Answer> {
        ensure!(!question.trim().is_empty(), "Enter a question");
        let mut input = tempfile()?;
        if conversation.is_some() {
            input.write_all(REQUEST.as_bytes())?;
        }
        input.write_all(question.as_bytes())?;
        input.rewind()?;

        // Only the final message belongs in the answer. Keep the provider's
        // trace and diagnostics (which can include private data) out of Flow.
        #[cfg(windows)]
        let scratch = tempfile::tempdir()?;
        #[cfg(windows)]
        crate::private_fs::protect(scratch.path())?;
        #[cfg(unix)]
        let scratch = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let answer = scratch.path().join("answer");
        let mut codex = command(provider, &self.directory);
        codex.arg("exec");
        if conversation.is_none() {
            codex.arg("--ephemeral");
        }
        // Inherit the CLI profile, including its tool and permission policy.
        // Only explicit model choices in General override that profile.
        codex.arg("--json").env("CODEX_HOME", home);
        let options = crate::providers::Options::load(Cli::Codex)?;
        if !options.model.is_empty() {
            codex.arg("--model").arg(options.model);
        }
        if !options.effort.is_empty() {
            codex
                .arg("-c")
                .arg(format!("model_reasoning_effort={}", options.effort));
        }
        codex
            .arg("--cd")
            .arg(&self.directory)
            .arg("--output-last-message")
            .arg(&answer);
        if let Some(binding) = &conversation {
            binding.configure(&mut codex)?;
        }
        if let Some(encoded) = annotation {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let png = STANDARD
                .decode(encoded)
                .ok()
                .context("Invalid annotation")?;
            ensure!(
                conversation.is_some()
                    && png.len() <= 1024 * 1024
                    && png.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"),
                "Expected an edited PNG up to 1 MiB"
            );
            // Codex interprets commas as image argument separators. No
            // user-supplied file path or original capture ever crosses over.
            let path = scratch.path().join("annotation.png");
            ensure!(
                !path.as_os_str().as_encoded_bytes().contains(&b','),
                "Unsupported temporary folder"
            );
            fs::write(&path, png)?;
            codex.arg("--image").arg(path);
        }
        codex.arg("-").stdin(input);
        self.verify()?;
        let events = capture_provider(codex, timeout, "Codex", 8 * 1024 * 1024, Cli::Codex)?;
        let text = bounded_text(
            File::open(answer).context("Codex returned no answer")?,
            1024 * 1024,
        )?;
        ensure!(!text.trim().is_empty(), "Codex returned an empty answer");
        let thread = if let Some(conversation) = conversation {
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
