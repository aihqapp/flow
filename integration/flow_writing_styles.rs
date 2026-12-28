//! Writing styles uses the same choices and host matching as dictation.
//! The cards compare just the style step. Output previews a whole rule.
use super::*;
use crate::app_settings::DictationStyle;
use crate::dictation::modes::canonical_host;
use crate::labs::Feature;
use crate::rune_ui::{controls, flow_panes, labs};

const SAMPLE: &str = "Um, review the draft. Then send it.";

fn example(style: DictationStyle) -> String {
    crate::dictation::style::format(SAMPLE, style, "en")
}

pub(super) fn summary(settings: &AppSettings, current: &DictationMode) -> String {
    let targets = current
        .applications
        .iter()
        .cloned()
        .chain(
            current
                .browser_hosts
                .iter()
                .filter_map(|host| canonical_host(host)),
        )
        .collect::<Vec<_>>();
    let scope = if targets.is_empty() {
        "No apps or websites".into()
    } else {
        targets.join(", ")
    };
    if !settings.labs.dictation_style {
        return scope;
    }
    let style = current
        .flow_style
        .unwrap_or(settings.labs.dictation_style_choice);
    format!("{} · {scope}", tr(style.name()))
}

fn choose(ui: &mut Ui, selection: Selection, style: DictationStyle) {
    if !ui.settings.labs.dictation_style || !flow_panes::available(Feature::DictationStyle) {
        return;
    }
    if selection == Selection::Default {
        ui.update(|settings| {
            settings.labs.dictation_style_choice = style;
            // An imported override on the fallback mode would mask the Lab.
            settings.dictation_processing.default_mode.flow_style = None;
        });
    } else if ui.modes.selected == selection && ui.settings.labs.modes_editor {
        update_mode(ui, |mode| mode.flow_style = Some(style));
    }
}

fn tile(p: Paint, selection: Selection, style: DictationStyle, active: bool) -> El {
    let label = tr(style.name());
    let after = example(style);
    let c = &p.k.c;
    let mut title = row().key("heading").center_y().gap(4.0).child(
        text(label)
            .key("title")
            .font(p.strong())
            .color(p.text())
            .grow(1.0)
            .wrap(),
    );
    if active {
        title = title.child(
            rune::icon(&rune_theme_opencode::icons::CHECK_SMALL, 16.0)
                .key("check")
                .color(p.accent()),
        );
    }
    col()
        .key(format!("style-{}", style.name()))
        .role("radio")
        .label(label)
        .description(&after)
        .help(tr(style.hint()))
        .checked(active)
        .focusable(true)
        .focus_ring(2.0, 0.0, c.border_focus)
        .radius(p.k.radius.lg)
        .border(
            if active { 1.5 } else { p.hair },
            if active { p.accent() } else { c.border_muted },
        )
        .fill(if active {
            p.k.alpha(p.accent(), 0.08)
        } else {
            c.surface_base
        })
        .hover(c.hover)
        .press(c.pressed)
        .w(164.0)
        .grow(1.0)
        .shrink()
        .px(14.0)
        .py(12.0)
        .gap(6.0)
        .on_press(move |ui: &mut Ui| choose(ui, selection, style))
        .child(title.a11y_hidden())
        .child(
            text(after)
                .key("after")
                .font(p.description())
                .color(p.muted())
                .wrap()
                .a11y_hidden(),
        )
}

