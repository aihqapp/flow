//! Shared actions for the content panel, including panes hosted in AppKit.
//! The header receives only a thumbnail and a fallback initial or status.
use super::{Paint, Pane, Ui, controls, flow_panes, icons, platform_settings};
use crate::app_settings::AppearanceTheme;
use rune::{Color, ColorScheme, El, Icon, Pixels, PopupItem, PopupMenu, Tx, el, icon, row, text};

unsafe extern "C" {
    fn flow_account_badge() -> u32;
    fn flow_account_photo_revision() -> u64;
    fn flow_account_photo(bytes: *mut u8, capacity: usize) -> usize;

    fn flow_provider_label(bytes: *mut u8, capacity: usize) -> usize;
    fn flow_ai_provider();
    fn flow_reply_voice();
}

const SIGNED_OUT: u32 = 0;
const LINKED: u32 = 1;
const ATTENTION: u32 = 2;
// Shared with the 42 pt Retina thumbnail in the native account sheet.
const PHOTO_SIDE: u32 = 84;

#[derive(Default)]
pub(super) struct Header {
    badge: u32,
    photo: Option<Pixels>,
    photo_revision: u64,
    scheme: ColorScheme,
    provider_revision: Option<u64>,
    provider: String,
}

impl Header {
    fn update_photo(&mut self, revision: u64, copy: impl FnOnce(&mut [u8]) -> usize) -> bool {
        if self.photo_revision == revision {
            return false;
        }
        self.photo_revision = revision;
        let mut rgba = vec![0; (PHOTO_SIDE * PHOTO_SIDE * 4) as usize];
        self.photo = (copy(&mut rgba) == rgba.len())
            .then(|| Pixels::from_rgba(PHOTO_SIDE, PHOTO_SIDE, rgba));
        true
    }
}

fn scheme(ui: &Ui) -> ColorScheme {
    let labs = &ui.settings.labs;
    if !labs.appearance || !crate::labs::Feature::Appearance.shipped() {
        return ColorScheme::System;
    }
    match labs.appearance_theme {
        AppearanceTheme::Light => ColorScheme::Light,
        AppearanceTheme::Dark => ColorScheme::Dark,
        AppearanceTheme::System => ColorScheme::System,
    }
}

pub(super) fn poll(ui: &mut Ui, tx: &mut Tx) -> bool {
    // Keep native Ask, Computer Use and attached sheets in step with Rune,
    // including after a Labs change or a Google settings restore.
    let next = scheme(ui);
    let header = &mut ui.flow_header;
    let mut changed = next != header.scheme;
    if changed {
        header.scheme = next;
        tx.set_color_scheme(next);
    }
    if !ui.live() || !ui.is_on_screen() {
        return changed;
    }
    let header = &mut ui.flow_header;
    // SAFETY: AppKit main thread. Both getters read the cached account.
    let (badge, revision) = unsafe { (flow_account_badge(), flow_account_photo_revision()) };
    changed |= header.badge != badge;
    header.badge = badge;
    changed |= header.update_photo(revision, |rgba| {
        // SAFETY: Swift synchronously copies at most this slice's length.
        unsafe { flow_account_photo(rgba.as_mut_ptr(), rgba.len()) }
    });
    if ui.pane == Pane::General && !ui.labs_open {
        // SAFETY: same main-thread poll. The first request starts asynchronous
        // discovery. Swift copies at most the supplied capacity before returning.
        let revision = super::flow_prompts::provider_revision();
        if header.provider_revision != Some(revision) {
            let mut buf = [0u8; 512];
            let len = unsafe { flow_provider_label(buf.as_mut_ptr(), buf.len()) };
            header.provider = buf
                .get(..len)
                .and_then(|b| std::str::from_utf8(b).ok())
                .filter(|s| !s.is_empty())
                .unwrap_or("Check providers")
                .to_owned();
            header.provider_revision = Some(revision);
            changed = true;
        }
    }
    changed
}

macro_rules! glyph {
    ($name:ident, $path:literal) => {
        static $name: Icon = Icon {
            name: concat!("flow-header-", stringify!($name)),
            view: 24.0,
            body: concat!("<path d=\"", $path, "\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"),
        };
    };
}
glyph!(MOON, "M20.6 14.1A9 9 0 0 1 9.9 3.4a9 9 0 1 0 10.7 10.7Z");
glyph!(
    SUN,
    "M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4M17.6 17.6 19 19M5 19l1.4-1.4M17.6 6.4 19 5"
);
glyph!(
    BELL,
    "M6 15V9a6 6 0 0 1 12 0v6l2 2H4ZM10 20a2.4 2.4 0 0 0 4 0"
);
glyph!(
    ACCOUNT,
    "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM5 20v-1a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v1"
);

