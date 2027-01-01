//! One private, in-memory controller session. Never log requests or replies.
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

#[cfg(target_os = "macos")]
mod control;
#[cfg(windows)]
mod windows_control;
#[cfg(windows)]
use windows_control::Session;
#[cfg(any(target_os = "macos", windows))]
#[cfg_attr(windows, allow(dead_code))]
#[path = "../privacy.rs"]
mod privacy;
#[cfg(target_os = "macos")]
#[path = "../shortcut.rs"]
mod shortcut;
#[cfg(any(target_os = "macos", windows))]
#[path = "../takeover.rs"]
mod takeover;
#[cfg(target_os = "macos")]
#[path = "../visual.rs"]
mod visual;
#[cfg(target_os = "macos")]
use control::Session;

#[cfg(not(any(target_os = "macos", windows)))]
#[derive(Default)]
struct Session {
    _private: (),
}

#[cfg(not(any(target_os = "macos", windows)))]
impl Session {
    fn request(&mut self, _: &Value) -> Result<Value, &'static str> {
        Err("unsupported_platform")
    }
}

fn reply(session: &mut Session, line: &[u8]) -> Value {
    let request = serde_json::from_slice::<Value>(line).unwrap_or_default();
    let Some(id) = request["id"].as_u64() else {
        return json!({"id":null,"ok":false,"code":"invalid_request"});
    };
    match session.request(&request) {
        Ok(mut body) => {
            body["ok"] = json!(true);
            body["id"] = json!(id);
            body["code"] = json!("ok");
            body
        }
        Err(code) => json!({"id":id,"ok":false,"code":code}),
    }
}

fn serve(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut session = Session::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        input.by_ref().take(65536).read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            // EOF, partial frame or oversized request. Never process a suffix.
            return Ok(());
        }
        serde_json::to_writer(&mut output, &reply(&mut session, &line))?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

#[cfg(target_os = "macos")]
fn serve_interruptible(fd: i32) -> io::Result<()> {
    use std::{
        sync::mpsc::{self, RecvTimeoutError},
        time::Duration,
    };
    let mut session = Session::interruptible(fd)?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("controller-requests".into())
        .spawn(move || {
            let mut reader = io::stdin().lock();
            loop {
                let mut line = Vec::new();
                if reader
                    .by_ref()
                    .take(65536)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || line.last() != Some(&b'\n')
                    || tx.send(line).is_err()
                {
                    return;
                }
            }
        })?;
    let mut output = io::stdout().lock();
    loop {
        session.pump().map_err(io::Error::other)?;
        match rx.recv_timeout(Duration::from_millis(10)) {
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(line) => {
                serde_json::to_writer(&mut output, &reply(&mut session, &line))?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
    }
}

fn main() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("--interrupt-fd") {
        return serve_interruptible(
            std::env::args()
                .nth(2)
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| io::Error::other("Missing revocation channel"))?,
        );
    }
    serve(io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_framing_and_unknown_commands_without_reflecting_data() {
        let mut output = Vec::new();
        serve(
            &b"bad\n{\"id\":3,\"cmd\":\"script\",\"text\":\"secret\"}\n{\"id\":4}"[..],
            &mut output,
        )
        .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("secret"));
        let frames: Vec<Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1]["id"], 3);
        assert!(frames.iter().all(|v| v["ok"] == false));
        let mut output = Vec::new();
        let mut bytes = vec![b' '; 65536];
        bytes.extend_from_slice(b"{\"id\":5}\n");
        serve(&bytes[..], &mut output).unwrap();
        assert!(output.is_empty());
    }
}
