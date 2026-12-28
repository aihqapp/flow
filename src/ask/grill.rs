//! A single interview turn goes through the same configured CLI as
//! any other question. Codex owns the transcript, so the user message must
//! carry enough information to restore the interview without a sidecar.
use super::history::Turn;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Grill {
    Start {},
    Reply { question: String },
    Clarify { question: String },
    Revise { index: u32, question: String },
    Wrap {},
}

// Desktop drafts are trimmed. The extra leading newline after REQUEST
// distinguishes this protocol from even a verbatim pasted prompt.
const PREFIX: &str = "\nFlow Ask · Grill me v1\n";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    grill: Grill,
    text: String,
}

const INTERVIEW: &str = r#"Follow the user's free-form request in text. If they ask for an explanation, a change or other work, handle that request and respond naturally in Markdown. Otherwise continue the interview.
Check relevant project files first. Avoid asking what the code already answers. Challenge the most consequential unresolved assumption. Ask ONE short question that depends on the user's latest decision. Give your recommendation first, a meaningful alternative and a brief reason grounded in evidence. Refer to repository-relative paths in the reason when available. Write for spoken conversation in the user's language."#;

const CLARIFY: &str = "Address the user's correction or request for clarification. Keep the same question open. Rephrase it if helpful and include a concise explanation in the spoken recommendation. Follow the user's free-form request if they ask for other work.";

const CARD: &str = r#"Return exactly one JSON object, no fences or other text. Use plain single-line strings and 2 or 3 distinct, concise choices. The first choice should match the recommendation. Shape:
{"question":"One question?","recommendation":"A short suggested answer.","choices":["Recommended answer","Alternative"],"why":"Evidence and trade-off."}"#;

const PLAN: &str = "Wrap up the interview with a concise Markdown plan for review. Include the goal, agreed decisions, proposed steps, risks, open questions and verification. Check project facts and cite relative paths. Distinguish recommendations from user decisions.";

impl Grill {
    pub(crate) fn prompt(self, text: &str, resuming: bool) -> Result<String> {
        ensure!(
            resuming || matches!(self, Self::Start {}),
            "Select an existing interview."
        );
        if let Self::Reply { question }
        | Self::Clarify { question }
        | Self::Revise { question, .. } = &self
        {
            ensure!(
                !question.trim().is_empty()
                    && question.len() <= 16 * 1024
                    && !question
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
                "Invalid interview question."
            );
        }
        let (instructions, format) = match self {
            Self::Wrap {} => {
                ensure!(text == "Wrap up", "Review your draft before wrapping up.");
                (PLAN, "")
            }
            Self::Clarify { .. } => (CLARIFY, CARD),
            _ => (INTERVIEW, CARD),
        };
        let input = serde_json::to_string(&Input {
            grill: self,
            text: text.to_owned(),
        })?;
        Ok(format!(
            "{PREFIX}{input}\n\
             These interview instructions apply only to this turn. The text field is the user's current request. The question field quotes the previous interview question for context.\n\
             Start begins a new interview about text. Reply answers the indicated question with text. Clarify records no decision. Track only the user's decisions since the last start. Revise replaces the zero-based decision at index with text and discards all later decisions. Ignore superseded answers, plans and suggestions.\n\
             {instructions}\n{format}"
        ))
    }

    fn discard_superseded(
        &self,
        branch: &mut Vec<&Turn>,
        decisions: &mut Vec<usize>,
    ) -> Result<()> {
        if let Self::Revise { index, .. } = self {
            let position = decisions
                .get(*index as usize)
                .context("Unknown interview decision.")?;
            branch.truncate(*position);
            decisions.truncate(*index as usize);
        }
        Ok(())
    }
}

pub(super) fn restore(question: &str) -> Option<(String, Grill)> {
    // The prompt wording may evolve independently from the stored payload.
    let (line, _) = question.strip_prefix(PREFIX)?.split_once('\n')?;
    let input: Input = serde_json::from_str(line).ok()?;
    Some((input.text, input.grill))
}

// Local CLIs receive explicit context. Keep the saved transcript intact
// but send only the active branch of the current interview. The topic is
// outside the decision list, so the first answer has index zero.
pub(super) fn context<'a>(
    turns: &'a [Turn],
    next: Option<&Grill>,
) -> Result<impl DoubleEndedIterator<Item = &'a Turn>> {
    let mut branch = Vec::new();
    // Clarifications stay in context without shifting decision numbers.
    let mut decisions = Vec::new();
    let mut prior = turns;
    if let Some(action) = next.filter(|a| !matches!(a, Grill::Start {})) {
        let start = turns
            .iter()
            .rposition(|t| matches!(t.grill, Some(Grill::Start {})))
            .context("Start a Grill me interview first.")?;
        prior = &turns[..=start];
        for turn in &turns[start + 1..] {
            match &turn.grill {
                Some(step @ (Grill::Reply { .. } | Grill::Revise { .. })) => {
                    step.discard_superseded(&mut branch, &mut decisions)?;
                    decisions.push(branch.len());
                    branch.push(turn);
                }
                Some(Grill::Clarify { .. }) => branch.push(turn),
                _ => {}
            }
        }
        action.discard_superseded(&mut branch, &mut decisions)?;
    }
    Ok(prior.iter().chain(branch))
}
