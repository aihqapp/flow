//! Loopback and personal API plans use the same schema, size and cancellation limits.
use super::{LIMIT, check};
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

pub(super) fn payload(model: &str, content: Value, instructions: &str, format: Value) -> Value {
    json!({
        "model":model,"stream":false,
        "messages":[{"role":"system","content":instructions},{"role":"user","content":content}],
        "response_format":{"type":"json_schema","json_schema":{"name":"step","strict":true,"schema":format}}
    })
}

pub(super) fn cancellable(
    cancelled: &Arc<AtomicBool>,
    send: impl FnOnce(&AtomicBool) -> Result<String> + Send + 'static,
) -> Result<String> {
    check(cancelled)?;
    // ureq blocks during inference. A stopped task drops the receiver immediately.
    // The single outstanding HTTP exchange is deadline-bound and cannot dispatch.
    let (tx, rx) = mpsc::sync_channel(1);
    let running = Arc::clone(cancelled);
    thread::Builder::new().spawn(move || {
        let _ = tx.send(send(&running));
    })?;
    loop {
        check(cancelled)?;
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => bail!("Planner disconnected"),
        }
    }
}

pub(super) fn reply(response: ureq::http::Response<ureq::Body>, source: &str) -> Result<String> {
    ensure!(
        response.status().as_u16() == 200,
        "{source} planner failed (HTTP {})",
        response.status().as_u16()
    );
    let reply: Value = response
        .into_body()
        .with_config()
        .limit(LIMIT)
        .read_json()
        .map_err(|_| anyhow!("Invalid or oversized planner response"))?;
    let choices = reply["choices"]
        .as_array()
        .filter(|a| a.len() == 1)
        .context("Expected one planner reply")?;
    let choice = &choices[0];
    ensure!(
        reply["error"].is_null()
            && choice.get("finish_reason").is_none_or(|v| v == "stop")
            && choice["message"]["tool_calls"].is_null()
            && choice["message"]["function_call"].is_null()
            && choice["message"]["refusal"].is_null(),
        "Incomplete planner reply"
    );
    choice["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .context("Missing planner reply")
}