fn action(p: Paint, key: &str, name: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .focus_ring(2.0, 0.0, p.k.c.border_focus)
        .size(32.0, 32.0)
        .center()
        .radius(16.0)
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
}

fn appearance(p: Paint) -> El {
    let (glyph, name, choice) = if p.k.dark {
        (&SUN, "Switch to light mode", AppearanceTheme::Light)
    } else {
        (&MOON, "Switch to dark mode", AppearanceTheme::Dark)
    };
    let enabled = flow_panes::available(crate::labs::Feature::Appearance);
    action(p, "flow-appearance", name)
        .child(icon(glyph, 20.0).color(p.text()).a11y_hidden())
        .disabled(!enabled)
        .on_press(move |ui: &mut Ui| {
            if enabled {
                ui.update(|settings| {
                    settings.labs.appearance = true;
                    settings.labs.appearance_theme = choice;
                });
            }
        })
}

fn account(p: Paint, header: &Header) -> El {
    let badge = header.badge;
    let name = match badge {
        SIGNED_OUT => "Sign in with Google",
        ATTENTION => "Check Google sign-in",
        _ => "Google account and sync",
    };
    let button = action(p, "flow-settings-backup", name).on_press(flow_panes::open_account);
    if badge == SIGNED_OUT {
        // Small windows keep the same touch target and accessibility name.
        return if p.viewport.0 >= 920.0 {
            button
                .w(76.0)
                .gap(4.0)
                .child(icon(&ACCOUNT, 18.0).color(p.text()).a11y_hidden())
                .child(
                    text("Sign in")
                        .font(p.strong())
                        .color(p.text())
                        .a11y_hidden(),
                )
        } else {
            button.child(icon(&ACCOUNT, 20.0).color(p.text()).a11y_hidden())
        };
    }
    let avatar = el().size(25.0, 25.0).radius(12.5).a11y_hidden();
    if badge != ATTENTION
        && let Some(photo) = &header.photo
    {
        return button.child(avatar.key("flow-account-photo").pixels(photo));
    }
    let ink = Color::srgb(0xffffff);
    let face = match badge {
        LINKED => icon(&ACCOUNT, 17.0).color(ink),
        ATTENTION => text("!").font(p.strong()).color(ink),
        _ => text(char::from_u32(badge).unwrap_or('G').to_string())
            .font(p.strong())
            .color(ink),
    };
    let fill = Color::srgb(if badge == ATTENTION {
        0x9b461c
    } else {
        0x005045
    });
    button.child(
        avatar
            .key("flow-account-fallback")
            .fill(fill)
            .center()
            .child(face),
    )
}

fn notifications(ui: &Ui, p: Paint) -> El {
    let access = platform_settings::permission_rows(ui).is_some();
    let issue = ui.error.is_some()
        || ui.connection_error.is_some()
        || ui
            .view
            .as_ref()
            .is_some_and(|v| v.operation_error.is_some());
    let google = ui.flow_header.badge == ATTENTION;
    let active = access || issue || google;
    let name = if active {
        "Notifications, action needed"
    } else {
        "Notifications"
    };
    action(p, "flow-notifications", name)
        .child(
            icon(&BELL, 20.0)
                .color(if active {
                    Color::srgb(if p.k.dark { 0xffa679 } else { 0xb5411e })
                } else {
                    p.text()
                })
                .a11y_hidden(),
        )
        .on_press(move |_: &mut Ui, tx: &mut Tx| {
            // A native popup also sits above the embedded SwiftUI panes.
            let mut menu = PopupMenu::new();
            if access {
                menu = menu.item(PopupItem::new("permissions", "Review required permissions"));
            }
            if issue {
                menu = menu.item(PopupItem::new(
                    "status",
                    "Check dictation status in General",
                ));
            }
            if google {
                menu = menu.item(PopupItem::new("account", "Check Google sign-in"));
            }
            if !active {
                menu = menu
                    .item(PopupItem::new("none", "No issues need your attention.").enabled(false));
            }
            tx.popup_menu(
                menu,
                "flow-notifications",
                |ui: &mut Ui, picked, tx| match picked {
                    Some("account") => flow_panes::open_account(ui),
                    Some("permissions" | "status") => {
                        ui.select_pane(Pane::General, tx);
                        tx.scroll_into_view(if picked == Some("permissions") {
                            "permissions"
                        } else {
                            "flow-general"
                        });
                    }
                    _ => {}
                },
            );
        })
}

