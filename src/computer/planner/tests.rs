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

#[cfg(feature = "computer-plans")]
mod switch_routes {
    use super::*;
    use crate::computer::plan::Selector;

    fn target() -> Selector {
        Selector {
            role: "switch".into(),
            name: "Sync".into(),
            within: Some("Work".into()),
        }
    }

    fn context() -> Value {
        json!({"controls":[
            {"role":"tab","name":"Preferences","enabled":true},
            {"role":"link","name":"Options","enabled":true},
            {"role":"switch","name":"PRIVATE","value":"PRIVATE","enabled":true},
            {"role":"tab","name":"Unavailable","enabled":false}
        ],"repair":false,"omitted":false})
    }

    #[test]
    fn compact_loopback_keeps_model_and_expands_exact_switch_locally() {
        let reply = r#"{"steps":[{"role":"tab","name":"Preferences"}],"question":""}"#;
        let (provider, server) = fixture(
            "200 OK",
            &json!({"choices":[{"message":{"content":reply}}]}).to_string(),
        );
        let raw = proposal(
            &provider,
            "Tell me if Sync within Work is on",
            &context(),
            Format::Switch(target()),
            None,
            &std::sync::Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let request = server.join().unwrap();
        assert_eq!(request["model"], "demo/model");
        assert!(!request.to_string().contains("PRIVATE"));
        assert!(!request.to_string().contains("Unavailable"));
        assert_eq!(
            request["response_format"]["json_schema"]["schema"],
            read::schema()
        );
        assert_eq!(request["response_format"]["json_schema"]["strict"], true);
        let plan: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(plan["steps"][0]["op"], "select");
        assert_eq!(plan["steps"][0]["expect"]["kind"], "selected");
        assert_eq!(plan["steps"][1]["op"], "read");
        assert_eq!(plan["steps"][1]["target"], json!(target()));
        assert_eq!(plan["steps"][1]["expect"]["kind"], "state");
        assert_eq!(plan["outcomes"], json!([{"step":2,"kind":"report_state"}]));
        assert!(reply.len() * 3 < raw.len());
    }

    #[test]
    fn compact_links_require_the_original_setting_to_appear() {
        let reply = r#"{"steps":[{"role":"link","name":"Options"}],"question":""}"#;
        let raw = read::expand(reply, &target(), &context()).unwrap();
        let plan: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(plan["steps"][0]["op"], "activate");
        assert_eq!(
            plan["steps"][0]["expect"],
            json!({"kind":"appeared","target":target()})
        );
        let question = read::expand(
            r#"{"steps":[],"question":"Which panel?"}"#,
            &target(),
            &context(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&question).unwrap(),
            json!({"version":1,"question":"Which panel?"})
        );
    }

    #[test]
    fn compact_observation_discloses_any_omission() {
        let mut kept = context();
        let mut expected =
            json!({"tabs":["Preferences"],"links":["Options"],"repair":false,"omitted":true});
        assert_eq!(read::observation(&kept), expected);
        kept["controls"].as_array_mut().unwrap().truncate(2);
        expected["omitted"] = json!(false);
        assert_eq!(read::observation(&kept), expected);
        kept["omitted"] = json!(true);
        expected["omitted"] = json!(true);
        assert_eq!(read::observation(&kept), expected);
    }

    #[test]
    fn compact_rejects_extra_fields_unknown_routes_and_edits() {
        for raw in [
            r#"{"steps":[],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences"}],"question":"Which?"}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences"}],"question":"","value":"on"}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences","name":"Preferences"}],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences","op":"set_state"}],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Unavailable"}],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences"},{"role":"tab","name":"Preferences"}],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences"},{"role":"tab","name":"Unseen"}],"question":""}"#,
            r#"{"steps":[{"role":"link","name":"Preferences"}],"question":""}"#,
            r#"{"steps":[{"role":"link","name":"Unknown"},{"role":"link","name":"Options"}],"question":""}"#,
            r#"{"steps":[{"role":"link","name":"Options"},{"role":"link","name":"OPTIONS"}],"question":""}"#,
            r#"{"steps":[{"role":"link","name":"Options"},{"role":"link","name":"https://fixture.invalid"}],"question":""}"#,
            r#"{"steps":[{"role":"link","name":"Options"},{"role":"tab","name":"Preferences"}],"question":""}"#,
            r#"{"steps":[{"role":"tab","name":"Preferences"},{"role":"link","name":"Other"}],"question":""}"#,
            r#"{"steps":[{"role":"switch","name":"Sync"}],"question":""}"#,
        ] {
            assert!(read::expand(raw, &target(), &context()).is_err(), "{raw}");
        }
        let raw = r#"{"steps":[{"role":"tab","name":"Preferences"}],"question":""}"#;
        let mut ambiguous = context();
        ambiguous["controls"]
            .as_array_mut()
            .unwrap()
            .push(json!({"role":"tab","name":"PREFERENCES","enabled":true}));
        assert!(read::expand(raw, &target(), &ambiguous).is_err());
        let two = r#"{"steps":[{"role":"link","name":"Options"},{"role":"link","name":"More"}],"question":""}"#;
        for enabled in [false, true] {
            let mut existing = context();
            existing["controls"]
                .as_array_mut()
                .unwrap()
                .push(json!({"role":"link","name":"More","enabled":enabled}));
            assert!(read::expand(two, &target(), &existing).is_err());
        }
        let mut repair = context();
        repair["repair"] = json!(true);
        repair["remaining_steps"] = json!(1);
        assert!(read::expand(raw, &target(), &repair).is_err());
    }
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
