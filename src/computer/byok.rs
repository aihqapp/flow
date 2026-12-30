//! Computer Use alone owns this Keychain service. One account per canonical
//! hostname. Credentials never belong in provider IDs, preferences or events.
use anyhow::{Context, Result, bail, ensure};

pub(crate) struct Endpoint {
    host: String,
    model: String,
}

impl Endpoint {
    pub(crate) fn parse(endpoint: &str) -> Result<Self> {
        let (host, model) = endpoint
            .split_once('/')
            .context("Enter an API host and model.")?;
        Self::new(host, model)
    }

    fn new(host: &str, model: &str) -> Result<Self> {
        let host = host.to_ascii_lowercase();
        ensure!(
            host.len() <= 253
                && host.rsplit_once('.').is_some_and(|(_, tld)| {
                    tld.len() >= 2
                        && tld.bytes().all(|c| c.is_ascii_alphabetic())
                        && !matches!(tld, "local" | "localhost")
                })
                && host.split('.').all(|label| {
                    (1..=63).contains(&label.len())
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                }),
            "Enter a DNS hostname without a scheme, path or port."
        );
        ensure!(
            model.len() <= 256
                && model.split('/').all(|part| {
                    part.as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphanumeric)
                        && part
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
                }),
            "Enter a valid API model ID."
        );
        Ok(Self {
            host,
            model: model.into(),
        })
    }

    pub(crate) fn label(&self) -> String {
        format!("API key at {} ({})", self.host, self.model)
    }

    pub(super) fn url(&self) -> String {
        format!("https://{}/v1/chat/completions", self.host)
    }

    pub(super) fn model(&self) -> &str {
        &self.model
    }

    pub(super) fn key(&self) -> Result<String> {
        let key = keychain(&self.host, Operation::Read)?
            .context("Save a key for this API host in Computer Use settings.")?;
        self.checked_key(key)
    }

    fn checked_key(&self, bytes: Vec<u8>) -> Result<String> {
        let key = String::from_utf8(bytes)
            .ok()
            .context("Replace the invalid API key.")?;
        self.validate_key(&key)?;
        Ok(key)
    }

    fn validate_key(&self, key: &str) -> Result<()> {
        ensure!(
            (1..=4096).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_graphic()),
            "Enter an API key without spaces or line breaks."
        );
        // Host and model are persisted and displayed. Catch a key pasted into
        // either field before the desktop saves the public configuration.
        ensure!(
            !self.model.contains(key) && !self.host.contains(&key.to_ascii_lowercase()),
            "Use the secure API key field only."
        );
        Ok(())
    }
}

pub(crate) fn configure(host: &str, model: &str, action: &str, key: Option<&str>) -> Result<bool> {
    configure_with(host, model, action, key, keychain)
}

enum Operation<'a> {
    Read,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Save(&'a [u8]),
    Delete,
}