pub(in crate::rune_ui) fn panel(ui: &Ui, p: Paint, selection: Selection) -> El {
    let mut content = col().key("writing-style").gap(10.0);
    let Some(current) = mode(&ui.settings, selection) else {
        return content;
    };
    if !flow_panes::available(Feature::DictationStyle) {
        return content;
    }
    let prefs = &ui.settings.labs;
    let default = prefs.dictation_style_choice;
    let effective = current.flow_style.unwrap_or(default);
    let toggle = if selection == Selection::Default {
        controls::toggle_row(
            p,
            "enable-style",
            "Default style",
            Some("Format dictations on this Mac unless an app or website has its own style."),
            prefs.dictation_style,
            |ui| labs::flip(ui, labs::Lab::Feature(Feature::DictationStyle)),
        )
    } else if !prefs.dictation_style {
        return content.child(button(
            p,
            "style-off",
            "Set up default style",
            ButtonKind::Secondary,
            |ui, _| select_mode(ui, Selection::Default),
        ));
    } else {
        controls::toggle_row(
            p,
            "use-default",
            &format!("Use default ({})", tr(default.name())),
            Some("Choose a card to set a style just for this rule."),
            current.flow_style.is_none(),
            move |ui| {
                if ui.modes.selected == selection {
                    let default = ui.settings.labs.dictation_style_choice;
                    update_mode(ui, |mode| {
                        mode.flow_style = mode.flow_style.is_none().then_some(default)
                    });
                }
            },
        )
    };
    content = content.child(card(p, "style-control", vec![toggle]));
    if !prefs.dictation_style {
        return content;
    }
    content = content.child(
        text(format!("English example   “{SAMPLE}”"))
            .key("before")
            .font(p.description())
            .color(p.muted())
            .wrap(),
    );
    for (i, pair) in DictationStyle::ALL.chunks(2).enumerate() {
        content = content.child(
            row()
                .key(format!("styles-{i}"))
                .gap(10.0)
                .flex_wrap()
                .children(
                    pair.iter()
                        .map(|&style| tile(p, selection, style, style == effective)),
                ),
        );
    }
    content
}

// Share the processor's exact-host semantics. Save only the hostname, even
// when someone pastes a link containing a path or query string.
fn website(settings: &AppSettings, input: &str) -> Result<String, String> {
    let invalid = || "Enter a website such as docs.example.com.".to_owned();
    let host = canonical_host(input)
        .filter(|name| !name.is_empty() && !name.contains('*'))
        .ok_or_else(invalid)?;
    if input.contains('@')
        || input.contains("://")
            && !matches!(
                input
                    .trim()
                    .split_once("://")
                    .map(|(scheme, _)| scheme.to_lowercase())
                    .as_deref(),
                Some("http" | "https")
            )
    {
        return Err(invalid());
    }
    for rule in &settings.dictation_processing.modes {
        if rule
            .browser_hosts
            .iter()
            .any(|name| canonical_host(name).as_ref() == Some(&host))
        {
            return Err(format!("{host} already uses {}.", rule.name));
        }
    }
    Ok(host)
}

fn add_site(ui: &mut Ui) {
    if matches!(ui.modes.selected, Selection::Custom(_))
        && let Ok(host) = website(&ui.settings, &ui.modes.editor.website.text)
        && update_mode(ui, |mode| mode.browser_hosts.push(host))
    {
        ui.modes.editor.website.replace_text(String::new());
    }
}

