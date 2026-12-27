use super::*;
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

fn token(digit: char) -> String {
    format!("hex_{}", digit.to_string().repeat(64))
}

fn client(port: u16, version: &str, bearer: &str) -> Result<Hex> {
    let mut file = tempfile::NamedTempFile::new()?;
    write!(
        file,
        "{}",
        json!({
            "port": port, "token": bearer, "apiVersion": version, "pid": 42,
        })
    )?;
    Hex::from_file(file.path())
}

type Exchange = (&'static str, u16, &'static str);
const HEALTH: Exchange = (
    "GET /health",
    200,
    r#"{"version":"3.9.1","apiVersion":"2"}"#,
);
const CAPS: Exchange = (
    "GET /capabilities",
    200,
    r#"{"serviceCapture":true,"dictationPartials":true}"#,
);
const START: Exchange = ("POST /dictations", 201, "");
const CANCEL: Exchange = ("POST /dictations/47/cancel", 204, "");

fn simulate(script: &'static [Exchange], run: impl FnOnce(Hex)) {
    simulate_with_stop(script, |hex, _| run(hex))
}

fn simulate_with_stop(
    script: &'static [Exchange],
    run: impl FnOnce(Hex, std::sync::mpsc::Receiver<()>),
) {
    let (stop, interrupted) = std::sync::mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let hex = client(address.port(), API, &token('a')).unwrap();
    assert!(hex.agent.config().proxy().is_none());
    let server = thread::spawn(move || {
        let mut pending = None;
        for &(route, status, response) in script {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(CONTROL)).unwrap();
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
                route
                    .starts_with("POST /dictations/47/")
                    .then(|| token('b'))
            );
            let mut body = vec![
                0;
                headers
                    .get("content-length")
                    .map_or(0, |s| s.parse().unwrap())
            ];
            reader.read_exact(&mut body).unwrap();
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
    run(hex, interrupted);
    // Wake accept if the client skipped an expected exchange.
    let _ = std::net::TcpStream::connect(address);
    server.join().unwrap();
}

#[test]
fn authenticates_and_returns_only_the_raw_transcript() {
    simulate(
        &[
            HEALTH,
            CAPS,
            HEALTH,
            CAPS,
            START,
            ("POST /dictations/47/heartbeat", 204, ""),
            (
                "POST /dictations/47/finish",
                200,
                r#"{"transcript":"raw text","processed":"other","durationMs":20}"#,
            ),
        ],
        |hex| {
            let status = hex.status().unwrap();
            assert_eq!(status.version, "3.9.1");
            assert_eq!(status.api_version, API);
            assert!(status.service_capture && status.dictation_partials);
            let recording = hex.start().unwrap();
            recording.heartbeat().unwrap();
            assert_eq!(recording.finish().unwrap(), "raw text");
        },
    );
}

#[test]
fn cancels_the_owned_capture_on_request_or_drop() {
    simulate(
        &[HEALTH, CAPS, START, CANCEL, HEALTH, CAPS, START, CANCEL],
        |hex| {
            hex.start().unwrap().cancel().unwrap();
            drop(hex.start().unwrap());
        },
    );
}

#[test]
fn failed_finish_attempts_cancel_and_keeps_diagnostics_private() {
    simulate(
        &[
            HEALTH,
            CAPS,
            START,
            ("POST /dictations/47/finish", 503, "private data"),
            CANCEL,
        ],
        |hex| {
            let error = hex.start().unwrap().finish().unwrap_err();
            assert_eq!(error.to_string(), "Hex request failed (HTTP 503)");
        },
    );
}

#[test]
fn refuses_invalid_discovery_redirects_and_unavailable_capture() {
    assert!(client(42, "1", &token('a')).is_err());
    assert!(client(42, API, "bad\r\nheader").is_err());
    assert!(client(0, API, &token('a')).is_err());
    simulate(&[("GET /health", 307, "")], |hex| {
        assert!(hex.status().err().unwrap().to_string().contains("307"));
    });
    simulate(
        &[
            HEALTH,
            ("GET /capabilities", 200, r#"{"serviceCapture":false}"#),
        ],
        |hex| {
            assert!(
                hex.start()
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("does not offer")
            );
        },
    );
}

#[test]
fn stop_during_finish_cancels_only_our_capture_and_discards_late_text() {
    simulate_with_stop(
        &[
            HEALTH,
            CAPS,
            START,
            ("POST /dictations/47/finish", 0, ""),
            CANCEL,
        ],
        |hex, stop| {
            let recording = hex.start().unwrap();
            let start = std::time::Instant::now();
            let error = recording
                .finish_until(|| stop.try_recv().is_ok())
                .unwrap_err();
            assert_eq!(error.to_string(), "Cancelled");
            assert!(start.elapsed() < Duration::from_secs(2));
        },
    );
}

#[test]
fn accepts_newer_desktop_and_additive_v2_fields() {
    simulate(
        &[
            (
                "GET /health",
                200,
                r#"{"version":"3.10.0","apiVersion":"2","extra":true}"#,
            ),
            (
                "GET /capabilities",
                200,
                r#"{"serviceCapture":true,"newFeature":true}"#,
            ),
        ],
        |hex| {
            let status = hex.status().unwrap();
            assert_eq!(status.version, "3.10.0");
            assert!(status.service_capture);
            assert!(!status.dictation_partials);
        },
    );
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_and_group_readable_credentials() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let mut file = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    write!(
        file,
        "{}",
        json!({"port":42,"apiVersion":API,"token":token('a'),"pid":1})
    )
    .unwrap();
    assert!(Hex::from_file(file.path()).is_ok());
    let link = dir.path().join("link");
    symlink(file.path(), &link).unwrap();
    assert!(Hex::from_file(&link).is_err());
    file.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o640))
        .unwrap();
    assert!(Hex::from_file(file.path()).is_err());
}
