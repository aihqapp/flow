use super::*;
use serde_json::json;
use std::io::Write;
#[path = "fixture.rs"]
mod fixture;
use fixture::*;

fn client(port: u16, version: &str, bearer: &str) -> Result<Hex> {
    let dir = tempfile::tempdir()?;
    #[cfg(windows)]
    crate::private_fs::protect(dir.path())?;
    #[cfg(windows)]
    let mut file = tempfile::Builder::new().make_in(dir.path(), crate::private_fs::create_new)?;
    #[cfg(unix)]
    let mut file = tempfile::NamedTempFile::new_in(dir.path())?;
    write!(
        file,
        "{}",
        json!({
            "port": port, "token": bearer, "apiVersion": version, "pid": std::process::id(),
        })
    )?;
    Hex::from_file(file.path())
}

fn simulate(script: &'static [Exchange], run: impl FnOnce(Hex)) {
    simulate_with_stop(script, |hex, _| run(hex))
}

fn simulate_with_stop(
    script: &'static [Exchange],
    run: impl FnOnce(Hex, std::sync::mpsc::Receiver<()>),
) {
    with_host(script, |directory, stop| {
        let hex = Hex::from_file(&directory.join("local-api.json")).unwrap();
        assert!(hex.agent.config().proxy().is_none());
        run(hex, stop);
    });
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
            assert_eq!(error.to_string(), "Flow engine request failed (HTTP 503)");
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
        &[HEALTH, CAPS, START, (fixture::FINISH.0, 0, ""), CANCEL],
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
        json!({"port":42,"apiVersion":API,"token":token('a'),"pid":std::process::id()})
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