fn configure_with(
    host: &str,
    model: &str,
    action: &str,
    key: Option<&str>,
    store: impl FnOnce(&str, Operation<'_>) -> Result<Option<Vec<u8>>>,
) -> Result<bool> {
    let endpoint = Endpoint::new(host, model)?;
    match (action, key) {
        ("status", None) => {
            let Some(bytes) = store(&endpoint.host, Operation::Read)? else {
                return Ok(false);
            };
            endpoint.checked_key(bytes)?;
            Ok(true)
        }
        ("save", Some(key)) => {
            endpoint.validate_key(key)?;
            store(&endpoint.host, Operation::Save(key.as_bytes()))?;
            Ok(true)
        }
        ("delete", None) => {
            store(&endpoint.host, Operation::Delete)?;
            Ok(false)
        }
        _ => bail!("Invalid API key operation."),
    }
}

#[cfg(target_os = "macos")]
fn keychain(host: &str, operation: Operation<'_>) -> Result<Option<Vec<u8>>> {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    const SERVICE: &str = "app.aihq.flow.voice.computer-use.byok";
    const ITEM_NOT_FOUND: i32 = -25300; // errSecItemNotFound
    let missing_ok = !matches!(operation, Operation::Save(_));
    let result = match operation {
        Operation::Read => get_generic_password(SERVICE, host).map(Some),
        Operation::Save(bytes) => set_generic_password(SERVICE, host, bytes).map(|()| None),
        Operation::Delete => delete_generic_password(SERVICE, host).map(|()| None),
    };
    match result {
        Ok(data) => Ok(data),
        Err(e) if missing_ok && e.code() == ITEM_NOT_FOUND => Ok(None),
        Err(_) => bail!("Flow could not access the Computer Use API key in Keychain."),
    }
}

#[cfg(not(target_os = "macos"))]
fn keychain(_: &str, _: Operation<'_>) -> Result<Option<Vec<u8>>> {
    bail!("Computer Use API keys require macOS Keychain.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{check_planner, planner_label};
    use std::collections::HashMap;

    #[test]
    fn preflight_checks_host_model_and_text_only_without_credentials() {
        let id = "byok:Api.Example.COM/provider/model-4.1:small";
        assert_eq!(
            planner_label(id),
            "API key at api.example.com (provider/model-4.1:small)"
        );
        assert_eq!(check_planner(id, false).is_ok(), cfg!(target_os = "macos"));
        assert!(check_planner(id, true).is_err());
        assert_eq!(
            planner_label("local:123/demo"),
            "local model demo on port 123"
        );
        assert_eq!(planner_label("codex"), "Codex");
        for endpoint in [
            "local:1@foreign.example/model",
            "local:0/model",
            "local:123/",
            "byok:api.example.com",
            "byok:http://api.example.com/model",
            "byok:api.example.com:443/model",
            "byok:api.example.com?foo/model",
            "byok:api.example.com#foo/model",
            "byok:user@api.example.com/model",
            "byok:api.example.com%2f/model",
            "byok:api.example.com./model",
            "byok:.example.com/model",
            "byok:api..example.com/model",
            "byok:-api.example.com/model",
            "byok:api-.example.com/model",
            "byok:api.local/model",
            "byok:localhost/model",
            "byok:api.localhost/model",
            "byok:127.0.0.1/model",
            "byok:[::1]/model",
            "byok:api.example.com/",
            "byok:api.example.com//model",
            "byok:api.example.com/../model",
            "byok:api.example.com/model?secret",
            "byok:api.example.com/model\r\nX:secret",
        ] {
            let err = check_planner(endpoint, false).unwrap_err();
            assert!(!format!("{err:#}").contains("secret"));
            assert!(!planner_label(endpoint).contains("secret"));
        }
        assert!(Endpoint::new(&format!("{}.com", "x".repeat(64)), "m").is_err());
        assert!(Endpoint::new("api.example.com", &"x".repeat(257)).is_err());
    }

    #[test]
    fn only_the_configured_host_account_is_changed_or_read() {
        let mut items = HashMap::new();
        let mut manage = |host, model, action, key| {
            configure_with(host, model, action, key, |account, op| {
                match op {
                    Operation::Save(bytes) => {
                        items.insert(account.to_string(), bytes.to_vec());
                    }
                    Operation::Read => return Ok(items.get(account).cloned()),
                    Operation::Delete => {
                        items.remove(account);
                    }
                }
                Ok(None)
            })
            .unwrap()
        };
        assert!(!manage("one.example.com", "model", "status", None));
        assert!(manage(
            "ONE.EXAMPLE.COM",
            "model",
            "save",
            Some("fixture-key")
        ));
        assert!(manage("one.example.com", "other", "status", None));
        assert!(!manage("two.example.com", "model", "status", None));
        assert!(manage(
            "two.example.com",
            "model",
            "save",
            Some("fixture-key-2")
        ));
        assert!(!manage("one.example.com", "model", "delete", None));
        assert!(!manage("one.example.com", "model", "status", None));
        assert!(manage("two.example.com", "model", "status", None));
    }

    #[test]
    fn rejects_malformed_setup_before_accessing_keychain() {
        for (host, action, key) in [
            ("api.example.com/v1", "save", Some("fixture-key")),
            ("fixture-key.example.com", "save", Some("fixture-key")),
            ("api.example.com", "save", None),
            ("api.example.com", "save", Some("")),
            ("api.example.com", "save", Some("fixture-key\ninvalid")),
            ("api.example.com", "status", Some("fixture-key")),
            ("api.example.com", "delete", Some("fixture-key")),
            ("api.example.com", "export", None),
        ] {
            let error = configure_with(host, "model", action, key, |_, _| {
                panic!("unexpected access")
            })
            .unwrap_err();
            assert!(!format!("{error:#}").contains("fixture-key"));
        }
        let error = configure_with(
            "api.example.com",
            "owner/fixture-key",
            "status",
            None,
            |_, _| Ok(Some(b"fixture-key".to_vec())),
        )
        .unwrap_err();
        assert!(!format!("{error:#}").contains("fixture-key"));
    }
}
