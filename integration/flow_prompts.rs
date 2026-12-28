// One explicit request per preview. The helper never receives a repo, target,
// Scratchpad library or any other prompt. Edits invalidate the previous answer.
use super::flow_panes::TransformChoice;
use super::*;
use crate::provider::Cli;
use controls::{ButtonKind, button, button_enabled};
use rune::{TextEdit, col, row, text};
use rune_kit::TextArea;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const FILE: &str = "transform-prompts.json";

struct Job {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Option<String>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

unsafe extern "C" {
    fn flow_provider_revision() -> u64;
    fn flow_prompt_revision() -> u64;
}

pub(super) fn provider_revision() -> u64 {
    // SAFETY: accessed only from Rune on the main thread.
    unsafe { flow_provider_revision() }
}

fn revision() -> u64 {
    // SAFETY: both the editor and the sync file replacement run on the main thread.
    unsafe { flow_prompt_revision() }
}

#[derive(Default)]
pub(super) struct Prompts {
    revision: u64,
    provider_revision: u64,
    provider: Option<Cli>,
    provider_available: bool,
    saved: BTreeMap<String, String>,
    loaded: bool,
    blocked: bool,
    // None is the Custom prompt editor. Built-in cards never replace
    // its unsaved draft. Only explicitly saved prompts go to disk and sync.
    active: Option<TransformChoice>,
    drafts: BTreeMap<Option<TransformChoice>, (TextEdit, TextEdit)>,
    editing: bool,
    name: TextEdit,
    body: TextEdit,
    status: Option<&'static str>,
    deleting: Option<String>,
    submitted: Option<(String, String)>,
    preview: Option<String>,
    job: Option<Job>,
}

impl Prompts {
    pub(super) fn provider_label(&self) -> &'static str {
        self.provider.map_or("AI", Cli::label)
    }
    pub(super) fn load(&mut self) {
        self.provider_revision = provider_revision();
        let selected = crate::provider::selected().ok();
        self.provider_available =
            selected.is_some_and(|cli| cli.rewrite() && cli.executable().is_ok());
        if selected != self.provider {
            self.reset();
            self.provider = selected;
        }
        if self.loaded && self.revision == revision() {
            return;
        }
        self.revision = revision();
        match super::flow_writing::read(FILE) {
            Ok(saved) => {
                if self.loaded && self.saved != saved {
                    self.status =
                        Some("Saved prompts synced. Select a prompt to open its latest version.");
                    self.deleting = None;
                }
                self.saved = saved;
                self.loaded = true;
                self.blocked = false;
            }
            Err(_) => {
                self.blocked = true;
                self.loaded = false;
            }
        }
    }
    pub(super) fn activate(&mut self, choice: TransformChoice, instructions: &'static str) {
        let key = (choice != TransformChoice::Custom).then_some(choice);
        if self.active == key {
            return;
        }
        self.drafts.insert(
            self.active,
            (
                std::mem::take(&mut self.name),
                std::mem::take(&mut self.body),
            ),
        );
        self.active = key;
        (self.name, self.body) = self.drafts.remove(&key).unwrap_or_else(|| {
            (
                TextEdit::new(key.map_or("", |choice| choice.label().0)),
                TextEdit::new(instructions.to_string()),
            )
        });
        self.editing = self.body.text != instructions;
    }

