//! Scripted engine used by adapter and process-level tests.
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
};

pub fn token(digit: char) -> String {
    format!("hex_{}", digit.to_string().repeat(64))
}

pub type Exchange = (&'static str, u16, &'static str);
pub const HEALTH: Exchange = (
    "GET /health",
    200,
    r#"{"version":"3.9.1","apiVersion":"2"}"#,
);
pub const CAPS: Exchange = (
    "GET /capabilities",
    200,
    r#"{"serviceCapture":true,"dictationPartials":true,"streams":true}"#,
);
pub const LEVELS: Exchange = ("GET /dictations/47/levels", 200, "");
pub const START: Exchange = ("POST /dictations", 201, "");
pub const CANCEL: Exchange = ("POST /dictations/47/cancel", 204, "");

pub const VOICE_PAUSE: Exchange = (
    "POST /dictations/47/voice-pause",
    200,
    r#"{"transcript":"Question"}"#,
);

pub const FINISH: Exchange = (
    "POST /dictations/47/finish",
    200,
    r#"{"transcript":"Question"}"#,
);

pub fn with_host(
    script: &[(&'static str, u16, &str)],
    run: impl FnOnce(&std::path::Path, std::sync::mpsc::Receiver<()>),
) {
    with_capture_source("Flow", script, run)
}

pub fn with_capture_source(
    source: &'static str,
    script: &[(&'static str, u16, &str)],
    run: impl FnOnce(&std::path::Path, std::sync::mpsc::Receiver<()>),
) {
    let (stop, interrupted) = std::sync::mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let directory = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    crate::private_fs::protect(directory.path()).unwrap();
    #[cfg(windows)]
    let mut file = tempfile::Builder::new()
        .make_in(directory.path(), crate::private_fs::create_new)
        .unwrap();
    #[cfg(unix)]
    let mut file = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
    write!(
        file,
        "{}",
        json!({"port":address.port(),"token":token('a'),"apiVersion":"2","pid":std::process::id()})
    )
    .unwrap();
    file.persist(directory.path().join("local-api.json"))
        .unwrap();
    let script: Vec<_> = script
        .iter()
        .map(|&(route, status, text)| (route, status, text.to_owned()))
        .collect();
    let server = thread::spawn(move || {
        let mut pending = None;
        let mut levels = None;
        for (route, status, response) in script {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(4)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut lines = reader.by_ref().lines().map(Result::unwrap);
            assert_eq!(lines.next().unwrap(), format!("{route} HTTP/1.1"));
            let headers: std::collections::HashMap<_, _> = lines
                .take_while(|line| !line.is_empty())
                .map(|line| {
                    let (name, value) = line.split_once(':').unwrap();
                    (name.to_ascii_lowercase(), value.trim().to_owned())
                })
                .collect();
            assert_eq!(headers["host"], address.to_string());
            assert_eq!(headers["authorization"], format!("Bearer {}", token('a')));
            assert_eq!(
                headers.get("x-hex-dictation-token").cloned(),
                route.contains(" /dictations/47/").then(|| token('b'))
            );
            assert_eq!(
                headers.get("x-hex-stream-token").cloned(),
                route.contains(" /streams/19/").then(|| token('c'))
            );
            let mut body = vec![
                0;
                headers
                    .get("content-length")
                    .map_or(0, |s| s.parse().unwrap())
            ];
            reader.read_exact(&mut body).unwrap();
            if route == LEVELS.0 && status == 200 {
                assert_eq!(headers["accept"], "text/event-stream");
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
                if response == "pending" {
                    // The subscription opened, but a cold microphone has no samples yet.
                    stop.send(()).unwrap();
                } else if response == "room" {
                    for db in [-54, -55, -51] {
                        writeln!(stream, "data: {{\"rmsDb\":{db}}}\n").unwrap();
                    }
                } else if response == "opening" {
                    // A startup burst followed by digital silence on a cold Mac mic.
                    for db in [-30, -73, -103, -120, -120, -120] {
                        writeln!(stream, "data: {{\"rmsDb\":{db}}}\n").unwrap();
                        thread::sleep(std::time::Duration::from_millis(35));
                    }
                    stop.send(()).unwrap();
                } else if response == "speech" || response == "question" {
                    let (count, pause_ms) = if response == "question" {
                        (5, 1_850)
                    } else {
                        (4, 900)
                    };
                    for db in [-23, -24, -25, -21, -24].into_iter().take(count) {
                        writeln!(stream, "data: {{\"rmsDb\":{db}}}\n").unwrap();
                        thread::sleep(std::time::Duration::from_millis(32));
                    }
                    thread::sleep(std::time::Duration::from_millis(pause_ms));
                    writeln!(stream, "data: {{\"rmsDb\":-85}}\n").unwrap();
                } else {
                    write!(stream, "{response}").unwrap();
                }
                levels = Some(stream);
                continue;
            }
            let quick_reply = route == VOICE_PAUSE.0
                && matches!(response.as_str(), "empty" | "blank" | "punctuation");
            if quick_reply {
                // While checking the pause, capture all five loud levels. No
                // further speech after the check can make up for a missed one.
                let meter = levels.as_mut().unwrap();
                for db in [-23, -24, -25, -21, -24] {
                    writeln!(meter, "data: {{\"rmsDb\":{db}}}\n").unwrap();
                }
                thread::sleep(std::time::Duration::from_millis(100));
            }
            let reply = if route == "POST /streams" {
                assert_eq!(headers["content-type"], "application/json");
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    json!({"sampleRate":16000,"sampleFormat":"s16le"})
                );
                json!({"id":19,"ownerToken":token('c')}).to_string()
            } else if route == "POST /streams/19/audio" {
                assert_eq!(headers["content-type"], "application/octet-stream");
                assert_eq!(body.len(), response.parse::<usize>().unwrap());
                assert!(body.iter().all(|&b| b == 7));
                String::new()
            } else if route == START.0 {
                assert_eq!(headers["content-type"], "application/json");
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    json!({"source":source})
                );
                json!({"id":47,"ownerToken":token('b'),"sampleRate":16000}).to_string()
            } else {
                assert!(body.is_empty());
                match (route, response.as_str()) {
                    (r, "blank" | "quiet" | "empty" | "punctuation")
                        if r == FINISH.0 || r == VOICE_PAUSE.0 =>
                    {
                        let text = match response.as_str() {
                            "empty" => "",
                            "punctuation" => " … ",
                            _ => "   ",
                        };
                        json!({"transcript":text,"durationMs":1300}).to_string()
                    }
                    (r, "slow") if r == VOICE_PAUSE.0 => {
                        stop.send(()).unwrap();
                        thread::sleep(std::time::Duration::from_millis(300));
                        json!({"transcript":""}).to_string()
                    }
                    _ => response,
                }
            };
            if route == CANCEL.0 || route == FINISH.0 {
                drop(levels.take());
            }
            // A zero status models a finish held open while Stop arrives.
            if status == 0 {
                pending = Some(stream);
                stop.send(()).unwrap();
                continue;
            }
            let redirect = if status == 307 {
                "Location: /wrong\r\n"
            } else {
                ""
            };
            write!(stream, "HTTP/1.1 {status} Test\r\n{redirect}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
            if quick_reply {
                thread::sleep(std::time::Duration::from_millis(1_900));
                writeln!(levels.as_mut().unwrap(), "data: {{\"rmsDb\":-85}}\n").unwrap();
            }
        }
        if let Some(mut stream) = pending {
            let reply = r#"{"transcript":"late text"}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    run(directory.path(), interrupted);
    // Wake accept if the client skipped an expected exchange.
    let _ = std::net::TcpStream::connect(address);
    server.join().unwrap();
}
