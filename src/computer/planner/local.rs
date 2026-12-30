use super::{INSTRUCTIONS, TIMEOUT, chat, check, schema};
use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::AtomicBool};
use ureq::Agent;

pub(crate) fn parse(endpoint: &str) -> Result<(u16, &str)> {
    let (port, model) = endpoint
        .split_once('/')
        .context("Enter PORT/MODEL for the local model.")?;
    let port = port.parse::<u16>().context("Invalid local port")?;
    ensure!(
        port != 0
            && !model.trim().is_empty()
            && model.len() <= 256
            && !model.contains(char::is_control),
        "Invalid local provider"
    );
    Ok((port, model))
}

pub(super) fn request(
    endpoint: &str,
    data: String,
    png: Option<&str>,
    cancelled: &Arc<AtomicBool>,
) -> Result<String> {
    structured(endpoint, data, png, cancelled, INSTRUCTIONS, schema())
}

pub(super) fn structured(
    endpoint: &str,
    data: String,
    png: Option<&str>,
    cancelled: &Arc<AtomicBool>,
    instructions: &str,
    format: Value,
) -> Result<String> {
    let (port, model) = parse(endpoint)?;
    let content = if let Some(image) = png {
        json!([{"type":"text","text":data},{"type":"image_url","image_url":{"url":format!("data:image/png;base64,{image}")}}])
    } else {
        Value::String(data)
    };
    let mut body = chat::payload(model, content, instructions, format);
    body["temperature"] = json!(0);
    chat::cancellable(cancelled, move |running| exchange(port, body, running))
}

fn exchange(port: u16, body: Value, cancelled: &AtomicBool) -> Result<String> {
    let agent: Agent = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    check(cancelled)?;
    let response = agent
        .post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .send_json(body)
        .map_err(|_| anyhow!("Local planner unavailable or timed out"))?;
    chat::reply(response, "Local")
}
