//! Kimi's one-shot CLI requires prompt text in argv. Use its local ACP
//! stdio interface instead. One child, one new session, no client tools.
use super::{RequestKind, ask_stage, check, checked_answer};
use crate::{ask, process::terminate_group, provider::Cli};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{ErrorKind, Read, Write},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

pub(super) fn run(
    mut cmd: Command,
    input: &str,
    kind: RequestKind,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<String> {
    let cwd = cmd
        .get_current_dir()
        .context("Missing Kimi directory")?
        .to_path_buf();
    let (mut client, server) = UnixStream::pair()?;
    let tick = Some(Duration::from_millis(80));
    client.set_read_timeout(tick)?;
    client.set_write_timeout(tick)?;
    let mut child = cmd
        .arg("acp")
        .stdin(OwnedFd::from(server.try_clone()?))
        .stdout(OwnedFd::from(server))
        .process_group(0)
        .spawn()
        .context("Cannot start Kimi Code")?;
    drop(cmd);
    let start = Instant::now();
    let project = kind == RequestKind::Ask;
    if project {
        ask::progress(Cli::Kimi, ask::Stage::Running);
    }
    let mut conversation = Conversation {
        socket: &mut client,
        cancelled,
        start,
        timeout,
        last_progress: project.then_some(start),
        pending: Vec::new(),
        bytes: 0,
        answer: String::new(),
    };
    let result = conversation.prompt(&cwd, input, kind);
    // ACP stays open after the turn. No shared server or session is reused.
    terminate_group(&mut child);
    result
}

struct Conversation<'a> {
    socket: &'a mut UnixStream,
    cancelled: &'a AtomicBool,
    start: Instant,
    timeout: Duration,
    last_progress: Option<Instant>,
    pending: Vec<u8>,
    bytes: usize,
    answer: String,
}

fn retry(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::Interrupted | ErrorKind::TimedOut | ErrorKind::WouldBlock
    )
}

impl Conversation<'_> {
    fn check(&self) -> Result<()> {
        check(self.cancelled)?;
        let limit = if let Some(last) = self.last_progress {
            ensure!(
                last.elapsed() < self.timeout,
                "Kimi request timed out due to inactivity"
            );
            ask::ceiling(self.timeout)
        } else {
            self.timeout
        };
        ensure!(self.start.elapsed() < limit, "Kimi request timed out");
        Ok(())
    }

    fn next(&mut self) -> Result<Value> {
        loop {
            self.check()?;
            if let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                return serde_json::from_slice(&line)
                    .ok()
                    .context("Invalid Kimi response");
            }
            let mut buffer = [0; 16384];
            match self.socket.read(&mut buffer) {
                Ok(0) => bail!("Kimi closed the connection"),
                Ok(n) => {
                    self.bytes += n;
                    ensure!(self.bytes <= 4 * 1024 * 1024, "Kimi response too large");
                    self.pending.extend_from_slice(&buffer[..n]);
                }
                Err(err) if retry(&err) => continue,
                Err(err) => return Err(err.into()),
            }
        }
    }

    fn request(&mut self, id: u8, method: &str, params: Value) -> Result<Value> {
        let mut data =
            serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        data.push(b'\n');
        let mut remaining = data.as_slice();
        while !remaining.is_empty() {
            self.check()?;
            match self.socket.write(remaining) {
                Ok(0) => bail!("Kimi closed the connection"),
                Ok(n) => remaining = &remaining[n..],
                Err(err) if retry(&err) => continue,
                Err(err) => return Err(err.into()),
            }
        }
        loop {
            let mut event = self.next()?;
            if let Some(kind) = event["method"].as_str() {
                if kind == "session/request_permission" {
                    bail!(
                        "Kimi Code needs approval. Review permissions in Kimi Code before you retry."
                    );
                }
                ensure!(
                    event["id"].is_null(),
                    "Kimi Code requested an unsupported client action."
                );
                if kind == "session/update"
                    && method == "session/prompt"
                    && event["params"]["sessionId"] == params["sessionId"]
                {
                    if let Some(last) = &mut self.last_progress
                        && let Some(stage) = ask_stage(Cli::Kimi, &event)
                    {
                        *last = Instant::now();
                        ask::progress(Cli::Kimi, stage);
                    }
                    let update = &event["params"]["update"];
                    if update["sessionUpdate"] == "agent_message_chunk" {
                        self.answer.push_str(
                            update["content"]["text"]
                                .as_str()
                                .context("Invalid Kimi text")?,
                        );
                    }
                }
                continue;
            }
            ensure!(
                event["id"] == id && event["result"].is_object() && event["error"].is_null(),
                "Kimi request failed. Check Kimi Code sign-in and session settings."
            );
            return Ok(event["result"].take());
        }
    }

    fn prompt(&mut self, cwd: &std::path::Path, input: &str, kind: RequestKind) -> Result<String> {
        self.request(
            1,
            "initialize",
            json!({"protocolVersion":1, "clientCapabilities":{}}),
        )?;
        let session = self.request(2, "session/new", json!({"cwd":cwd, "mcpServers":[]}))?;
        let id = session["sessionId"]
            .as_str()
            .context("Invalid Kimi session")?;
        if kind == RequestKind::Structured {
            self.request(
                3,
                "session/set_mode",
                json!({"sessionId":id, "modeId":"plan"}),
            )?;
        }
        let result = self.request(
            4,
            "session/prompt",
            json!({"sessionId":id, "prompt":[{"type":"text","text":input}]}),
        )?;
        ensure!(
            result["stopReason"] == "end_turn",
            "Kimi did not complete the request"
        );
        checked_answer(std::mem::take(&mut self.answer))
    }
}
