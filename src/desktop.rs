//! Private JSONL interface to the native app. Each process serves one operation.
//! Recording and review retain their original session until the second request.
use crate::{
    ask::Workspace,
    computer::{Reviewed, native},
    hex::Hex,
    input, interrupted,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::OnceLock,
};

const MAX_LINE: u64 = 2 * 1024 * 1024;

// If the app crashes during a provider call there is no pending stdin read
// to receive EOF. Stop at the same checkpoints used for SIGTERM.
static PARENT: OnceLock<libc::pid_t> = OnceLock::new();

fn parent_pid() -> libc::pid_t {
    // SAFETY: getppid has no preconditions.
    unsafe { libc::getppid() }
}

pub fn disconnected() -> bool {
    PARENT.get().is_some_and(|&pid| parent_pid() != pid)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Status,
    List {
        repo: PathBuf,
    },
    Ask {
        repo: PathBuf,
        key: String,
        conversation: Option<String>,
        expected: Option<String>,
        text: String,
        trust: bool,
    },
    Record,
    Finish,
    Controller {
        controller: PathBuf,
    },
    Computer {
        controller: PathBuf,
        identity: String,
        pid: u32,
        text: String,
    },
    Approve {
        token: String,
    },
    Cancel,
}

fn parse(line: Option<String>) -> Result<Request> {
    let Some(line) = line else {
        return Ok(Request::Cancel);
    };
    ensure!(
        line.ends_with('\n'),
        "Incomplete or oversized desktop request"
    );
    // Parser diagnostics can contain the question or review token.
    serde_json::from_str(&line)
        .ok()
        .context("Invalid desktop request")
}

fn read() -> Result<Request> {
    parse(input::next_line(MAX_LINE, || Ok(()))?)
}

fn send(event: Value) -> Result<()> {
    let mut writer = io::stdout().lock();
    writeln!(writer, "{event}")?;
    writer.flush()?;
    Ok(())
}

fn words(text: &str) -> Result<&str> {
    let text = text.trim();
    ensure!(!text.is_empty(), "No words received");
    ensure!(
        text.chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')),
        "Unexpected control character in text"
    );
    Ok(text)
}

fn controller_identity(
    path: &std::path::Path,
    expected: Option<&str>,
) -> Result<(PathBuf, String)> {
    use std::os::unix::fs::MetadataExt;

    const RECONNECT: &str = "Controller changed or unavailable. Reconnect the controller.";
    ensure!(path.is_absolute(), "Specify an absolute controller path.");
    let resolved = path.canonicalize().context(RECONNECT)?;
    let file = resolved.symlink_metadata().context(RECONNECT)?;
    ensure!(file.is_file(), RECONNECT);
    let identity = serde_json::to_string(&(
        &resolved,
        file.dev(),
        file.ino(),
        file.mtime(),
        file.mtime_nsec(),
        file.ctime(),
        file.ctime_nsec(),
        file.len(),
    ))
    .context(RECONNECT)?;
    ensure!(expected.is_none_or(|saved| saved == identity), RECONNECT);
    Ok((resolved, identity))
}

fn handle(request: Request) -> Result<Value> {
    ensure!(!interrupted(), "Cancelled");
    match request {
        Request::Status => {
            let status = Hex::discover()?.status()?;
            Ok(json!({"event":"status","version":status.version,"capture":status.service_capture}))
        }
        Request::List { repo } => {
            let workspace = Workspace::open(&repo)?;
            let threads = workspace.conversations()?.threads;
            let names = threads.keys().collect::<Vec<_>>();
            let key = serde_json::to_string(&workspace)?;
            Ok(json!({"event":"list","names":names,"threads":threads,"key":key}))
        }
        Request::Ask {
            repo,
            key,
            conversation,
            expected,
            text,
            trust,
        } => {
            ensure!(
                trust,
                "Trust this checkout before sending a question to Codex."
            );
            let question = words(&text)?;
            let workspace = Workspace::open(&repo)?;
            ensure!(
                serde_json::to_string(&workspace)? == key,
                "Workspace changed. Select it again."
            );
            let answer = workspace.ask(
                question,
                conversation.as_deref(),
                crate::ask::ThreadSelection::Reviewed(expected.as_deref()),
            )?;
            let mut event = json!({"event":"answer","text":input::display_text(&answer.text)});
            if let Some(thread) = answer.thread {
                event["thread"] = Value::String(thread);
            }
            Ok(event)
        }
        Request::Record => {
            let recording = Hex::discover()?.start()?;
            send(json!({"event":"recording"}))?;
            if !matches!(
                parse(input::recording_line(&recording, MAX_LINE)?)?,
                Request::Finish
            ) || interrupted()
            {
                recording.cancel()?;
                return Ok(json!({"event":"cancelled"}));
            }
            send(json!({"event":"transcribing"}))?;
            let transcript = recording.finish()?;
            Ok(json!({"event":"transcript","text":words(&transcript)?}))
        }
        Request::Controller { controller } => {
            let (resolved, identity) = controller_identity(&controller, None)?;
            native::check(&resolved)?;
            controller_identity(&controller, Some(&identity))?;
            Ok(json!({"event":"ready","identity":identity}))
        }
        Request::Computer {
            controller,
            identity,
            pid,
            text,
        } => {
            let command = words(&text)?;
            let (resolved, _) = controller_identity(&controller, Some(&identity))?;
            let mut task = native::Task::propose(&resolved, pid, command)?;
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes)
                .map_err(|_| anyhow::anyhow!("Could not generate a review token"))?;
            let token = format!("{:032x}", u128::from_ne_bytes(bytes));
            send(json!({"event":"preview","text":task.preview(),"token":token}))?;
            if !matches!(read()?, Request::Approve { token: reply } if reply == token)
                || interrupted()
            {
                task.stop();
                return Ok(json!({"event":"cancelled"}));
            }
            let result = task.approve()?;
            Ok(json!({"event":"result","text":result}))
        }
        Request::Cancel => Ok(json!({"event":"cancelled"})),
        _ => anyhow::bail!("No active recording or review"),
    }
}

pub fn run() -> Result<()> {
    PARENT.get_or_init(parent_pid);
    let result = read().and_then(handle);
    if interrupted() {
        return send(json!({"event":"cancelled"}));
    }
    match result {
        Ok(event) => send(event),
        Err(error) => send(json!({"event":"error","text":error.to_string()})),
    }
}