pub(super) fn websites(ui: &Ui, p: Paint, current: &DictationMode) -> El {
    let input = &ui.modes.editor.website;
    let candidate = website(&ui.settings, &input.text);
    let mut view = col()
        .key("websites")
        .gap(6.0)
        .px(METRICS.row_px)
        .py(10.0)
        .child(text("Websites").font(p.row_title()).color(p.text()))
        .child(
            text("An exact website match takes priority over the browser’s rule.")
                .font(p.description())
                .color(p.muted())
                .wrap(),
        );
    if !current.browser_hosts.is_empty() {
        let mut chips = row().key("hosts").gap(4.0).flex_wrap();
        for (index, raw) in current.browser_hosts.iter().enumerate() {
            let host = canonical_host(raw).unwrap_or_else(|| "Invalid website".into());
            let remove = raw.clone();
            chips = chips.child(
                row()
                    .key(format!("host-{index}"))
                    .h(24.0)
                    .pl(8.0)
                    .gap(2.0)
                    .center_y()
                    .radius(p.k.radius.sm)
                    .fill(p.k.c.layer_02)
                    .child(
                        text(&host)
                            .key("name")
                            .font(p.k.ty.small_medium)
                            .color(p.text())
                            .max_w(200.0)
                            .truncate(),
                    )
                    .child(
                        remove_button(p, ControlSize::Small, move |ui| {
                            update_mode(ui, |mode| {
                                mode.browser_hosts.retain(|value| value != &remove)
                            });
                        })
                        .label(format!("Remove {host}")),
                    ),
            );
        }
        view = view.child(chips);
    }
    view = view.child(
        row()
            .key("new-website")
            .center_y()
            .gap(8.0)
            .child(
                TextInput::new(input)
                    .label("Website")
                    .placeholder("docs.example.com")
                    .width(None)
                    .on_edit(|ui: &mut Ui| &mut ui.modes.editor.website)
                    .build(p.k)
                    .key("website")
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .child(controls::button_enabled(
                p,
                "add-website",
                tr("Add"),
                ButtonKind::Secondary,
                candidate.is_ok(),
                |ui, _| add_site(ui),
            )),
    );
    if !input.text.trim().is_empty()
        && let Err(error) = candidate
    {
        view = view.child(
            text(error)
                .key("website-error")
                .font(p.description())
                .color(p.danger())
                .wrap(),
        );
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_ui::accessibility_tests::{node, runtime};

    fn click(rt: &mut rune::Runtime<Ui>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.settle_all();
        rt.frame(0.0);
    }

    #[test]
    fn the_same_sample_exposes_four_different_results() {
        assert_eq!(
            example(DictationStyle::Polished),
            "Review the draft. Then send it."
        );
        assert_eq!(
            example(DictationStyle::Casual),
            "review the draft. then send it"
        );
        assert_eq!(
            example(DictationStyle::Notes),
            "- Review the draft\n- Send it"
        );
        assert_eq!(example(DictationStyle::Verbatim), SAMPLE);
    }

    #[test]
    fn cards_use_the_lab_and_the_selected_rule_can_return_to_default() {
        let mut rt = runtime("modes");
        rt.update(|ui, _| {
            ui.settings.labs.modes_editor = true;
            ui.settings.labs.dictation_style = false;
            select_mode(ui, Selection::Default);
        });
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.find("style-Notes").is_none());
        click(&mut rt, "enable-style");
        assert!(rt.state.settings.labs.dictation_style);
        for style in DictationStyle::ALL {
            let key = format!("style-{}", style.name());
            assert_eq!(node(&rt, &key)["name"], tr(style.name()));
        }
        click(&mut rt, "style-Notes");
        assert_eq!(
            rt.state.settings.labs.dictation_style_choice,
            DictationStyle::Notes
        );
        click(&mut rt, "mode0");
        click(&mut rt, "style-Casual");
        assert_eq!(
            rt.state.settings.dictation_processing.modes[0].flow_style,
            Some(DictationStyle::Casual)
        );
        assert_eq!(
            rt.state.settings.labs.dictation_style_choice,
            DictationStyle::Notes
        );
        click(&mut rt, "use-default");
        let rule = &rt.state.settings.dictation_processing.modes[0];
        assert_eq!(rule.flow_style, None);
        assert!(summary(&rt.state.settings, rule).contains(tr("Notes")));
    }

    #[test]
    fn the_basic_editor_uses_the_same_style_without_enabling_modes() {
        let mut rt = runtime("modes");
        rt.update(|ui, _| {
            ui.settings.labs.modes_editor = false;
            ui.settings.labs.dictation_style = true;
        });
        rt.settle_all();
        rt.frame(0.0);
        click(&mut rt, "style-Verbatim");
        assert_eq!(
            rt.state.settings.labs.dictation_style_choice,
            DictationStyle::Verbatim
        );
        assert!(!rt.state.settings.labs.modes_editor);
        assert!(
            rt.state.settings.dictation_processing.modes[0]
                .flow_style
                .is_none()
        );
    }

    #[test]
    fn website_only_rules_show_and_store_the_canonical_host_once() {
        let mut rt = runtime("modes");
        rt.update(|ui, _| {
            ui.settings.labs.modes_editor = true;
            ui.settings.dictation_processing.modes[0]
                .applications
                .clear();
            ui.modes.editor.website = TextEdit::new("https://DOCS.example.com/path?q=extra");
        });
        rt.settle_all();
        rt.frame(0.0);
        click(&mut rt, "add-website");
        let settings = &rt.state.settings;
        let current = &settings.dictation_processing.modes[0];
        assert_eq!(current.browser_hosts, ["docs.example.com"]);
        assert!(summary(settings, current).contains("docs.example.com"));
        assert!(rt.state.modes.editor.website.text.is_empty());
        assert!(website(settings, "docs.example.com.").is_err());
        assert!(website(settings, "docs.example.com:8080").is_err());
        assert!(website(settings, "sub.docs.example.com").is_ok());
        assert!(website(settings, "*.example.com").is_err());
        assert!(website(settings, "example.com@elsewhere.example").is_err());
        assert!(website(settings, "bad host").is_err());
    }
}
