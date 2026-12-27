// Flow's additions to the settings window. Rune manages layout, hit testing,
// clipping and focus. A single native slot survives navigation between panes.
use super::*;
use controls::{ButtonKind, button, button_enabled, note};
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{TextEdit, col, el, row, text};
use rune_kit::TextArea;

unsafe extern "C" {
    fn flow_settings_backup(open: extern "C" fn(*const std::ffi::c_char));
    fn flow_show_workspace(mode: u8, slot: *mut std::ffi::c_void);
    fn flow_leave_workspace();
    fn flow_shutdown_workspace();
    fn flow_selection_capture(bytes: *mut u8, capacity: usize, token: *mut u64) -> usize;
    fn flow_selection_replace(token: u64, bytes: *const u8, length: usize) -> bool;
    fn flow_selection_clear(token: u64);
}

thread_local! {
    static HOST: rune::NativeView = rune::NativeView::new();
}

pub(super) fn workspace(pane: Pane) -> El {
    HOST.with(|host| {
        if let Ok(handle) = host.window_handle()
            && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
        {
            // SAFETY: Rune renders on the main thread and retains this NSView.
            // Swift mounts once per selection and never takes ownership of it.
            unsafe {
                flow_show_workspace(u8::from(pane == Pane::ComputerUse), appkit.ns_view.as_ptr());
            }
            host.set_occupied(true);
            el().key("flow-workspace")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .native_view(host)
        } else {
            text("This workspace needs a native macOS window.").key("flow-unavailable")
        }
    })
}

pub(super) fn leave() {
    // SAFETY: pane transitions and close run on Rune's main thread.
    unsafe { flow_leave_workspace() };
}

pub(super) fn close() {
    // SAFETY: the main thread disposes the view before the slot is released.
    unsafe { flow_shutdown_workspace() };
}

pub(super) fn labs_credit(p: Paint) -> El {
    credit(
        p,
        "These experiments come from Hex. Choose which ones to enable in Flow Voice.",
    )
}

pub(super) fn news_credit(p: Paint) -> El {
    credit(
        p,
        "These highlights come from Hex, the open-source project behind Flow Voice’s dictation, models, History, Meetings and Labs. Flow adds Ask, Computer Use, Pin and Transforms. Hex © 2026 Christopher Langton, MIT license.",
    )
}

