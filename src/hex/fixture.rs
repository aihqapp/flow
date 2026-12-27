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
    r#"{"serviceCapture":true,"dictationPartials":true}"#,
);
pub const START: Exchange = ("POST /dictations", 201, "");
pub const CANCEL: Exchange = ("POST /dictations/47/cancel", 204, "");

pub const FINISH: Exchange = (
    "POST /dictations/47/finish",
    200,
    r#"{"transcript":"Question"}"#,
);

pub fn with_host(
    script: &[(&'static str, u16, &str)],
    run: impl FnOnce(&std::path::Path, std::sync::mpsc::Receiver<()>),
) {
    let (stop, interrupted) = std::sync::mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let directory = tempfile::tempdir().unwrap();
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
            let mut body = vec![
                0;
                headers
                    .get("content-length")
                    .map_or(0, |s| s.parse().unwrap())
            ];
            reader.read_exact(&mut body).unwrap();
            if route == "GET /dictations/47/levels" && status == 200 {
                assert_eq!(headers["accept"], "text/event-stream");
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap();
                if response == "speech" {
                    for db in [-23, -24, -25, -21] {
                        writeln!(stream, "data: {{\"rmsDb\":{db}}}\n").unwrap();
                        thread::sleep(std::time::Duration::from_millis(32));
                    }
                    thread::sleep(std::time::Duration::from_millis(900));
                    writeln!(stream, "data: {{\"rmsDb\":-85}}\n").unwrap();
                } else {
                    write!(stream, "{response}").unwrap();
                }
                levels = Some(stream);
                continue;
            }
            let reply = if route == START.0 {
                assert_eq!(headers["content-type"], "application/json");
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                    json!({"source":"Flow"})
                );
                json!({"id":47,"ownerToken":token('b'),"sampleRate":16000}).to_string()
            } else {
                assert!(body.is_empty());
                response.to_string()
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
