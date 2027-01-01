//! The helper is the sole writer. Paths and credentials never enter settings sync.
mod models;
mod options;

use crate::provider::{self, Cli};
use anyhow::{Result, ensure};
use models::Models;
pub(crate) use models::codex_can_inherit;
pub(crate) use options::Options;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::{
    io::{ErrorKind, Write},
    path::Path,
};

fn save(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    #[cfg(windows)]
    crate::private_fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    #[cfg(windows)]
    let mut file = tempfile::Builder::new().make_in(dir, crate::private_fs::create_new)?;
    #[cfg(unix)]
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<Option<T>> {
    let opened = {
        #[cfg(windows)]
        {
            crate::private_fs::read(path)
        }
        #[cfg(unix)]
        {
            fs::File::options()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)
        }
    };
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= limit,
        "Invalid settings file"
    );
    let text = crate::process::bounded_text(file, limit)?;
    Ok(Some(serde_json::from_str(&text)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    select: Option<String>,
    configure: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    refresh: Option<String>,
}

impl Request {
    pub fn settings(self) -> Result<Value> {
        let dir = crate::flow_profile::directory()?;
        let mut effort_reset = false;
        match (
            self.select,
            self.configure,
            self.model,
            self.effort,
            self.refresh,
        ) {
            (Some(id), None, None, None, None) => {
                let cli = Cli::parse(&id)?;
                cli.executable()?;
                Options::read(&dir, cli)?;
                save(&dir, provider::FILE, format!("{}\n", cli.id()).as_bytes())?;
            }
            (None, Some(id), Some(model), Some(effort), None) => {
                let cli = Cli::parse(&id)?;
                cli.executable()?;
                effort_reset = Options { model, effort }.persist(&dir, cli)?;
            }
            (None, None, None, None, Some(id)) => {
                let cli = Cli::parse(&id)?;
                if cli.executable().is_ok() {
                    Models::refresh(&dir, cli)?;
                }
            }
            (None, None, None, None, None) => (),
            _ => anyhow::bail!("Change one provider setting at a time."),
        }
        let providers: Vec<_> = provider::ALL
            .into_iter()
            .map(|cli| describe(&dir, cli))
            .collect();
        // Keep the picker usable after a damaged preference, without defaulting a send.
        Ok(
            json!({"event":"providers","selected":provider::selected().map(Cli::id).unwrap_or(""),
                "providers":providers, "effortReset":effort_reset}),
        )
    }
}

fn describe(dir: &Path, cli: Cli) -> Value {
    let path = cli.executable().ok();
    let options = Options::read(dir, cli);
    let invalid = options.is_err();
    let options = options.unwrap_or_default();
    let catalog = Models::local(dir, cli);
    let invalid = invalid
        || (!options.effort.is_empty() && !catalog.accepts_effort(&options.model, &options.effort));
    let inherited_effort = catalog
        .default_effort
        .as_deref()
        .filter(|level| catalog.accepts_effort(&options.model, level));
    json!({
        "path":path, "id":cli.id(), "label":cli.label(), "installed":path.is_some(),
        "ask":true, "rewrite":cli.rewrite(), "planner":cli.rewrite(),
        "models":catalog.ids, "modelLabels":catalog.labels, "efforts":catalog.efforts(cli, &options.model),
        "modelEfforts":catalog.model_efforts,
        "defaultModel":catalog.default_model, "defaultEffort":inherited_effort,
        "model":options.model, "effort":options.effort, "optionsInvalid":invalid,
        "customModel":cli != Cli::Kimi
    })
}

pub fn reviewed(id: Option<&str>) -> Result<Cli> {
    let cli = provider::selected()?;
    ensure!(
        id.is_none_or(|s| s == cli.id()),
        "AI provider changed. Review the destination and try again."
    );
    Ok(cli)
}

/// Decode the same destination for disclosure, preflight and dispatch.
/// No executable, credential or network access is needed to display a label.
pub(crate) enum Planner<'a> {
    Offline,
    Cli(&'a str),
    Local(&'a str),
    Byok(&'a str),
}

impl<'a> Planner<'a> {
    pub(crate) fn decode(id: &'a str) -> Self {
        match id.split_once(':') {
            None if id == "offline" => Self::Offline,
            Some(("local", endpoint)) => Self::Local(endpoint),
            Some(("byok", endpoint)) => Self::Byok(endpoint),
            _ => Self::Cli(id),
        }
    }

    pub(crate) fn checked(id: &'a str, vision: bool) -> Result<Self> {
        let destination = Self::decode(id);
        match destination {
            Self::Offline => {}
            Self::Local(endpoint) => {
                crate::computer::planner::parse_local(endpoint)?;
            }
            Self::Byok(endpoint) => {
                crate::computer::byok::Endpoint::parse(endpoint)?;
                ensure!(
                    !vision,
                    "API key planning is text only. Turn off the masked layout."
                );
                ensure!(
                    cfg!(target_os = "macos"),
                    "Computer Use API keys require macOS Keychain."
                );
            }
            Self::Cli(id) => {
                let cli = reviewed(Some(id))?;
                ensure!(
                    !vision || cli == Cli::Codex,
                    "This CLI supports text-only tasks. Turn off the masked layout."
                );
                cli.executable()?;
            }
        }
        Ok(destination)
    }
}

pub fn check_planner(id: &str, vision: bool) -> Result<()> {
    Planner::checked(id, vision).map(|_| ())
}

pub(crate) fn planner_label(id: &str) -> String {
    match Planner::decode(id) {
        Planner::Offline => "offline".into(),
        Planner::Cli(id) => Cli::parse(id).map_or("offline", Cli::label).into(),
        Planner::Local(endpoint) => crate::computer::planner::parse_local(endpoint)
            .map(|(port, model)| format!("local model {model} on port {port}"))
            .unwrap_or_else(|_| "invalid local provider".into()),
        Planner::Byok(endpoint) => crate::computer::byok::Endpoint::parse(endpoint)
            .map(|api| api.label())
            .unwrap_or_else(|_| "invalid API provider".into()),
    }
}
