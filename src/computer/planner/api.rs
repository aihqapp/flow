//! Text-only planning with the personal API key for one reviewed HTTPS host.
use super::{TIMEOUT, chat, check};
use crate::computer::byok::Endpoint;
use anyhow::{Result, anyhow, ensure};
use serde_json::Value;
use std::sync::{Arc, atomic::AtomicBool};
use ureq::{
    Agent, Body,
    http::{HeaderValue, Request, Response, header::AUTHORIZATION},
    tls::{RootCerts, TlsConfig, TlsProvider},
};

pub(super) fn structured(
    endpoint: &str,
    data: String,
    cancelled: &Arc<AtomicBool>,
    instructions: &str,
    format: Value,
) -> Result<String> {
    let api = Endpoint::parse(endpoint)?;
    let body = chat::payload(api.model(), Value::String(data), instructions, format);
    chat::cancellable(cancelled, move |running| {
        check(running)?;
        let key = api.key()?;
        // Keychain may block. A cancellation during that time must prevent the POST.
        check(running)?;
        exchange(&api, body, &key, |req| agent().run(req))
    })
}

fn agent() -> Agent {
    Agent::config_builder()
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into()
}

fn exchange(
    api: &Endpoint,
    body: Value,
    key: &str,
    send: impl FnOnce(Request<String>) -> Result<Response<Body>, ureq::Error>,
) -> Result<String> {
    let mut auth =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| anyhow!("Invalid API key."))?;
    auth.set_sensitive(true);
    let request = Request::post(api.url())
        .header(AUTHORIZATION, auth)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .map_err(|_| anyhow!("Invalid planner request."))?;
    let response = send(request).map_err(|_| anyhow!("API planner unavailable or timed out."))?;
    let raw = chat::reply(response, "API")?;
    // Reject reflected keys even in escaped JSON strings. Return the original
    // document so the plan parser can still detect duplicate fields.
    let plan: Value =
        serde_json::from_str(&raw).map_err(|_| anyhow!("Invalid API planner response."))?;
    ensure!(
        plan.is_object() && !raw.contains(key) && !plan.to_string().contains(key),
        "Invalid API planner response."
    );
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FAKE_KEY: &str = "fixture-secret";

    fn reply(status: u16, data: impl ToString) -> Response<Body> {
        Response::builder()
            .status(status)
            .body(Body::builder().data(data.to_string().into_bytes()))
            .unwrap()
    }

    #[test]
    fn api_only_posts_schema_bound_text_to_the_reviewed_host() {
        let agent = agent();
        let config = agent.config();
        assert!(config.https_only());
        assert_eq!(config.max_redirects(), 0);
        assert!(config.proxy().is_none());
        assert_eq!(config.tls_config().provider(), TlsProvider::NativeTls);
        assert!(!config.tls_config().disable_verification());
        assert!(matches!(
            config.tls_config().root_certs(),
            RootCerts::PlatformVerifier
        ));
        assert_eq!(config.timeouts().global, Some(TIMEOUT));

        let api = Endpoint::parse("api.example.com/owner/model").unwrap();
        let schema = super::super::read::schema();
        let body = chat::payload(
            api.model(),
            json!("task and labels"),
            "instructions",
            schema.clone(),
        );
        let plan = r#"{"steps":[],"question":"Which setting?"}"#;
        let raw = exchange(&api, body, FAKE_KEY, |req| {
            assert_eq!(req.method(), "POST");
            assert_eq!(req.uri(), "https://api.example.com/v1/chat/completions");
            let auth = &req.headers()[AUTHORIZATION];
            assert!(auth.is_sensitive());
            assert!(auth == format!("Bearer {FAKE_KEY}").as_str());
            assert!(!format!("{req:?}").contains(FAKE_KEY));
            let body: Value = serde_json::from_str(req.body()).unwrap();
            assert_eq!(body["model"], "owner/model");
            assert_eq!(body["stream"], false);
            assert_eq!(body["messages"][1]["content"], "task and labels");
            assert_eq!(body["response_format"]["json_schema"]["strict"], true);
            assert_eq!(body["response_format"]["json_schema"]["schema"], schema);
            assert!(body.get("tools").is_none());
            Ok(reply(
                200,
                json!({"choices":[{"finish_reason":"stop","message":{"content":plan}}]}),
            ))
        })
        .unwrap();
        assert_eq!(raw, plan);
    }

    #[test]
    fn api_rejects_bad_responses_without_echo_or_retry() {
        let api = Endpoint::parse("api.example.com/owner/model").unwrap();
        for response in [
            Err(ureq::Error::Io(std::io::Error::other(FAKE_KEY))),
            Ok(reply(307, FAKE_KEY)),
            Ok(reply(401, FAKE_KEY)),
            Ok(reply(200, FAKE_KEY)),
            Ok(reply(200, "x".repeat(65537))),
            Ok(reply(200, json!({"choices":[]}))),
            Ok(reply(
                200,
                json!({"choices":[{"message":{"content":r#"{"question":"fixture\u002dsecret"}"#}}]}),
            )),
            Ok(reply(
                200,
                json!({"choices":[{"finish_reason":"length","message":{"content":"{}"}}]}),
            )),
            Ok(reply(
                200,
                json!({"choices":[{"message":{"content":"{}", "tool_calls":[]}}]}),
            )),
        ] {
            let error = exchange(&api, json!({}), FAKE_KEY, |_| response).unwrap_err();
            assert!(!format!("{error:#}").contains(FAKE_KEY));
        }
    }

    #[test]
    fn cancelled_api_never_reads_key_or_sends() {
        let error = structured(
            "api.example.com/model",
            "data".into(),
            &Arc::new(AtomicBool::new(true)),
            "instructions",
            json!({}),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Cancelled"));
    }
}
