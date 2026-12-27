use super::{INSTRUCTIONS, LIMIT, TIMEOUT, check, schema};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};
use ureq::Agent;

pub(super) fn request(
    endpoint: &str,
    data: String,
    png: Option<&str>,
    cancelled: &Arc<AtomicBool>,
) -> Result<String> {
    let (port, model) = endpoint.split_once('/').context("Use local:PORT/MODEL")?;
    let port = port.parse::<u16>().context("Invalid local port")?;
    ensure!(
        port != 0
            && !model.trim().is_empty()
            && model.len() <= 256
            && !model.contains(char::is_control),
        "Invalid local provider"
    );
    let content = if let Some(image) = png {
        json!([{"type":"text","text":data},{"type":"image_url","image_url":{"url":format!("data:image/png;base64,{image}")}}])
    } else {
        Value::String(data)
    };
    let body = json!({
        "model":model,"temperature":0,"stream":false,
        "messages":[{"role":"system","content":INSTRUCTIONS},{"role":"user","content":content}],
        "response_format":{"type":"json_schema","json_schema":{"name":"step","strict":true,"schema":schema()}}
    });
    check(cancelled)?;
    // ureq blocks during inference. A stopped task drops the receiver immediately.
    // The single outstanding HTTP exchange is deadline-bound and cannot dispatch.
    let (tx, rx) = mpsc::sync_channel(1);
    let running = Arc::clone(cancelled);
    thread::Builder::new().spawn(move || {
        let _ = tx.send(exchange(port, body, &running));
    })?;
    loop {
        check(cancelled)?;
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => bail!("Local planner disconnected"),
        }
    }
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
    ensure!(
        response.status().as_u16() == 200,
        "Local planner failed (HTTP {})",
        response.status().as_u16()
    );
    let reply: Value = response
        .into_body()
        .with_config()
        .limit(LIMIT)
        .read_json()
        .map_err(|_| anyhow!("Invalid or oversized local planner response"))?;
    let choices = reply["choices"]
        .as_array()
        .filter(|a| a.len() == 1)
        .context("Expected one planner reply")?;
    let choice = &choices[0];
    ensure!(
        choice.get("finish_reason").is_none_or(|v| v == "stop")
            && choice["message"]["tool_calls"].is_null(),
        "Incomplete planner reply"
    );
    choice["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .context("Missing planner reply")
}
