// Flow's additions to the settings window. Rune manages layout, hit testing,
// clipping and focus. A single native slot survives navigation between panes.
use super::*;
use controls::{ButtonKind, button, button_enabled, note};
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{TextEdit, col, el, row, text};
use rune_kit::TextArea;

unsafe extern "C" {
    fn flow_settings_backup(open: extern "C" fn(*const std::ffi::c_char));
    fn flow_show_workspace(
        mode: u8,
        slot: *mut std::ffi::c_void,
        grill_me: bool,
        hands_free: bool,
        microphone: *const u8,
        microphone_len: usize,
        avoid_bluetooth: bool,
    );
    fn flow_leave_workspace();
    fn flow_shutdown_workspace();
    fn flow_selection_capture(bytes: *mut u8, capacity: usize, token: *mut u64) -> usize;
    fn flow_selection_replace(token: u64, bytes: *const u8, length: usize) -> bool;
    fn flow_selection_clear(token: u64);
}

thread_local! {
    static HOST: rune::NativeView = rune::NativeView::new();
}

pub(super) fn workspace(ui: &Ui) -> El {
    HOST.with(|host| {
        if let Ok(handle) = host.window_handle()
            && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
        {
            let grill_me = ui.pane == Pane::Ask
                && ui.settings.labs.grill_me
                && available(crate::labs::Feature::GrillMe);
            let hands_free = ui.pane == Pane::Ask
                && ui.settings.labs.hands_free_conversation
                && available(crate::labs::Feature::HandsFreeConversation);
            let microphone = ui.settings.microphone.as_deref().unwrap_or_default();
            // SAFETY: Rune renders on the main thread and retains this NSView.
            // Swift borrows the view and copies the UTF-8 name before returning.
            unsafe {
                flow_show_workspace(
                    u8::from(ui.pane == Pane::ComputerUse),
                    appkit.ns_view.as_ptr(),
                    grill_me,
                    hands_free,
                    microphone.as_ptr(),
                    microphone.len(),
                    ui.settings.avoid_bluetooth_microphone,
                );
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
        "Many of these experiments come from Hex. Turn on the ones you want to try.",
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

pub(super) fn writing(ui: &Ui, p: Paint, _layer: &mut Vec<El>) -> (Vec<El>, El) {
    let content = controls::page(p, "flow-writing")
        .child(modes::flow_writing_styles::panel(ui, p, modes::Selection::Default))
        .child(controls::toggle_row(
            p, "enable-modes", "App and website rules",
            Some("Choose different styles, corrections and rewrites for individual apps or websites."),
            false, |ui| labs::flip(ui, labs::Lab::Feature(crate::labs::Feature::ModesEditor)),
        ))
        .child(button(p, "show-output", "Preview output", ButtonKind::Secondary, |ui, tx| {
            ui.select_pane(Pane::Output, tx);
        }));
    (vec![], settings_body(p, "flow-writing-scroll", content))
}

#[derive(Default)]
pub(super) struct Transform {
    pub(super) source: TextEdit,
    pub(super) prompts: flow_prompts::Prompts,
    choice: TransformChoice,
    ai_rewrite: bool,
    selection: Option<u64>,
    feedback: Option<&'static str>,
}

impl Transform {
    fn select(&mut self, choice: TransformChoice, use_ai_rewrite: bool) {
        let prompt = choice
            .instructions()
            .filter(|_| !choice.dual() || use_ai_rewrite);
        if self.choice == choice && self.ai_rewrite == prompt.is_some() {
            return;
        }
        // Changing a card never submits the source or an instruction.
        self.prompts.reset();
        self.choice = choice;
        self.ai_rewrite = prompt.is_some();
        if let Some(body) = prompt {
            self.prompts.activate(choice, body);
        }
    }

    fn result(&self) -> String {
        if self.ai_rewrite {
            self.prompts.result(&self.source.text)
        } else {
            self.choice.format(&self.source.text)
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TransformChoice {
    #[default]
    Lowercase,
    NoPeriod,
    List,
    Jira,
    Polish,
    Concise,
    Simplify,
    Professional,
    Prompt,
    Custom,
}

impl TransformChoice {
    const FORMATS: [Self; 4] = [Self::Lowercase, Self::NoPeriod, Self::List, Self::Jira];
    const REWRITES: [Self; 6] = [
        Self::Polish,
        Self::Concise,
        Self::Simplify,
        Self::Professional,
        Self::Prompt,
        Self::Custom,
    ];

    pub(super) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Lowercase => ("Lowercase", "Hello → hello"),
            Self::NoPeriod => ("No final period", "Done. → Done"),
            Self::List => ("Make a list", "Local or AI"),
            Self::Jira => ("Jira draft", "Local or AI"),
            Self::Polish => ("Polish", "Keep your voice"),
            Self::Concise => ("Make concise", "Cut repetition"),
            Self::Simplify => ("Simplify", "Use plain language"),
            Self::Professional => ("Professional", "Use a business tone"),
            Self::Prompt => ("Write a prompt", "Structure AI instructions"),
            Self::Custom => ("Custom prompt", "Use or save instructions"),
        }
    }

    fn dual(self) -> bool {
        matches!(self, Self::List | Self::Jira)
    }

    fn instructions(self) -> Option<&'static str> {
        Some(match self {
            Self::Lowercase | Self::NoPeriod => return None,
            Self::List => {
                "Turn the text into a bulleted list with one item per point. Preserve the original order and dependencies."
            }
            Self::Jira => {
                "Turn the text into a concise Jira issue. Give a summary, description and testable acceptance criteria. Use only facts supplied. Mark unknowns as open questions. Return plain text."
            }
            Self::Polish => {
                "Improve grammar, clarity and flow. Preserve the author's tone, meaning and details."
            }
            Self::Concise => {
                "Remove repetition and unnecessary words. Keep every fact, requirement and request."
            }
            Self::Simplify => {
                "Use plain language and short sentences. Explain complex phrases without losing precision."
            }
            Self::Professional => {
                "Use courteous, direct, professional language. Keep all facts and requests. Avoid jargon and unnecessary greetings."
            }
            Self::Prompt => {
                "Turn these notes into a clear prompt for an AI assistant. Include the goal, context, constraints and desired output where supplied. Keep all requirements. Do not perform the task or invent missing details."
            }
            Self::Custom => "",
        })
    }

    fn format(self, input: &str) -> String {
        use crate::personal_commands::apply_builtin_transformation;
        match self {
            Self::Lowercase | Self::NoPeriod => {
                let id = if self == Self::Lowercase {
                    "lowercase"
                } else {
                    "no-trailing-punctuation"
                };
                apply_builtin_transformation(id, input).unwrap_or_else(|| input.to_owned())
            }
            Self::Jira | Self::List => {
                let mut lines = input.lines().map(str::trim).filter(|s| !s.is_empty());
                let mut output = Vec::new();
                if self == Self::Jira {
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
            _ => String::new(),
        }
    }

    fn card(self, p: Paint, selected: bool) -> El {
        let (label, detail) = self.label();
        let c = p.k.c;
        col()
            .key(format!("transform-{self:?}"))
            .role("radio")
            .label(label)
            .description(detail)
            .checked(selected)
            .focusable(true)
            .focus_ring(2.0, 2.0, c.border_focus)
            .hover(c.hover)
            .press(c.pressed)
            .radius(p.k.radius.lg)
            .border(
                if selected { 1.5 } else { p.hair },
                if selected { p.accent() } else { c.border_muted },
            )
            .fill(if selected {
                p.k.alpha(p.accent(), 0.08)
            } else {
                c.surface_base
            })
            .w(146.0)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .px(10.0)
            .py(8.0)
            .gap(2.0)
            .on_press(move |ui: &mut Ui| {
                if ui.transform.choice != self {
                    ui.transform.select(self, false);
                }
            })
            .child(
                row()
                    .key("title")
                    .center_y()
                    .gap(3.0)
                    .child(
                        text(label)
                            .key("name")
                            .font(p.strong())
                            .color(p.text())
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .wrap()
                            .a11y_hidden(),
                    )
                    .children(selected.then(|| {
                        rune::icon(p.k.glyph.check_small, 14.0)
                            .color(p.accent())
                            .a11y_hidden()
                    })),
            )
            .child(
                text(detail)
                    .key("detail")
                    .font(p.description())
                    .color(p.muted())
                    .wrap()
                    .a11y_hidden(),
            )
    }
}

fn cards(
    p: Paint,
    state: &Transform,
    label: &str,
    choices: &[TransformChoice],
    columns: usize,
) -> El {
    let available =
        p.viewport.0 - super::sidebar::sidebar_width(p) - 2.0 * controls::page_edge(p) - 8.0;
    let columns = if available < 292.0 {
        1
    } else if available < columns as f32 * 146.0 {
        2
    } else {
        columns
    };
    col()
        .key(label)
        .gap(6.0)
        .child(lists::section_label(p, "heading", label))
        .children(choices.chunks(columns).enumerate().map(|(i, items)| {
            row().key(format!("choices-{i}")).gap(8.0).children(
                items
                    .iter()
                    .map(|&choice| choice.card(p, state.choice == choice)),
            )
        }))
}

pub(super) fn transforms(ui: &Ui, p: Paint) -> (Vec<El>, El) {
    let state = &ui.transform;
    let provider = state.prompts.provider_label();
    let preview_title = if state.ai_rewrite {
        format!("{provider} preview")
    } else {
        "Local preview".to_string()
    };
    let result = state.result();
    let has_input = !result.trim().is_empty();
    let input = TextArea::new(&state.source)
        .placeholder("Enter text…")
        .rows(4)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|ui: &mut Ui| &mut ui.transform.source)
        .build(p.k)
        .key("flow-source");
    let preview = controls::card_surface(p, "preview")
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .child(lists::section_label(p, "preview-title", &preview_title))
        .child(
            text(if has_input {
                result
            } else if state.ai_rewrite {
                "Your preview will appear here.".to_string()
            } else {
                "Enter text above to see the result.".to_string()
            })
            .key("result")
            .font(p.k.ty.body)
            .color(if has_input { p.text() } else { p.muted() })
            .wrap(),
        );
    let actions = row()
        .key("rewrite-actions")
        .flex_wrap()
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
    let hint = state.feedback.unwrap_or(
        "Paste, dictate or use Transform selection in the menu bar for a one-time edit.",
    );
    let history = "Open a dictation in Transforms from History.";
    let content = controls::page(p, "flow-transforms")
        .gap(12.0)
        .child(row().key("transform-tools").center_y().gap(8.0).child(text(hint).key("hint").font(p.description()).color(p.muted()).wrap().min_w(0.0).grow(1.0).shrink()).child(button(p, "flow-ai-provider", "AI provider…", ButtonKind::Secondary, |ui, _| flow_header::open_provider(ui))))
        .child(input)
        .child(cards(p, state, "Quick formats", &TransformChoice::FORMATS, 4))
        .child(cards(p, state, &format!("Rewrite with {provider}"), &TransformChoice::REWRITES, 3))
        .children(state.choice.dual().then(|| {
            let draft = format!("Draft with {provider}");
            let organize = format!("Organize with {provider}");
            let labels = if state.choice == TransformChoice::Jira {
                ["Format locally", &draft]
            } else {
                ["Bullet each line", &organize]
            };
            row().key("processing").center_y().gap(12.0).flex_wrap()
                .child(text(state.choice.label().0).key("transform-name").font(p.strong()).color(p.text()))
                .child(controls::segmented(p, "transform-processing", &labels, usize::from(state.ai_rewrite), |ui, index| {
                    ui.transform.select(ui.transform.choice, index == 1);
                }))
        }))
        .children((state.choice == TransformChoice::Jira).then(|| {
            let copy = if state.ai_rewrite {
                "Includes a summary, description and acceptance criteria. Nothing is posted to Jira."
            } else {
                "First line for the summary, second for the description, then bullets. Nothing is posted to Jira."
            };
            text(copy).key("jira-hint").font(p.description()).color(p.muted()).wrap()
        }))
        .children(state.ai_rewrite.then(|| flow_prompts::controls_view(ui, p)))
        .child(preview.child(actions))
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

pub(super) fn open_account(ui: &mut Ui) {
    if ui.live() {
        // SAFETY: Rune invokes panel and menu callbacks on the main AppKit thread.
        unsafe { flow_settings_backup(open_setup) };
    }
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

#[cfg(test)]
mod transform_tests {
    use super::{Pane, TextEdit, Transform, TransformChoice as Choice};

    #[test]
    fn mixed_cards_start_local_and_never_copy_a_stale_result_to_ai_rewrite() {
        let input = "Fix voice input\n Reproduce on Mac\n\nAdd a regression test";
        let mut state = Transform {
            source: TextEdit::new(input.to_string()),
            ..Transform::default()
        };
        for (choice, expected) in [
            (
                Choice::List,
                "• Fix voice input\n• Reproduce on Mac\n• Add a regression test",
            ),
            (
                Choice::Jira,
                "Summary: Fix voice input\n\nDescription:\nReproduce on Mac\n• Add a regression test",
            ),
        ] {
            state.select(choice, false);
            assert_eq!(state.result(), expected);
            state.select(choice, true);
            assert!(state.ai_rewrite && state.result().is_empty());
            state.select(choice, false);
            assert_eq!(state.result(), expected);
            assert_eq!(state.source.text, input);
        }
    }

    #[test]
    fn every_preset_can_be_reviewed_before_preview_and_custom_starts_blank() {
        let mut state = Transform::default();
        state.source = TextEdit::new("A Sample.".to_string());
        assert_eq!(state.result(), "a sample.");
        state.select(Choice::NoPeriod, false);
        assert_eq!(state.result(), "A Sample");
        for choice in Choice::REWRITES {
            state.select(choice, false);
            assert!(state.ai_rewrite && state.result().is_empty());
            assert_eq!(
                choice.instructions().unwrap().is_empty(),
                choice == Choice::Custom
            );
        }
    }

    #[test]
    fn cards_open_the_local_or_editable_ai_rewrite_preview() {
        use super::super::accessibility_tests::runtime;
        use rune::accesskit::Action;

        let mut rt = runtime("history");
        rt.poll = None;
        rt.state.pane = Pane::Transforms;
        rt.state.transform.source = TextEdit::new("Meeting notes".to_string());
        rt.invalidate();
        rt.settle_all();
        rt.frame(0.0);
        let [x, y, width, _] = rt.presented("transform-Lowercase").unwrap().0;
        let [next_x, next_y, _, _] = rt.presented("transform-NoPeriod").unwrap().0;
        assert!(width > 100.0 && x + width <= next_x && (next_y - y).abs() < 1.0);
        for key in [
            "transform-Jira",
            "transform-Polish",
            "edit-instructions",
            "transform-Custom",
        ] {
            assert!(rt.accessibility_action(key, Action::Click, None), "{key}");
            rt.frame(0.0);
            rt.settle_all();
            rt.frame(0.0);
            match key {
                "transform-Jira" => {
                    assert_eq!(rt.state.transform.result(), "Summary: Meeting notes");
                    assert!(rt.find("transform-processing").is_some());
                    assert!(rt.find("run-prompt").is_none());
                }
                "transform-Polish" => {
                    assert!(rt.find("run-prompt").is_some());
                    assert!(rt.find("prompt-body").is_none());
                }
                _ => assert!(rt.find("prompt-body").is_some()),
            }
        }
    }
}