fn credit(p: Paint, message: &str) -> El {
    row()
        .key("hex-credit")
        .center_y()
        .gap(8.0)
        .child(
            note("hex-attribution", message, p.muted())
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
        .child(button(
            p,
            "hex-source",
            "Hex on GitHub",
            ButtonKind::Secondary,
            |ui, _| {
                if ui.live()
                    && let Err(error) = crate::desktop::opencode_catalog::open_url(
                        "https://github.com/anomalyco/hex",
                    )
                {
                    ui.error = Some(format!("{error:#}"));
                }
            },
        ))
}

pub(super) fn available(feature: crate::labs::Feature) -> bool {
    feature.shipped() && feature.on_this_os() && feature.managed().is_none()
}

pub(super) fn lab(p: Paint, key: &str, label: &str, feature: crate::labs::Feature) -> El {
    button(p, key, label, ButtonKind::Secondary, move |ui, tx| {
        labs::reveal_card(ui, labs::Lab::Feature(feature), tx);
    })
}

pub(super) fn styles(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    use crate::labs::Feature;
    let mut content = col().key("writing-style").gap(10.0);
    if available(Feature::DictationStyle) {
        content = content.child(controls::toggle_row(
            p,
            "enable-style",
            "Global dictation style",
            Some("Choose Polished, Casual, Notes or Verbatim. Hex formats the text on this Mac."),
            ui.settings.labs.dictation_style,
            |ui| labs::flip(ui, labs::Lab::Feature(Feature::DictationStyle)),
        ));
        if ui.settings.labs.dictation_style {
            content = content.child(output::dictation_style(ui, p, layer));
        }
    }
    content
}

pub(super) fn writing(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> (Vec<El>, El) {
    let content = controls::page(p, "flow-writing")
        .child(styles(ui,p,layer))
        .child(controls::toggle_row(
            p, "enable-modes", "Edit writing rules by app",
            Some("Turn on Hex’s Modes editor to manage corrections, rewrite instructions and transformations for individual apps."),
            false, |ui| labs::flip(ui, labs::Lab::Feature(crate::labs::Feature::ModesEditor)),
        ))
        .child(note("output", "Output shows your active dictation rules. For a single rewrite, open Transforms.", p.muted()))
        .child(button(p, "show-output", "View output rules", ButtonKind::Secondary, |ui, tx| ui.select_pane(Pane::Output, tx)));
    (vec![], settings_body(p, "flow-writing-scroll", content))
}

#[derive(Default)]
pub(super) struct Transform {
    pub(super) source: TextEdit,
    pub(super) prompts: flow_prompts::Prompts,
    choice: usize,
    selection: Option<u64>,
    feedback: Option<&'static str>,
}

impl Transform {
    fn result(&self) -> String {
        if self.choice == CUSTOM {
            self.prompts.result(&self.source.text)
        } else {
            rewrite(self.choice, &self.source.text)
        }
    }

    pub(super) fn release(&mut self) {
        self.prompts.reset();
        if let Some(token) = self.selection.take() {
            // SAFETY: the main thread releases only this selection generation.
            unsafe { flow_selection_clear(token) };
        }
        self.feedback = None;
    }

    fn replace(&mut self) {
        let Some(token) = self.selection.take() else {
            return;
        };
        let output = self.result();
        if output.is_empty() {
            return;
        }
        // SAFETY: synchronous, borrowed UTF-8. Swift rechecks the original
        // app, field, selection, age and token before one editor write.
        let ok = unsafe { flow_selection_replace(token, output.as_ptr(), output.len()) };
        self.feedback = Some(if ok {
            "Replaced the original selection."
        } else {
            "Replacement unavailable. Check the original field. Your draft is still here."
        });
    }
}

pub(crate) fn capture_selection() -> Option<(u64, String)> {
    let mut bytes = vec![0u8; 48 * 1024];
    let mut token = 0;
    // SAFETY: Swift fills at most the supplied capacity during this menu action.
    let size = unsafe { flow_selection_capture(bytes.as_mut_ptr(), bytes.len(), &mut token) };
    if size == 0 || size > bytes.len() || token == 0 {
        return None;
    }
    bytes.truncate(size);
    Some((token, String::from_utf8(bytes).ok()?))
}

pub(crate) fn show_selection(ui: &mut Ui, tx: &mut Tx, selection: Option<(u64, String)>) {
    ui.close_dialogs();
    ui.select_pane(Pane::Transforms, tx);
    let state = &mut ui.transform;
    state.release();
    match selection {
        Some((token, source)) if state.source.text.is_empty() || state.source.text == source => {
            state.selection = Some(token);
            state.source = TextEdit::new(source);
            state.feedback = Some(
                "Review the result. Replace selection is available for two minutes while the original selection stays unchanged.",
            );
        }
        Some((token, _)) => {
            // SAFETY: discard the new capture without changing the existing draft.
            unsafe { flow_selection_clear(token) };
            state.feedback = Some(
                "This draft is still open. Copy or clear it before importing another selection.",
            );
        }
        None => {
            state.feedback = Some(
                "Select text in a supported editable field in another app, or paste your text here.",
            )
        }
    }
}

const CUSTOM: usize = 4;
const OPTIONS: &[&str] = &[
    "Lowercase",
    "No final period",
    "Bullets",
    "Jira draft",
    "Custom prompt",
];
fn rewrite(choice: usize, input: &str) -> String {
    use crate::personal_commands::apply_builtin_transformation;
    match choice {
        0 | 1 => {
            let id = if choice == 0 {
                "lowercase"
            } else {
                "no-trailing-punctuation"
            };
            apply_builtin_transformation(id, input).unwrap_or_else(|| input.to_owned())
        }
        _ => {
            let mut lines = input.lines().map(str::trim).filter(|s| !s.is_empty());
            let mut output = Vec::new();
            if choice == 3 {
                let Some(summary) = lines.next() else {
                    return String::new();
                };
                output.push(format!("Summary: {summary}"));
                if let Some(detail) = lines.next() {
                    output.push(format!("\nDescription:\n{detail}"));
                }
            }
            output.extend(lines.map(|s| format!("• {s}")));
            output.join("\n")
        }
    }
}

pub(super) fn transforms(ui: &Ui, p: Paint) -> (Vec<El>, El) {
    let state = &ui.transform;
    let result = state.result();
    let has_input = !result.trim().is_empty();
    let choices =
        row()
            .key("choices")
            .gap(8.0)
            .flex_wrap()
            .children(OPTIONS.iter().enumerate().map(|(index, label)| {
                let kind = if state.choice == index {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                button(p, &format!("choice-{index}"), label, kind, move |ui, _| {
                    if ui.transform.choice != index {
                        ui.transform.prompts.reset();
                    }
                    ui.transform.choice = index
                })
            }));
    let input = TextArea::new(&state.source)
        .placeholder("Enter text…")
        .rows(5)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|ui: &mut Ui| &mut ui.transform.source)
        .build(p.k)
        .key("flow-source");
    let preview = col()
        .key("preview")
        .gap(10.0)
        .child(lists::section_label(p, "preview-title", "Preview"))
        .child(
            text(if has_input {
                result
            } else {
                "Your result will appear here.".to_string()
            })
            .key("result")
            .font(p.k.ty.body)
            .color(if has_input { p.text() } else { p.muted() })
            .wrap(),
        );
    let actions = row()
        .key("rewrite-actions")
        .gap(10.0)
        .child(button_enabled(
            p,
            "copy-preview",
            "Copy result",
            ButtonKind::Primary,
            has_input,
            |ui, tx| {
                let text = ui.transform.result();
                if !text.is_empty() {
                    tx.copy(text);
                }
            },
        ))
        .children(state.selection.map(|_| {
            button_enabled(
                p,
                "replace-selection",
                "Replace selection",
                ButtonKind::Secondary,
                has_input,
                |ui, _| ui.transform.replace(),
            )
        }))
        .child(button(
            p,
            "clear-transform",
            if state.selection.is_some() {
                "Cancel"
            } else {
                "Clear"
            },
            ButtonKind::Secondary,
            |ui, _| {
                ui.transform.release();
                ui.transform.source = TextEdit::default();
            },
        ));
    let hint = state.feedback.unwrap_or("Use Transform selection in the menu bar, paste or dictate text. Preview a one-time change without changing your writing style.");
    let jira = "The first line is the summary. Add details below it. Nothing is sent to Jira.";
    let history =
        "Open a saved dictation from History. For custom modes, enable History actions in Labs.";
    let content = controls::page(p, "flow-transforms")
        .child(note("hint", hint, p.muted()))
        .child(input)
        .child(choices)
        .children((state.choice == CUSTOM).then(|| flow_prompts::controls_view(ui, p)))
        .children((state.choice == 3).then(|| note("jira-hint", jira, p.muted())))
        .child(preview)
        .child(actions)
        .children(available(crate::labs::Feature::HistoryActions).then(|| {
            col()
                .key("transform-history")
                .child(note("history-tip", history, p.muted()))
                .child(lab(
                    p,
                    "history-lab",
                    "Show History actions",
                    crate::labs::Feature::HistoryActions,
                ))
        }));
    (vec![], settings_body(p, "flow-transform-scroll", content))
}

// Called on the AppKit main thread after the Google sheet has closed.
// Accept local pane identifiers only. Never interpret a URI or a command.
extern "C" fn open_setup(key: *const std::ffi::c_char) {
    if key.is_null() {
        return;
    }
    // SAFETY: Swift supplies a NUL-terminated string valid for this call.
    let Ok(key) = (unsafe { std::ffi::CStr::from_ptr(key) }).to_str() else {
        return;
    };
    use crate::macos_rune::Workspace;
    match key {
        "ask" => Workspace::Ask.open(),
        "computer" => Workspace::ComputerUse.open(),
        "models" => Workspace::Models.open(),
        "meetings" => Workspace::Meetings.open(),
        _ if key.starts_with("labs.") => {
            if let Some(feature) = crate::labs::Feature::for_settings_key(key)
                && available(feature)
                && feature.settings_key() == key
            {
                Workspace::Lab(feature).open();
            }
        }
        _ => {}
    }
}

pub(super) fn pin_hint(p: Paint) -> El {
    col().key("flow-general").gap(10.0).child(note(
        "dictation-pin",
        "Start dictating in a text field. Hover over the Liquid Glass recording bar and click the pin to keep dictating there. Click again to unpin. You can also pin from the Flow Voice menu bar icon.",
        p.muted(),
    )).child(button(p, "flow-settings-backup", "Settings sync with Google…", ButtonKind::Secondary, |ui,_|{
        if ui.live() {
            // SAFETY: Rune invokes button callbacks on the main AppKit thread.
            unsafe {flow_settings_backup(open_setup)};
        }
    }))
}

pub(super) fn unpin(p: Paint) -> Option<El> {
    let name = crate::flow_pin::name()?;
    let title = format!("Unpin · {}", name.chars().take(15).collect::<String>());
    Some(
        button(p, "unpin", &title, ButtonKind::Secondary, |_, _| {
            if crate::flow_pin::name().is_some() {
                crate::flow_pin::toggle();
            }
        })
        .help(format!("Dictation is pinned to {name}. Click to unpin.")),
    )
}

pub(super) fn from_history(ui: &Ui, p: Paint, id: u64, words: &str) -> El {
    let draft = &ui.transform.source.text;
    if !draft.is_empty() && draft != words {
        return col()
            .key("transform-occupied")
            .gap(6.0)
            .child(note(
                "draft-warning",
                "Transforms has a different draft. Copy or clear it before opening this entry.",
                p.muted(),
            ))
            .child(button(
                p,
                "show-draft",
                "Review existing draft",
                ButtonKind::Secondary,
                |ui, tx| ui.select_pane(Pane::Transforms, tx),
            ));
    }
    let words = words.to_owned();
    button(
        p,
        "flow-transform-entry",
        "Open in Transforms",
        ButtonKind::Secondary,
        move |ui, tx| {
            if ui.history.selected != Some(id) {
                return;
            }
            if ui.transform.source.text.is_empty() {
                ui.transform.source = TextEdit::new(words.clone());
            }
            ui.select_pane(Pane::Transforms, tx);
        },
    )
}