pub(super) fn actions(ui: &Ui, p: Paint) -> El {
    row()
        .key("flow-header")
        .center_y()
        .gap(5.0)
        .child(appearance(p))
        .child(notifications(ui, p))
        .child(account(p, &ui.flow_header))
}

pub(super) fn open_provider(ui: &mut Ui) {
    if ui.live() {
        // SAFETY: the native sheet is presented on the AppKit main thread.
        unsafe { flow_ai_provider() };
    }
}

pub(super) fn general(ui: &Ui, p: Paint) -> El {
    let provider = match ui.flow_header.provider.as_str() {
        "" if ui.is_fixture() => "Codex · CLI default",
        "" => "Checking…",
        value => value,
    };
    let value = row()
        .key("selection")
        .center_y()
        .gap(6.0)
        .max_w((p.viewport.0 - super::sidebar::sidebar_width(p) - 70.0).clamp(120.0, 390.0))
        .child(
            text(provider)
                .key("provider-name")
                .font(p.label())
                .color(p.text())
                .shrink()
                .min_w(0.0)
                .truncate(),
        )
        .child(
            icon(&rune_theme_opencode::icons::CHEVRON_RIGHT, 16.0)
                .key("chevron")
                .color(p.muted()),
        )
        .a11y_hidden();
    let setting = controls::icon_row(
        p,
        "flow-ai-provider",
        &icons::SPARKLES_OUTLINE,
        "AI provider",
        None,
        value,
    )
    .role("button")
    .a11y_value(provider)
    .help("Choose a CLI, model and reasoning effort")
    .focusable(true)
    .focus_ring(2.0, 0.0, p.k.c.border_focus)
    .hover(p.k.c.hover)
    .press(p.k.c.pressed)
    .on_press(open_provider);
    let voice = controls::icon_row(
        p,
        "flow-reply-voice",
        &icons::SPEAKER,
        "Reply voice",
        Some("Choose an Apple voice or Kanti Tiny for spoken replies."),
        icon(&rune_theme_opencode::icons::CHEVRON_RIGHT, 16.0)
            .key("chevron")
            .color(p.muted())
            .a11y_hidden(),
    )
    .role("button")
    .focusable(true)
    .focus_ring(2.0, 0.0, p.k.c.border_focus)
    .hover(p.k.c.hover)
    .press(p.k.c.pressed)
    .on_press(|ui: &mut Ui| {
        if ui.live() {
            // SAFETY: Rune presents the Flow sheet on the AppKit main thread.
            unsafe { flow_reply_voice() };
        }
    });
    rune::col().key("flow-general").gap(10.0)
        .child(controls::card(p, "flow-provider-card", vec![setting, voice]))
        .child(controls::note("dictation-pin",
            "While recording, hover over the bar and click Pin to keep dictating in one field. You can also pin from the menu bar.",
            p.muted()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_ui::{
        MIN_WINDOW_SIZE, WINDOW_SIZE,
        accessibility_tests::{a11y_value, node, runtime},
    };
    use rune::accesskit::Action;

    #[test]
    fn photo_is_copied_once_per_revision_and_cleared_on_missing_or_incomplete_data() {
        let mut header = Header::default();
        assert!(!header.update_photo(0, |_| panic!("no photo yet")));
        for (revision, red) in [(1, 224), (2, 48)] {
            let rgba = [red, 42, 60, 255].repeat(84 * 84);
            assert!(header.update_photo(revision, |bytes| {
                bytes.copy_from_slice(&rgba);
                bytes.len()
            }));
            assert!(!header.update_photo(revision, |_| panic!("photo unchanged")));
            assert_eq!(header.photo.as_ref().unwrap().rgba(), rgba);
        }
        assert!(header.update_photo(3, |bytes| bytes.len() - 1));
        assert!(header.photo.is_none());
        assert!(header.update_photo(4, |_| 0));
        assert!(header.photo.is_none());
    }

    #[test]
    fn account_photo_preserves_the_button_and_never_masks_sign_in_or_reconnect() {
        let mut rt = runtime("mac-settings");
        rt.state.flow_header.update_photo(1, |bytes| {
            bytes.fill(255);
            bytes.len()
        });
        for (badge, label, visible) in [
            (LINKED, "Google account and sync", true),
            ('S' as u32, "Google account and sync", true),
            (ATTENTION, "Check Google sign-in", false),
            (SIGNED_OUT, "Sign in with Google", false),
        ] {
            rt.state.flow_header.badge = badge;
            rt.invalidate();
            rt.settle_all();
            rt.frame(0.0);
            assert_eq!(node(&rt, "flow-settings-backup")["name"], label);
            let photo = rt.presented("flow-account-photo");
            assert_eq!(photo.is_some(), visible);
            if let Some((rect, _)) = photo {
                assert_eq!(&rect[2..], &[25.0, 25.0]);
            }
        }
        rt.state.flow_header.badge = 'S' as u32;
        rt.state.flow_header.update_photo(2, |_| 0);
        rt.invalidate();
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.presented("flow-account-photo").is_none());
        assert!(rt.presented("flow-account-fallback").is_some());
    }

    #[test]
    fn appearance_saves_one_lab_change_and_honors_system_reset() {
        let mut rt = runtime("mac-settings");
        assert!(!rt.state.settings.labs.appearance);
        for (index, (label, choice, scheme)) in [
            (
                "Switch to light mode",
                AppearanceTheme::Light,
                ColorScheme::Light,
            ),
            (
                "Switch to dark mode",
                AppearanceTheme::Dark,
                ColorScheme::Dark,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(node(&rt, "flow-appearance")["name"], label);
            assert!(rt.accessibility_action("flow-appearance", Action::Click, None));
            rt.settle_all();
            rt.frame(0.0);
            assert!(rt.state.settings.labs.appearance);
            assert_eq!(rt.state.settings.labs.appearance_theme, choice);
            assert_eq!(rt.state.flow_header.scheme, scheme);
            assert_eq!(rt.state.saved, index + 1);
        }
        rt.state.settings.labs.appearance = false;
        rt.frame(0.0);
        assert_eq!(rt.state.flow_header.scheme, ColorScheme::System);
    }

    #[test]
    fn general_announces_selection_and_account_state_in_both_layouts() {
        let mut rt = runtime("mac-settings");
        for rows in [true, false] {
            rt.state.settings.labs.new_settings_window = rows;
            for (badge, label) in [
                (SIGNED_OUT, "Sign in with Google"),
                ('S' as u32, "Google account and sync"),
                (ATTENTION, "Check Google sign-in"),
            ] {
                rt.state.flow_header.badge = badge;
                rt.state.flow_header.provider = "Kiro CLI · CLI default".into();
                rt.invalidate();
                rt.settle_all();
                rt.frame(0.0);
                assert_eq!(node(&rt, "flow-settings-backup")["name"], label);
                assert_eq!(node(&rt, "flow-ai-provider")["name"], "AI provider");
                assert_eq!(node(&rt, "flow-reply-voice")["name"], "Reply voice");
                assert_eq!(
                    a11y_value(&rt, "flow-ai-provider").as_deref(),
                    Some("Kiro CLI · CLI default")
                );
            }
        }
    }

    #[test]
    fn every_pane_keeps_actions_at_the_right_even_on_setup_screens() {
        for rows in [true, false] {
            let mut rt = runtime("mac-local-build");
            rt.state.settings.labs.new_settings_window = rows;
            for size in [MIN_WINDOW_SIZE, WINDOW_SIZE] {
                rt.set_viewport(size, 2.0);
                for (pane, labs) in [
                    (Pane::Home, false),
                    (Pane::General, false),
                    (Pane::General, true),
                    (Pane::Transforms, false),
                    (Pane::History, false),
                    (Pane::Scratchpad, false),
                    (Pane::Modes, false),
                    (Pane::Meetings, false),
                    (Pane::Output, false),
                    (Pane::WhatsNew, false),
                    (Pane::Ask, false),
                    (Pane::ComputerUse, false),
                    #[cfg(hex_capture)]
                    (Pane::Annotate, false),
                ] {
                    rt.state.pane = pane;
                    rt.state.labs_open = labs;
                    rt.invalidate();
                    rt.settle_all();
                    rt.frame(0.0);
                    let rect = |key: &str| {
                        rt.presented(key)
                            .unwrap_or_else(|| panic!("{pane:?} missing {key}"))
                            .0
                    };
                    let [left, top, w, _] = rect("panel");
                    let mut edge = left;
                    for key in [
                        "flow-appearance",
                        "flow-notifications",
                        "flow-settings-backup",
                    ] {
                        let [x, y, width, height] = rect(key);
                        assert!(
                            x >= edge && y >= top && y + height <= top + 64.0 && width >= 30.0,
                            "{pane:?}, {key}, {size:?}: {x} {y} {width} {height}"
                        );
                        edge = x + width;
                    }
                    assert!(
                        edge <= left + w && edge >= left + w - 42.0,
                        "{pane:?} at {size:?} (labs={labs}) ended at {edge}, panel edge {}",
                        left + w
                    );
                    if labs {
                        let [x, y, width, height] = rect("labs-search");
                        let [ax, ay, _, h] = rect("flow-appearance");
                        assert!(x + width <= ax || y >= ay + h || y + height <= ay);
                    }
                }
            }
        }
    }
}