    fn select(&mut self, name: &str, body: &str) {
        self.reset();
        self.name = TextEdit::new(name.to_string());
        self.body = TextEdit::new(body.to_string());
    }
    pub(super) fn reset(&mut self) {
        self.job = None;
        self.preview = None;
        self.submitted = None;
        self.status = None;
        self.deleting = None;
    }
    pub(super) fn result(&self, source: &str) -> String {
        self.preview
            .as_ref()
            .filter(|_| self.matches(source))
            .cloned()
            .unwrap_or_default()
    }
    fn matches(&self, source: &str) -> bool {
        self.submitted
            .as_ref()
            .is_some_and(|(s, p)| s == source && *p == self.body.text)
    }
    fn store(&mut self, remove: bool) {
        if self.revision != revision() {
            self.load();
            return;
        }
        if !self.loaded {
            return;
        }
        let name = self.name.text.trim().to_owned();
        if remove && self.deleting.as_deref() != Some(&name) {
            self.deleting = Some(name);
            return;
        }
        let mut next = self.saved.clone();
        if remove {
            next.remove(&name);
        } else {
            next.insert(name, self.body.text.clone());
        }
        if super::flow_writing::save(FILE, &next).is_err() {
            self.status = Some("Couldn’t save prompts on this Mac.");
            return;
        }
        self.saved = next;
        self.deleting = None;
        if remove {
            self.select("", "");
        }
        self.status = Some(if remove {
            "Prompt deleted."
        } else {
            "Saved in Custom prompt."
        });
    }
    fn start(&mut self, source: &str, waker: Option<rune::Waker>) {
        self.reset();
        let Some(cli) = self.provider.filter(|cli| cli.rewrite()) else {
            self.status = Some("Choose a CLI in AI provider.");
            return;
        };
        let source = source.to_owned();
        let prompt = self.body.text.clone();
        self.submitted = Some((source.clone(), prompt.clone()));
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            result: rx,
            cancel: cancel.clone(),
        });
        std::thread::spawn(move || {
            let _ = tx.send(
                crate::flow_cli_routes::request(
                    cli,
                    &source,
                    &prompt,
                    None,
                    Duration::from_secs(95),
                    &cancel,
                )
                .ok(),
            );
            if let Some(wake) = waker {
                wake();
            }
        });
    }
    pub(super) fn poll(&mut self, source: &str) -> bool {
        if self.revision != revision() || self.provider_revision != provider_revision() {
            self.load();
            return true;
        }
        if self.submitted.is_some() && !self.matches(source) {
            self.reset();
            return true;
        }
        let Some(job) = &self.job else { return false };
        let reply = match job.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(reply) => reply,
            Err(_) => None,
        };
        self.job = None;
        self.preview = reply;
        if self.preview.is_none() {
            self.status = Some(
                "No preview. Check the selected CLI and its sign-in, then retry. Your text is unchanged.",
            );
        }
        true
    }
}

