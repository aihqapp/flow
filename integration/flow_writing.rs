// Local writing files are separate from Labs and never part of model input.
use super::*;
use controls::{ButtonKind, button, button_enabled, note};
use rune::{TextEdit, row};
use rune_kit::TextArea;
use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};

fn path(name: &str) -> io::Result<PathBuf> {
    let file = crate::app_paths::support_dir()
        .map_err(|_| io::Error::other("No profile"))?
        .join(name);
    if file.is_symlink() {
        return Err(io::Error::other("Unsupported file link"));
    }
    Ok(file)
}

pub(super) fn read<T: serde::de::DeserializeOwned + Default>(name: &str) -> io::Result<T> {
    match fs::read(path(name)?) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}
pub(super) fn save(name: &str, data: &impl serde::Serialize) -> io::Result<()> {
    crate::durable::write_private(&path(name)?, &serde_json::to_vec(data)?)
}

const PAD: &str = "scratchpad.json";
const LIMIT: usize = 5;
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Drafts {
    active: usize,
    tabs: Vec<String>,
}

#[derive(Default)]
pub(super) struct Scratchpad {
    drafts: Drafts,
    editor: TextEdit,
    loaded: bool,
    dirty: Option<Instant>,
    failed: bool,
    closing: bool,
}
impl Scratchpad {
    pub(super) fn load(&mut self) {
        if self.loaded {
            self.closing = false;
            return;
        }
        match read::<Drafts>(PAD) {
            Ok(mut data) if data.tabs.len() <= LIMIT && data.active < data.tabs.len().max(1) => {
                if data.tabs.is_empty() {
                    data.tabs.push(String::new());
                }
                self.editor = TextEdit::new(data.tabs[data.active].clone());
                self.drafts = data;
                self.loaded = true;
            }
            _ => self.loaded = false,
        }
    }
    fn snapshot(&mut self) -> bool {
        let Some(tab) = self.drafts.tabs.get_mut(self.drafts.active) else {
            return false;
        };
        if *tab == self.editor.text {
            return false;
        }
        tab.clone_from(&self.editor.text);
        self.closing = false;
        self.dirty = Some(Instant::now());
        true
    }
    pub(super) fn flush(&mut self) {
        self.snapshot();
        if self.dirty.is_none() {
            return;
        }
        self.failed = save(PAD, &self.drafts).is_err();
        if !self.failed {
            self.dirty = None;
        }
    }
    pub(super) fn poll(&mut self, tx: &mut Tx) -> bool {
        let changed = self.snapshot();
        if changed {
            tx.wake_after(Duration::from_secs(2));
        }
        if !self.failed
            && self
                .dirty
                .is_some_and(|at| at.elapsed() >= Duration::from_secs(2))
        {
            self.flush();
            return true;
        }
        changed
    }
    fn select(&mut self, index: usize) {
        self.snapshot();
        if index == self.drafts.tabs.len() && index < LIMIT {
            self.drafts.tabs.push(String::new());
        }
        let Some(next) = self.drafts.tabs.get(index) else {
            return;
        };
        self.editor = TextEdit::new(next.clone());
        self.drafts.active = index;
        self.closing = false;
        self.dirty = Some(Instant::now());
        self.flush();
    }
    fn close(&mut self) {
        self.snapshot();
        if !self.editor.text.is_empty() && !self.closing {
            self.closing = true;
            return;
        }
        let index = self.drafts.active;
        self.drafts.tabs.remove(index);
        self.editor = TextEdit::default();
        // Force select() to skip the previous editor when tabs shift.
        self.drafts.active = self.drafts.tabs.len();
        self.select(index.min(self.drafts.tabs.len().saturating_sub(1)));
    }
}

impl Drop for Scratchpad {
    fn drop(&mut self) {
        if self.loaded {
            self.flush();
        }
    }
}

pub(super) fn scratchpad(ui: &Ui, p: Paint) -> (Vec<El>, El) {
    let state = &ui.scratchpad;
    let mut content = controls::page(p, "scratchpad");
    if !state.loaded {
        return (
            vec![],
            content.child(note(
                "unavailable",
                "Couldn’t open Scratchpad. Existing drafts were left untouched.",
                p.muted(),
            )),
        );
    }
    let tabs = row()
        .key("tabs")
        .gap(6.0)
        .flex_wrap()
        .children(state.drafts.tabs.iter().enumerate().map(|(i, draft)| {
            let label: String = draft
                .trim()
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(22)
                .collect();
            let label = if label.is_empty() {
                format!("Draft {}", i + 1)
            } else {
                label
            };
            button(
                p,
                &format!("draft-{i}"),
                &label,
                if i == state.drafts.active {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                move |ui, _| ui.scratchpad.select(i),
            )
        }))
        .child(button_enabled(
            p,
            "add-draft",
            "New draft",
            ButtonKind::Secondary,
            state.drafts.tabs.len() < LIMIT,
            |ui, _| {
                ui.scratchpad.select(ui.scratchpad.drafts.tabs.len());
            },
        ));
    let editor = TextArea::new(&state.editor)
        .placeholder("Type or dictate…")
        .rows(13)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|ui: &mut Ui| &mut ui.scratchpad.editor)
        .build(p.k)
        .key(format!("scratch-{}", state.drafts.active));
    let has_text = !state.editor.text.trim().is_empty();
    let occupied =
        !ui.transform.source.text.is_empty() && ui.transform.source.text != state.editor.text;
    let actions = row()
        .key("actions")
        .gap(8.0)
        .flex_wrap()
        .child(button_enabled(
            p,
            "scratch-copy",
            "Copy",
            ButtonKind::Primary,
            has_text,
            |ui, tx| tx.copy(ui.scratchpad.editor.text.clone()),
        ))
        .child(button_enabled(
            p,
            "scratch-transform",
            "Open in Transforms",
            ButtonKind::Secondary,
            has_text && !occupied,
            |ui, tx| {
                if ui.transform.source.text.is_empty() {
                    ui.transform.source = TextEdit::new(ui.scratchpad.editor.text.clone());
                }
                if ui.transform.source.text == ui.scratchpad.editor.text {
                    ui.select_pane(Pane::Transforms, tx);
                }
            },
        ))
        .child(button(
            p,
            "scratch-close",
            if state.closing {
                "Delete draft"
            } else {
                "Close draft"
            },
            if state.closing {
                ButtonKind::Danger
            } else {
                ButtonKind::Secondary
            },
            |ui, _| ui.scratchpad.close(),
        ))
        .children(state.closing.then(|| {
            button(
                p,
                "scratch-cancel",
                "Keep draft",
                ButtonKind::Secondary,
                |ui, _| ui.scratchpad.closing = false,
            )
        }));
    content = content
        .child(tabs)
        .child(editor)
        .child(actions)
        .child(note(
            "status",
            if state.failed {
                "Couldn’t save. Copy this draft before quitting."
            } else if state.dirty.is_some() {
                "Saving on this Mac…"
            } else {
                "Drafts autosave on this Mac. Keep up to five open."
            },
            p.muted(),
        ))
        .children(state.failed.then(|| {
            button(p, "retry", "Retry save", ButtonKind::Secondary, |ui, _| {
                ui.scratchpad.flush()
            })
        }))
        .children(occupied.then(|| {
            note(
                "occupied",
                "Clear the current text in Transforms before opening another draft.",
                p.muted(),
            )
        }));
    (vec![], settings_body(p, "scratchpad-scroll", content))
}
