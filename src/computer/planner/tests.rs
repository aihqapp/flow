use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
};

fn observation() -> Value {
    json!({"window":{"bounds":{"width":500,"height":200},"title":"Practice","pid":7},
        "apps":[{"name":"Practice","pid":7}],
        "outline":[{"role":"AXButton","ref":"a","name":"Blue","enabled":true},
            {"ref":"b","name":"Green","enabled":false}],"history":[]})
}

#[test]
fn accepts_single_known_steps() {
    for step in [
        json!({"kind":"press","ref":"a"}),
        json!({"kind":"focus","pid":7}),
        json!({"kind":"key","text":"cmd+shift+z"}),
        json!({"kind":"scroll","x":-3}),
        json!({"kind":"drag","x":9,"y":10,"x2":499,"y2":199}),
        json!({"kind":"question","text":"Which?"}),
    ] {
        let valid = validate(&step.to_string(), &observation()).unwrap();
        assert_eq!(valid["kind"], step["kind"]);
        assert_eq!(valid.as_object().unwrap().len(), 8);
    }
}

#[test]
fn rejects_stale_ambiguous_or_unbounded_steps() {
    for msg in [
        r#"{"kind":"press","ref":"b"}"#,
        r#"{"kind":"press","ref":"c"}"#,
        r#"{"kind":"focus","pid":1}"#,
        r#"{"kind":"wait","kind":"done"}"#,
        r#"{"kind":"done"}"#,
        r#"{"kind":"click"}"#,
        r#"{"kind":"click","x":500,"y":100}"#,
        r#"{"kind":"drag","x2":-1}"#,
        r#"{"kind":"scroll","y":-2147483648}"#,
        r#"{"kind":"key","text":"cmd+k+enter"}"#,
        r#"{"kind":"wait","private":5}"#,
        r#"{"kind":"wait","text":"private"}"#,
        r#"{"kind":"shell","text":"private"}"#,
        r#"[{"kind":"wait"}]"#,
    ] {
        let err = validate(msg, &observation()).unwrap_err();
        assert!(!format!("{err:#}").contains("private"))
    }
}

fn fixture(status: &str, reply: &str) -> (String, thread::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = format!("local:{}/demo/model", listener.local_addr().unwrap().port());
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
    let server = thread::spawn(move || {
        let mut socket = BufReader::new(listener.accept().unwrap().0);
        let mut len = 0;
        for line in socket.by_ref().lines() {
            let header = line.unwrap().to_ascii_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(v) = header.strip_prefix("content-length: ") {
                len = v.parse().unwrap()
            }
        }
        let mut bytes = vec![0; len];
        socket.read_exact(&mut bytes).unwrap();
        socket.get_mut().write_all(response.as_bytes()).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    });
    (provider, server)
}

#[test]
fn local_vision() {
    let (provider, server) = fixture(
        "200 OK",
        &json!({"choices":[{"message":{"content":r#"{"kind":"press","ref":"a"}"#}}]}).to_string(),
    );
    let action = plan(
        &provider,
        "Press Blue",
        &observation(),
        Some("iVBORw0KGgo="),
        &std::sync::Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    assert_eq!(action["ref"], "a");
    let body = server.join().unwrap();
    assert_eq!(body["model"], "demo/model");
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,iVBORw0KGgo="
    );
}

#[test]
fn refuses_redirects_and_redacts_provider_errors() {
    let (provider, server) = fixture(
        "307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/private",
        "private",
    );
    let err = plan(
        &provider,
        "Press Blue",
        &observation(),
        None,
        &std::sync::Arc::new(AtomicBool::new(false)),
    )
    .unwrap_err();
    server.join().unwrap();
    assert!(err.to_string().contains("307"));
    assert!(!format!("{err:#}").contains("private"));
    for bad in [
        "local:123@outside/model",
        "local:0/model",
        "local:123/",
        "https://outside",
    ] {
        assert!(
            plan(
                bad,
                "test",
                &observation(),
                None,
                &std::sync::Arc::new(AtomicBool::new(false))
            )
            .is_err()
        );
    }
    assert!(
        plan(
            "codex",
            "test",
            &observation(),
            None,
            &std::sync::Arc::new(AtomicBool::new(true))
        )
        .unwrap_err()
        .to_string()
        .contains("Cancelled")
    );
}

#[test]
#[ignore = "uses installed Codex and account quota for synthetic data only"]
fn live_codex_synthetic_step() -> Result<()> {
    let reply = plan(
        "codex",
        "Press the Blue button once.",
        &observation(),
        None,
        &std::sync::Arc::new(AtomicBool::new(false)),
    )?;
    ensure!(
        reply["kind"] == "press" && reply["ref"] == "a",
        "Expected the synthetic Blue button"
    );
    Ok(())
}