pub(super) fn controls_view(ui: &Ui, p: Paint) -> El {
    let state = &ui.transform.prompts;
    let source = &ui.transform.source.text;
    let custom = state.active.is_none();
    let editing = custom || state.editing;
    let name = state.name.text.trim();
    let valid = !state.body.text.trim().is_empty() && state.body.text.len() <= 8192;
    let exists = state.saved.contains_key(name);
    let can_save = state.loaded
        && valid
        && !name.is_empty()
        && name.chars().count() <= 48
        && !name.contains(char::is_control);
    let mut content = col().key("prompts").gap(8.0);
    if custom {
        content = content.child(
            row()
                .key("presets")
                .gap(6.0)
                .flex_wrap()
                .child(button(
                    p,
                    "new-prompt",
                    "New prompt",
                    ButtonKind::Secondary,
                    |ui, _| ui.transform.prompts.select("", ""),
                ))
                .children(state.saved.keys().enumerate().map(|(index, label)| {
                    let key = label.clone();
                    button(
                        p,
                        &format!("preset-{index}"),
                        label,
                        if label == name {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        },
                        move |ui, _| {
                            let state = &mut ui.transform.prompts;
                            if let Some(body) = state.saved.get(&key).cloned() {
                                state.select(&key, &body);
                            }
                        },
                    )
                })),
        );
    }
    if editing {
        let title = TextArea::new(&state.name)
            .placeholder("Prompt name")
            .rows(1)
            .width(None)
            .on_edit(|ui: &mut Ui| &mut ui.transform.prompts.name)
            .build(p.k)
            .key("prompt-name");
        let body = TextArea::new(&state.body)
            .placeholder("Rewrite instructions…")
            .rows(3)
            .width(None)
            .return_inserts_newline(true)
            .on_edit(|ui: &mut Ui| &mut ui.transform.prompts.body)
            .build(p.k)
            .key("prompt-body");
        content = content.child(title).child(body);
    }
    let actions = row()
        .key("prompt-actions")
        .gap(8.0)
        .flex_wrap()
        .children((!custom).then(|| {
            button(
                p,
                "edit-instructions",
                if editing {
                    "Hide instructions"
                } else {
                    "Edit instructions"
                },
                ButtonKind::Secondary,
                |ui, _| ui.transform.prompts.editing = !ui.transform.prompts.editing,
            )
        }))
        .children(editing.then(|| {
            button_enabled(
                p,
                "save-prompt",
                if exists {
                    "Update prompt"
                } else {
                    "Save prompt"
                },
                ButtonKind::Secondary,
                can_save,
                |ui, _| ui.transform.prompts.store(false),
            )
        }))
        .children((custom && exists).then(|| {
            button(
                p,
                "delete-prompt",
                if state.deleting.as_deref() == Some(name) {
                    "Confirm delete"
                } else {
                    "Delete prompt"
                },
                ButtonKind::Danger,
                |ui, _| ui.transform.prompts.store(true),
            )
        }))
        .child(if state.job.is_some() {
            button(
                p,
                "cancel-preview",
                "Cancel preview",
                ButtonKind::Secondary,
                |ui, _| ui.transform.prompts.reset(),
            )
        } else {
            button_enabled(
                p,
                "run-prompt",
                &format!("Preview with {}", state.provider_label()),
                ButtonKind::Primary,
                state.provider_available
                    && valid
                    && !source.trim().is_empty()
                    && source.len() <= 48 * 1024
                    && ui.live(),
                |ui, _| {
                    ui.transform
                        .prompts
                        .start(&ui.transform.source.text, ui.modes.waker.clone());
                },
            )
        });
    let hint = if state.blocked {
        Some("Couldn’t load saved prompts. The file is unchanged.")
    } else if state.job.is_some() {
        Some("Creating a preview…")
    } else if state.body.text.len() > 8192 || source.len() > 48 * 1024 {
        Some("Use up to 8 KB of instructions and 48 KB of text.")
    } else {
        state.status
    };
    content
        .child(
            text(if state.provider.is_some() && !state.provider_available {
                format!(
                    "{} is unavailable. Choose an installed CLI in AI provider.",
                    state.provider_label()
                )
            } else if state.provider.is_some() {
                format!(
                    "Preview sends the text and instructions to {}. The CLI may keep a copy.",
                    state.provider_label()
                )
            } else {
                "Choose a CLI in AI provider to preview a rewrite.".to_string()
            })
            .key("disclosure")
            .font(p.description())
            .color(p.muted())
            .wrap(),
        )
        .children(hint.map(|message| {
            text(message)
                .key("prompt-status")
                .font(p.description())
                .color(p.muted())
                .wrap()
        }))
        .child(actions)
}

#[cfg(test)]
mod tests {
    use super::{Prompts, TransformChoice};

    #[test]
    fn changing_cards_keeps_unsaved_instructions_separate_without_starting_a_job() {
        let mut prompts = Prompts::default();
        prompts.select("My draft", "Keep details");
        prompts.activate(TransformChoice::Polish, "Improve clarity");
        prompts.body.text.push_str(" and tone");
        prompts.activate(TransformChoice::Jira, "Draft an issue");
        assert_eq!(prompts.body.text, "Draft an issue");
        prompts.activate(TransformChoice::Custom, "");
        assert_eq!(prompts.name.text, "My draft");
        assert_eq!(prompts.body.text, "Keep details");
        prompts.activate(TransformChoice::Polish, "Improve clarity");
        assert_eq!(prompts.body.text, "Improve clarity and tone");
        assert!(prompts.editing);
        assert!(prompts.saved.is_empty());
        assert!(prompts.job.is_none() && prompts.submitted.is_none());
    }

    #[test]
    fn editing_either_input_invalidates_the_preview() {
        let mut prompts = Prompts::default();
        prompts.activate(TransformChoice::Simplify, "Simplify this");
        prompts.submitted = Some(("Some input".to_string(), prompts.body.text.clone()));
        prompts.preview = Some("Result".to_string());
        assert_eq!(prompts.result("Some input"), "Result");
        assert!(prompts.result("Different input").is_empty());
        prompts.body.text.push_str(" more");
        assert!(prompts.result("Some input").is_empty());
    }
}
