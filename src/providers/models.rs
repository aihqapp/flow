//! Opening settings is passive. Only a user's explicit Refresh can run a
//! model-list command. Store validated IDs and display labels, never traces.
use super::{
    options::{self, known_effort, valid_id, valid_model},
    read_json, save,
};
use crate::{
    process::{capture, command},
    provider::Cli,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, time::Duration};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Models {
    pub ids: Vec<String>,
    pub labels: BTreeMap<String, String>,
    #[serde(skip)]
    pub default_model: Option<String>,
    #[serde(skip)]
    pub default_effort: Option<String>,
    #[serde(skip)]
    pub model_efforts: BTreeMap<String, Vec<String>>,
}

pub(crate) fn codex_can_inherit(root: &Path, model: &str, effort: &str) -> bool {
    let mut models = Models::default();
    models.codex_cache(root);
    models.accepts_effort(model, effort)
}

impl Models {
    fn add(&mut self, cli: Cli, id: &str, label: &str) {
        if self.ids.len() >= 512 || !valid_model(cli, id) || self.ids.iter().any(|s| s == id) {
            return;
        }
        self.ids.push(id.into());
        if label != id && valid_id(label) {
            self.labels.insert(id.into(), label.into());
        }
    }

    fn file(cli: Cli) -> String {
        format!("ai-models-{}.json", cli.id())
    }

    pub(super) fn efforts(&self, cli: Cli, model: &str) -> Vec<String> {
        let model = if model.is_empty() {
            self.default_model.as_deref().unwrap_or("")
        } else {
            model
        };
        self.model_efforts.get(model).cloned().unwrap_or_else(|| {
            options::efforts(cli)
                .iter()
                .map(|s| (*s).to_owned())
                .collect()
        })
    }

    fn codex_cache(&mut self, root: &Path) {
        let cli = Cli::Codex;
        let Ok(Some(cache)) = read_json::<Value>(&root.join("models_cache.json"), 4 * 1024 * 1024)
        else {
            return;
        };
        let Some(entries) = cache["models"].as_array() else {
            return;
        };
        for entry in entries {
            let Some(id) = entry["slug"].as_str() else {
                continue;
            };
            if entry["visibility"] != "list" || !valid_model(cli, id) {
                continue;
            }
            self.add(cli, id, "");
            if let Some(levels) = entry["supported_reasoning_levels"].as_array() {
                let mut choices = Vec::new();
                for level in levels {
                    if let Some(effort) = level["effort"].as_str()
                        && known_effort(cli, effort)
                        && !choices.iter().any(|v| v == effort)
                    {
                        choices.push(effort.to_owned());
                    }
                }
                self.model_efforts.insert(id.to_owned(), choices);
            }
            if self.ids.len() >= 512 {
                break;
            }
        }
    }

    pub(super) fn accepts_effort(&self, model: &str, effort: &str) -> bool {
        let model = if model.is_empty() {
            self.default_model.as_deref().unwrap_or("")
        } else {
            model
        };
        self.model_efforts
            .get(model)
            .is_none_or(|levels| levels.iter().any(|v| v == effort))
    }

    pub(super) fn local(dir: &Path, cli: Cli) -> Self {
        let mut models = Self::default();
        match cli {
            Cli::Codex => {
                if let Ok(root) = crate::isolated::codex_home() {
                    models.codex_cache(&root);
                    if let Ok(defaults) = crate::isolated::codex_defaults(&root) {
                        if valid_model(cli, &defaults.model) {
                            models.default_model = Some(defaults.model);
                        }
                        if known_effort(cli, &defaults.effort) {
                            models.default_effort = Some(defaults.effort);
                        }
                    }
                }
            }
            Cli::Claude => {
                for alias in ["sonnet", "opus", "haiku", "fable"] {
                    models.add(cli, alias, "");
                }
            }
            Cli::Kimi => (),
            Cli::Antigravity | Cli::Kiro | Cli::OpenCode => {
                if let Ok(Some(saved)) = read_json::<Self>(&dir.join(Self::file(cli)), 256 * 1024) {
                    for id in saved.ids {
                        let label = saved.labels.get(&id).map_or("", String::as_str);
                        models.add(cli, &id, label);
                    }
                }
                if cli == Cli::Antigravity
                    && let Some(home) = dirs::home_dir()
                    && let Ok(Some(settings)) = read_json::<Value>(
                        &home.join(".gemini/antigravity-cli/settings.json"),
                        512 * 1024,
                    )
                    && let Some(id) = settings["model"].as_str()
                    && valid_model(cli, id)
                {
                    models.default_model = Some(id.into());
                    if models.ids.is_empty() {
                        models.add(cli, id, "");
                    }
                }
            }
        }
        models
    }

    fn parse(cli: Cli, output: &str) -> Result<Self> {
        let mut models = Self::default();
        match cli {
            Cli::Kiro => {
                let data: Value = serde_json::from_str(output)
                    .ok()
                    .context("Invalid model list")?;
                if let Some(entries) = data["models"].as_array() {
                    for entry in entries {
                        if let Some(id) = entry["model_name"].as_str() {
                            models.add(cli, id, "");
                        }
                    }
                }
            }
            Cli::Antigravity => {
                for row in output.lines() {
                    // Some versions color the active model even with NO_COLOR.
                    let clean = uncolor(row);
                    let item = clean.trim().trim_start_matches(['•', '*', '-']).trim();
                    if let Some((id, label)) = item.split_once('\t') {
                        models.add(cli, id, label.trim());
                    } else if item.starts_with("Gemini ")
                        || item.starts_with("Claude ")
                        || item.starts_with("GPT-")
                    {
                        models.add(cli, item.split("  ").next().unwrap_or(""), "");
                    }
                }
            }
            Cli::OpenCode => {
                for id in output.lines() {
                    models.add(cli, id.trim(), "");
                }
            }
            _ => (),
        }
        ensure!(!models.ids.is_empty(), "No available models");
        Ok(models)
    }

    pub(super) fn refresh(dir: &Path, cli: Cli) -> Result<()> {
        let args: &[&str] = match cli {
            Cli::Kiro => &["chat", "--list-models", "--format", "json"],
            Cli::Antigravity => &["models"],
            Cli::OpenCode => &["models", "--standalone"],
            _ => return Ok(()),
        };
        let mut cmd = command(&cli.executable()?, Path::new("/"));
        cmd.args(args).env("NO_COLOR", "1");
        let catalog = capture(cmd, Duration::from_secs(12), cli.label(), 1024 * 1024)
            .and_then(|output| Self::parse(cli, &output))
            .with_context(|| {
                format!(
                    "Couldn’t load {} models. Check sign-in in the CLI.",
                    cli.label()
                )
            })?;
        save(dir, &Self::file(cli), &serde_json::to_vec(&catalog)?)
    }
}

fn uncolor(line: &str) -> String {
    let mut plain = String::new();
    let mut rest = line;
    while let Some((before, code)) = rest.split_once("\x1b[") {
        plain.push_str(before);
        let Some(after) = code
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == ';')
            .strip_prefix('m')
        else {
            return String::new();
        };
        rest = after;
    }
    plain.push_str(rest);
    plain
}
