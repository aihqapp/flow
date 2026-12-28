//! Per-CLI choices are private to this Mac. Model catalogs are suggestions,
//! never an authority for arguments. Validate again before each launch.
use super::{read_json, save};
use crate::provider::Cli;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command};

pub(super) fn efforts(cli: Cli) -> &'static [&'static str] {
    match cli {
        Cli::Codex | Cli::Claude => &["low", "medium", "high", "xhigh", "max"],
        _ => &[],
    }
}

pub(super) fn known_effort(cli: Cli, effort: &str) -> bool {
    efforts(cli).contains(&effort)
        || (cli == Cli::Codex && matches!(effort, "none" | "minimal" | "ultra" | "persistent"))
}

pub(super) fn valid_id(name: &str) -> bool {
    name.len() <= 120
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && !name.ends_with(' ')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b". :/()@+[]_-#".contains(&c))
        && name.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

pub(super) fn valid_model(cli: Cli, name: &str) -> bool {
    valid_id(name)
        && match cli {
            Cli::Kimi => false, // ACP selects its model at session creation.
            Cli::OpenCode => name.contains('/') && !name.contains(' '),
            Cli::Antigravity => !name.contains('#'),
            _ => !name.contains([' ', '#']),
        }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Options {
    pub model: String,
    pub effort: String,
}

impl Options {
    fn file(cli: Cli) -> String {
        format!("ai-options-{}.json", cli.id())
    }

    fn validate(&self, cli: Cli) -> Result<()> {
        ensure!(
            self.model.is_empty() || valid_model(cli, &self.model),
            "Check the model ID for {}.",
            cli.label()
        );
        ensure!(
            self.effort.is_empty() || known_effort(cli, &self.effort),
            "Choose a supported effort for {}.",
            cli.label()
        );
        Ok(())
    }

    pub(super) fn persist(mut self, dir: &Path, cli: Cli) -> Result<bool> {
        self.validate(cli)?;
        let mut effort_reset = false;
        if cli == Cli::Codex
            && !self.effort.is_empty()
            && !super::Models::local(dir, cli)
                .efforts(cli, &self.model)
                .contains(&self.effort)
        {
            // A model menu change can carry the previous effort. Inherit
            // instead of sending a level the new model cannot accept.
            let previous = Self::read(dir, cli)?;
            ensure!(
                previous.model != self.model && previous.effort == self.effort,
                "Choose an effort supported by the selected model."
            );
            self.effort.clear();
            effort_reset = true;
        }
        save(dir, &Self::file(cli), &serde_json::to_vec(&self)?)?;
        Ok(effort_reset)
    }

    pub(super) fn read(dir: &Path, cli: Cli) -> Result<Self> {
        let settings: Self = read_json(&dir.join(Self::file(cli)), 2048)
            .context("Check the model settings in General.")?
            .unwrap_or_default();
        settings.validate(cli)?;
        Ok(settings)
    }

    pub(crate) fn load(cli: Cli) -> Result<Self> {
        Self::read(&crate::flow_profile::directory()?, cli)
    }

    pub(crate) fn apply(&self, cmd: &mut Command) {
        if !self.model.is_empty() {
            cmd.arg("--model").arg(&self.model);
        }
        if !self.effort.is_empty() {
            cmd.arg("--effort").arg(&self.effort);
        }
    }
}
