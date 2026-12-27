//! Bundled speech engine local API v2. See anomalyco/hex v3.9.1,
//! src/local_api/{discovery,dictation}.rs and sdk/typescript/src/client.ts.
use std::{fs::File, io::Read, path::Path, sync::Arc, thread, time::Duration};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use ureq::{Agent, Body, http::Response};

mod engine;
use engine::Engine;

const API: &str = "2";
const CONTROL: Duration = Duration::from_secs(4);
// The engine gives the recognizer up to 120 seconds to finish.
const FINISH: Duration = Duration::from_secs(125);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Discovery {
    api_version: String,
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Clone)]
pub struct Hex {
    agent: Agent,
    base: String,
    bearer: String,
    engine: Engine,
    pid: u32,
}

pub struct Status {
    pub version: String,
    pub api_version: String,
    pub service_capture: bool,
    pub dictation_partials: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capture {
    id: u64,
    owner_token: String,
}

struct Session {
    hex: Hex,
    capture: Capture,
}

pub struct Recording {
    session: Arc<Session>,
    active: bool,
}

fn valid_token(value: &str) -> bool {
    value.strip_prefix("hex_").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

// Never include server bodies, headers or deserialization errors in CLI diagnostics.
fn check(response: Result<Response<Body>, ureq::Error>, expected: u16) -> Result<Body> {
    let response = response
        .map_err(|_| anyhow!("Cannot reach the speech service. Check that Flow is running."))?;
    let status = response.status().as_u16();
    ensure!(
        status == expected,
        "Flow engine request failed (HTTP {status})"
    );
    Ok(response.into_body())
}

fn decode<T: DeserializeOwned>(mut body: Body) -> Result<T> {
    body.with_config()
        .limit(1024 * 1024)
        .read_json()
        .map_err(|_| anyhow!("Invalid or oversized Flow engine response"))
}

impl Hex {
    pub fn discover() -> Result<Self> {
        let engine = Engine::locate()?;
        Self::connect(&engine.discovery(), engine)
    }

    #[cfg(test)]
    fn from_file(path: &Path) -> Result<Self> {
        Self::connect(path, Engine::fixture()?)
    }

    fn connect(path: &Path, engine: Engine) -> Result<Self> {
        let mut options = File::options();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options
            .open(path)
            .context("Cannot read local-api.json. Start Flow first.")?;
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file() && metadata.len() <= 4096,
            "Invalid Flow engine discovery file"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: geteuid takes no arguments and has no preconditions.
            let uid = unsafe { libc::geteuid() };
            ensure!(
                metadata.uid() == uid && metadata.mode() & 0o077 == 0,
                "Flow engine discovery file must be private to your account"
            );
        }
        let info: Discovery = serde_json::from_reader(file.take(4096))
            .map_err(|_| anyhow!("Invalid Flow engine discovery file"))?;
        ensure!(info.api_version == API, "Flow requires speech API v2");
        ensure!(
            info.port != 0 && info.pid != 0 && valid_token(&info.token),
            "Invalid Flow engine discovery data"
        );
        engine.verify(info.pid)?;
        Ok(Self {
            engine,
            pid: info.pid,
            agent: Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(CONTROL))
                .build()
                .into(),
            base: format!("http://127.0.0.1:{}", info.port),
            bearer: format!("Bearer {}", info.token),
        })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.engine.verify(self.pid)?;
        decode(check(
            self.agent
                .get(format!("{}{path}", self.base))
                .header("Authorization", &self.bearer)
                .call(),
            200,
        )?)
    }

    pub fn status(&self) -> Result<Status> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Health {
            version: String,
            api_version: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Capabilities {
            service_capture: bool,
            #[serde(default)]
            dictation_partials: bool,
        }
        let health: Health = self.get("/health")?;
        ensure!(health.api_version == API, "Flow requires speech API v2");
        ensure!(
            !health.version.is_empty()
                && health.version.len() <= 64
                && health
                    .version
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c)),
            "Invalid engine version"
        );
        let caps: Capabilities = self.get("/capabilities")?;
        Ok(Status {
            version: health.version,
            api_version: health.api_version,
            service_capture: caps.service_capture,
            dictation_partials: caps.dictation_partials,
        })
    }

    pub fn start(&self) -> Result<Recording> {
        ensure!(
            self.status()?.service_capture,
            "This Flow engine does not offer desktop microphone capture"
        );
        ensure!(!crate::interrupted(), "Cancelled");
        self.engine.verify(self.pid)?;
        let response = self
            .agent
            .post(format!("{}/dictations", self.base))
            .header("Authorization", &self.bearer)
            .header("Content-Type", "application/json")
            .send(r#"{"source":"Flow"}"#);
        if response.as_ref().is_ok_and(|r| r.status().as_u16() == 409) {
            bail!(
                "Flow declined capture. Check for another recording or an unavailable microphone."
            );
        }
        let capture: Capture = decode(check(response, 201)?)?;
        ensure!(
            valid_token(&capture.owner_token),
            "Invalid Flow capture credentials"
        );
        Ok(Recording {
            session: Arc::new(Session {
                hex: self.clone(),
                capture,
            }),
            active: true,
        })
    }
}

impl Session {
    fn command(&self, action: &str, timeout: Duration, expected: u16) -> Result<Body> {
        self.hex.engine.verify(self.hex.pid)?;
        let response = self
            .hex
            .agent
            .post(format!(
                "{}/dictations/{}/{action}",
                self.hex.base, self.capture.id
            ))
            .header("Authorization", &self.hex.bearer)
            .header("X-Hex-Dictation-Token", &self.capture.owner_token)
            .config()
            .timeout_global(Some(timeout))
            .build()
            .send_empty();
        check(response, expected)
    }

    fn finish(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct Finished {
            transcript: String,
        }
        let result: Finished = decode(self.command("finish", FINISH, 200)?)?;
        Ok(result.transcript)
    }
}

impl Recording {
    pub fn heartbeat(&self) -> Result<()> {
        self.session.command("heartbeat", CONTROL, 204)?;
        Ok(())
    }

    pub fn finish(self) -> Result<String> {
        self.finish_until(crate::interrupted)
    }

    pub(crate) fn finish_until(mut self, mut stopped: impl FnMut() -> bool) -> Result<String> {
        ensure!(!stopped(), "Cancelled");
        // The blocking request may outlive cancellation. Only this caller can
        // publish a transcript. The worker has no output or cleanup actions.
        let session = Arc::clone(&self.session);
        let worker = thread::Builder::new().spawn(move || session.finish())?;
        loop {
            if stopped() {
                self.active = false;
                let _ = self
                    .session
                    .command("cancel", Duration::from_millis(750), 204);
                bail!("Cancelled");
            }
            if worker.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let transcript = worker
            .join()
            .map_err(|_| anyhow!("Flow finish worker failed"))??;
        self.active = false;
        ensure!(!stopped(), "Cancelled");
        Ok(transcript)
    }

    pub fn cancel(mut self) -> Result<()> {
        self.active = false;
        self.session.command("cancel", CONTROL, 204)?;
        Ok(())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if self.active {
            let _ = self.session.command("cancel", CONTROL, 204);
        }
    }
}

#[cfg(test)]
mod tests;

pub mod cli;
mod levels;
