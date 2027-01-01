//! Plan from the user's words only. The native host binds each operation to a
//! selected window and checks the entire proposal again before execution.
use super::words;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    steps: Vec<String>,
}

fn decode(raw: &str) -> Result<Value> {
    let proposal: Proposal = serde_json::from_str(raw).ok().context("Invalid workflow")?;
    ensure!((1..=8).contains(&proposal.steps.len()), "No complete plan");
    for step in &proposal.steps {
        ensure!(
            step.len() <= 512 && !step.chars().any(char::is_control) && !step.trim().is_empty(),
            "Invalid step"
        );
    }
    Ok(json!({"event":"workflow","steps":proposal.steps}))
}

pub(super) fn plan(goal: &str, share: bool) -> Result<Value> {
    ensure!(
        share && words(goal)?.len() <= 16384,
        "Review the instruction first"
    );
    let cli = crate::providers::reviewed(Some("codex"))?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = cancelled.clone();
    std::thread::spawn(move || {
        let _ = crate::input::read_line(1024).recv();
        stop.store(true, Ordering::Release);
    });
    let raw = crate::isolated::request_for(
        cli,
        "Translate only the user's requested tasks into ordered Windows steps. Each step is one of: Focus N, Maximize N, Restore N, Read window N, List controls in N, Find LABEL in N, Copy LABEL from N to LABEL in M. Copy replaces the entire destination field and may occur only once as the last step. N and M must be explicitly identified window numbers 1 through 8. Use the exact field names. Never infer extra actions. Return an empty steps array for unsupported, unclear or incomplete work. At most eight steps.",
        &json!({"goal":goal}).to_string(),
        json!({"type":"object","properties":{"steps":{"type":"array","items":{"type":"string"}}},"required":["steps"],"additionalProperties":false}),
        None,
        &cancelled,
    )?;
    crate::isolated::check(&cancelled)?;
    decode(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_extra_commands_and_missing_consent() {
        assert!(plan("read window 1", false).is_err());
        for bad in [
            r#"{"steps":[]}"#,
            r#"{"steps":["Focus 1\nClick Send"]}"#,
            r#"{"steps":["Focus 1"],"confirm":true}"#,
        ] {
            assert!(decode(bad).is_err());
        }
        assert_eq!(
            decode(r#"{"steps":["Focus 1","Restore 2"]}"#).unwrap()["steps"][1],
            "Restore 2"
        );
    }
}
