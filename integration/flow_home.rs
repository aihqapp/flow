//! Home shows account-wide aggregates alongside a strictly local preview.
//! The bounded History search supplies only the rows, never the counts.
use super::controls::{self, ButtonKind, Paint, button};
use super::shortcut_mode::Trigger;
use super::{Pane, ShortcutTarget, Ui, icons, list_detail, settings, settings_body};
use crate::calendar::date::{LocalDate, local_date};
use crate::desktop::i18n::{clock_time, numbers};
use crate::flow_metrics::{self, Snapshot, Usage};
use crate::history::stats::{DayCount, local_day, time_saved_ms};
use crate::history::{History, HistoryEntry, HistoryRetention, now_ms};
use rune::{Color, El, Family, Icon, TextStyle, Tx, col, el, icon, row, text};

pub(super) static ICON: Icon = Icon {
    name: "flow-home",
    view: 16.0,
    body: r#"<path d="M2 7 8 2l6 5v6a1 1 0 0 1-1 1h-3V9.5H6V14H3a1 1 0 0 1-1-1z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

static PRIVACY: Icon = Icon {
    name: "home-privacy",
    view: 16.0,
    body: r#"<path d="M8 1.6 13 4v4c0 3-2 5-5 6.5C5 13 3 11 3 8V4zM6 8l1.4 1.4L10.5 6" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" stroke-linecap="round"/>"#,
};

#[derive(Default)]
pub(super) struct Home {
    key: Option<(Option<u64>, i64, HistoryRetention, u64)>,
    name: String,
    date: String,
    days: Vec<Day>,
    snapshot: Option<Snapshot>,
    retained_only: bool,
    hide_tip: bool,
    privacy_open: bool,
}

struct Day {
    label: String,
    count: u64,
    rows: Vec<Preview>,
}

struct Preview {
    id: u64,
    clock: String,
    snippet: String,
}

impl Home {
    pub(super) fn poll(
        &mut self,
        store: Option<&History>,
        retention: HistoryRetention,
        typing_wpm: u32,
    ) -> bool {
        let now = now_ms();
        let today = local_day(now);
        let store = store.filter(|_| !retention.is_off());
        let key = (
            store.map(History::revision),
            today,
            retention,
            flow_metrics::revision(),
        );
        if self.key == Some(key) {
            return false;
        }
        if self.key.is_none() {
            self.name = flow_metrics::first_name();
            self.hide_tip = flow_metrics::hidden();
        }
        self.key = Some(key);
        self.date = date_label(now);
        self.snapshot = flow_metrics::snapshot(today);
        self.retained_only = self.snapshot.is_none();
        self.days.clear();
        if let Some(store) = store {
            let stats = store.stats(typing_wpm);
            self.days = previews(today, &stats.daily, &store.search(""));
            if self.retained_only {
                self.snapshot = Some(Snapshot {
                    total: Usage {
                        words: stats.words,
                        dictations: stats.dictations,
                        audio_ms: stats.audio_ms,
                    },
                    today: flow_metrics::retained_today(store, today),
                    ..Default::default()
                });
            }
        }
        true
    }
}

fn date_label(ms: u64) -> String {
    let Some(date) = i64::try_from(ms).ok().and_then(local_date) else {
        return String::new();
    };
    format_date(date)
}

fn format_date(date: LocalDate) -> String {
    let weekdays = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!(
        "{} {} {}",
        weekdays[date.weekday()],
        date.day,
        months[(date.month - 1) as usize]
    )
}

// Use the daily counts even when a busy day spills past the search limit.
// Keep at most four groups and five short previews per group in memory.
fn previews(today: i64, counts: &[DayCount], entries: &[HistoryEntry]) -> Vec<Day> {
    // The stats Lab leaves its daily series empty for a new or cleared profile.
    if counts.is_empty() {
        return vec![Day {
            label: "Today’s dictations".into(),
            count: 0,
            rows: Vec::new(),
        }];
    }
    let mut rows = entries
        .iter()
        .filter(|entry| !entry.cancelled)
        .map(|entry| (local_day(entry.timestamp_ms), entry))
        .peekable();
    let mut result = Vec::new();
    for count in counts
        .iter()
        .rev()
        .filter(|d| d.day == today || d.dictations > 0)
        .take(4)
    {
        let mut group = Day {
            label: String::new(),
            count: count.dictations,
            rows: Vec::new(),
        };
        while let Some(&(day, entry)) = rows.peek() {
            if day < count.day {
                break;
            }
            rows.next();
            if day != count.day || group.rows.len() == 5 {
                continue;
            }
            let iso = crate::meeting::query::iso_local(entry.timestamp_ms);
            let part = |n| {
                iso.get(n..n + 2)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_default()
            };
            let snippet: String = entry.final_text.chars().take(160).collect();
            group.rows.push(Preview {
                id: entry.id,
                clock: clock_time(part(11), part(14)),
                snippet: snippet.split_whitespace().collect::<Vec<_>>().join(" "),
            });
            if group.rows.len() == 1 {
                group.label = date_label(entry.timestamp_ms);
            }
        }
        if count.day == today {
            group.label = "Today’s dictations".into();
        } else if count.day == today - 1 {
            group.label = "Yesterday".into();
        } else if group.rows.is_empty() {
            break;
        }
        result.push(group);
    }
    result
}

fn open_history(ui: &mut Ui, tx: &mut Tx, selected: Option<u64>) {
    // A stale text or capture filter can hide the chosen dictation.
    #[cfg(all(target_os = "macos", hex_capture))]
    super::history::unified::show_all(ui);
    #[cfg(not(all(target_os = "macos", hex_capture)))]
    {
        ui.history.search.clear();
        ui.history.selection.clear();
        ui.history.selected = None;
    }
    ui.select_pane(Pane::History, tx);
    if let Some(id) = selected {
        if ui.history.entries.iter().any(|entry| entry.id == id) {
            ui.history.selected = Some(id);
            ui.history.selection.select(&[id]);
            tx.scroll_into_view(format!("history-entry{id}"));
        }
    } else {
        tx.focus("history-search", true);
    }
}

fn preview(p: Paint, entry: &Preview) -> El {
    let id = entry.id;
    let c = p.k.c;
    row()
        .key(format!("home-entry{id}"))
        .role("button")
        .label(format!("{} · {}", entry.clock, entry.snippet))
        .help("Open in History")
        .focusable(true)
        .focus_ring(2.0, 0.0, c.border_focus)
        .hover(c.hover)
        .press(c.pressed)
        .radius(10.0)
        .center_y()
        .h(50.0)
        .px(15.0)
        .gap(12.0)
        .on_press(move |ui: &mut Ui, tx: &mut Tx| open_history(ui, tx, Some(id)))
        .child(
            text(entry.clock.clone())
                .key("time")
                .w(79.0)
                .font(p.tabular(p.k.ty.ui))
                .color(p.muted())
                .a11y_hidden(),
        )
        .child(
            text(entry.snippet.clone())
                .key("excerpt")
                .font(p.k.ty.body)
                .color(p.text())
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        )
}

fn day_group(p: Paint, day: &Day, index: usize) -> El {
    let count = numbers::grouped(day.count);
    let mut heading = row()
        .key("heading")
        .center_y()
        .gap(10.0)
        .child(
            text(day.label.clone())
                .key("day")
                .role("heading")
                .font(p.strong())
                .color(p.text())
                .shrink()
                .wrap(),
        )
        .child(
            text(if index == 0 {
                format!("{count} today")
            } else {
                count
            })
            .key("count")
            .font(p.meta())
            .color(p.muted()),
        );
    if index == 0 {
        heading = heading.child(el().grow(1.0)).child(list_detail::ghost_icon(
            p,
            "home-search",
            p.k.glyph.search,
            "Search history",
            |ui, tx| open_history(ui, tx, None),
        ));
    }
    let body = if day.rows.is_empty() {
        let message = if day.count == 0 {
            "No saved dictations today."
        } else {
            "See History for all dictations."
        };
        controls::card_surface(p, "entries")
            .padding(18.0)
            .child(text(message).font(p.k.ty.ui).color(p.muted()).wrap())
    } else {
        controls::card(
            p,
            "entries",
            day.rows.iter().map(|entry| preview(p, entry)).collect(),
        )
    };
    col()
        .key(format!("day-{index}"))
        .gap(10.0)
        .child(heading)
        .child(body.radius(15.0))
}

fn tint(p: Paint) -> Color {
    Color::srgb(if p.k.dark { 0x242220 } else { 0xfcf9f5 })
}

fn shortcut(ui: &Ui, p: Paint, width: f32) -> El {
    let mut tip = row()
        .key("home-shortcut")
        .center_y()
        .gap(10.0)
        .px(16.0)
        .py(14.0)
        .radius(15.0)
        .fill(tint(p))
        .child(icon(&icons::MIC, 17.0).color(p.muted()).a11y_hidden());
    if let Some(binding) = settings::binding(&ui.settings, ShortcutTarget::Dictation) {
        let parts = settings::shortcut_caps(binding, false);
        let (start, end) = match Trigger::of(&ui.settings) {
            Trigger::Hold | Trigger::HoldOrDoubleTap => ("Hold", "to dictate. Release to paste."),
            Trigger::Tap => ("Tap", "to dictate. Tap again to paste."),
            Trigger::DoubleTap => ("Double-tap", "to dictate. Tap again to paste."),
        };
        let mut body = row()
            .key("instruction")
            .gap(5.0)
            .center_y()
            .grow(1.0)
            .shrink()
            .min_w(0.0);
        if width < 370.0 || parts.len() > 3 {
            body = body.child(
                text(format!("{start} {} {end}", parts.join(" ")))
                    .font(p.k.ty.ui)
                    .color(p.text())
                    .shrink()
                    .wrap(),
            );
        } else {
            body = body
                .child(text(start).font(p.k.ty.ui).color(p.text()))
                .child(controls::keycaps(p, "keys", &parts))
                .child(text(end).font(p.k.ty.ui).color(p.text()).shrink().wrap());
        }
        tip = tip.child(body);
    } else {
        tip = tip
            .child(button(
                p,
                "home-general",
                "Set shortcut",
                ButtonKind::Secondary,
                |ui, tx| ui.select_pane(Pane::General, tx),
            ))
            .child(el().grow(1.0));
    }
    tip.child(list_detail::ghost_icon(
        p,
        "home-dismiss",
        p.k.glyph.close,
        "Dismiss dictation tip",
        |ui, _| {
            ui.history.home.hide_tip = true;
            flow_metrics::dismiss();
        },
    ))
}

fn feed(ui: &Ui, p: Paint, width: f32) -> El {
    let home = &ui.history.home;
    let mut body = col().key("home-feed").gap(26.0).min_w(0.0);
    if !home.hide_tip {
        body = body.child(shortcut(ui, p, width));
    }
    if ui.settings.history_retention.is_off() {
        return body
            .child(controls::note(
                "home-off",
                "History is off. New dictations won’t appear here or add to your totals.",
                p.muted(),
            ))
            .child(row().child(button(
                p,
                "home-retention",
                "History settings",
                ButtonKind::Secondary,
                |ui, tx| {
                    ui.select_pane(Pane::General, tx);
                    tx.scroll_into_view("history-retention-row");
                },
            )));
    }
    if home.days.is_empty() && home.key.is_some() {
        return body.child(controls::note(
            "home-unavailable",
            "History is unavailable.",
            p.muted(),
        ));
    }
    body.children(
        home.days
            .iter()
            .enumerate()
            .map(|(i, day)| day_group(p, day, i)),
    )
}

fn saved(usage: Usage, wpm: u32) -> (String, &'static str) {
    let ms = time_saved_ms(usage.words, usage.audio_ms, wpm);
    let minutes = ms.saturating_add(30_000) / 60_000;
    if minutes >= 90 {
        (format!("{:.1}", minutes as f64 / 60.0), "hrs saved")
    } else if ms > 0 && minutes == 0 {
        ("<1".to_owned(), "min saved")
    } else {
        (numbers::grouped(minutes), "min saved")
    }
}

fn number(p: Paint, value: String) -> El {
    let size = if value.len() > 9 { 20.0 } else { 26.0 };
    text(value)
        .key("value")
        .font(
            TextStyle::new(size, 400.0)
                .family(Family::Named("Georgia"))
                .lh(33.0),
        )
        .color(p.text())
        .shrink()
        .min_w(0.0)
        .wrap()
}

fn metric(p: Paint, key: &str, value: String, label: &str) -> El {
    row()
        .key(key)
        .center_y()
        .gap(8.0)
        .child(number(p, value))
        .child(
            text(label)
                .key("label")
                .mt(5.0)
                .font(p.k.ty.ui)
                .color(p.muted())
                .shrink()
                .wrap(),
        )
}

fn rule(p: Paint, key: &str) -> El {
    el().key(key)
        .h(p.hair)
        .fill(p.k.c.border_muted)
        .a11y_hidden()
}

fn summary(ui: &Ui, p: Paint) -> El {
    let home = &ui.history.home;
    let wpm = ui.settings.typing_wpm;
    let mut card = col()
        .key("home-summary")
        .fill(tint(p))
        .radius(17.0)
        .padding(20.0)
        .gap(16.0);
    if let Some(stats) = home.snapshot {
        let estimate = format!("Typing time at {wpm} words per minute minus speaking time.");
        let (total, total_unit) = saved(stats.total, wpm);
        let (today, today_unit) = saved(stats.today, wpm);
        let scope = if home.retained_only {
            "in History"
        } else {
            "total"
        };
        let words_label = if home.retained_only {
            "words in History"
        } else {
            "total words"
        };
        card = card
            .child(metric(
                p,
                "home-words",
                numbers::grouped(stats.total.words),
                words_label,
            ))
            .child(
                metric(p, "home-saved", total, &format!("{total_unit} {scope}"))
                    .help(estimate.clone()),
            )
            .child(metric(
                p,
                "home-today-words",
                numbers::grouped(stats.today.words),
                "words today",
            ))
            .child(
                metric(p, "home-today-saved", today, &format!("{today_unit} today")).help(estimate),
            );
    } else if home.key.is_some() {
        card = card.child(
            text("Usage totals are unavailable.")
                .font(p.k.ty.ui)
                .color(p.muted())
                .wrap(),
        );
    }
    let open = home.privacy_open;
    let chevron = if open {
        p.k.glyph.chevron_up
    } else {
        p.k.glyph.chevron_down
    };
    let privacy = row()
        .key("home-privacy")
        .role("button")
        .label("Privacy")
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, p.k.c.border_focus)
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .radius(6.0)
        .py(3.0)
        .center_y()
        .gap(7.0)
        .on_press(|ui: &mut Ui| ui.history.home.privacy_open = !ui.history.home.privacy_open)
        .child(icon(&PRIVACY, 16.0).color(p.muted()).a11y_hidden())
        .child(
            text("Privacy")
                .font(p.strong())
                .color(p.muted())
                .a11y_hidden(),
        )
        .child(icon(chevron, 14.0).color(p.muted()).a11y_hidden());
    card = card.child(rule(p, "privacy-rule")).child(privacy);
    if open {
        let details = if home.retained_only {
            "These totals come from History on this Mac."
        } else if home.snapshot.is_some_and(|s| s.synced) {
            "Google Sync saves your totals. Your dictation history and recordings stay on this Mac."
        } else {
            "Your usage totals stay on this Mac."
        };
        card = card.child(
            text(details)
                .key("home-scope")
                .font(p.description())
                .color(p.muted())
                .wrap(),
        );
    }
    card
}

pub(super) fn pane(ui: &Ui, p: Paint) -> (Vec<El>, El) {
    let history = button(
        p,
        "home-history",
        "View History",
        ButtonKind::Secondary,
        |ui, tx| ui.select_pane(Pane::History, tx),
    );
    let home = &ui.history.home;
    let headline = if home.name.trim().is_empty() {
        "Welcome back!".to_string()
    } else {
        format!("Welcome back {}!", home.name.trim())
    };
    let available =
        p.viewport.0 - super::sidebar::sidebar_width(p) - 8.0 - 2.0 * controls::page_edge(p);
    let header = col()
        .key("home-header")
        .gap(5.0)
        .child(
            text(headline)
                .key("home-title")
                .role("heading")
                .font(TextStyle::new(26.0, 650.0).lh(33.0).tracking(-0.45))
                .color(p.text())
                .wrap(),
        )
        .child(
            text(home.date.clone())
                .key("home-date")
                .font(p.k.ty.body)
                .color(p.muted()),
        );
    let content = if available >= 594.0 {
        let width = (available * 0.30).clamp(224.0, 260.0);
        row()
            .key("home-columns")
            .w_full()
            .gap(24.0)
            .child(feed(ui, p, available - width - 24.0).grow(1.0).shrink())
            .child(col().key("home-overview").w(width).child(summary(ui, p)))
    } else {
        col()
            .key("home-stacked")
            .gap(20.0)
            .child(summary(ui, p))
            .child(feed(ui, p, available))
    };
    let page = controls::page(p, "flow-home")
        .pt(9.0)
        .child(header)
        .child(content);
    (vec![history], settings_body(p, "flow-home-scroll", page))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_use_the_stats_typing_speed_and_the_screenshot_units() {
        let usage = Usage {
            words: 12_800,
            dictations: 400,
            audio_ms: 116 * 60_000,
        };
        assert_eq!(saved(usage, 40), ("3.4".into(), "hrs saved"));
        assert_eq!(saved(usage, 200), ("0".into(), "min saved"));
        assert_eq!(saved(Usage::default(), 40), ("0".into(), "min saved"));
    }

    #[test]
    fn calendar_label_matches_local_day_and_month() {
        assert_eq!(
            format_date(LocalDate::from_ymd(20261228)),
            "Monday 28 December"
        );
    }

    #[test]
    fn an_empty_store_still_shows_todays_zero() {
        let days = previews(0, &[], &[]);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].count, 0);
        assert!(days[0].rows.is_empty());
    }

    #[test]
    fn home_opens_a_local_entry_and_leaves_the_reading_test_in_labs() {
        use super::super::accessibility_tests::runtime;
        use rune::accesskit::Action;
        let mut rt = runtime("history");
        // Keep the scene independent of the running Mac's account or profile.
        rt.poll = None;
        rt.state.pane = Pane::Home;
        rt.state.settings.history_retention = HistoryRetention::Week;
        rt.state.history = super::super::history::HistoryPane::fixture();
        let entry = &rt.state.history.entries[0];
        let day = local_day(entry.timestamp_ms);
        let id = entry.id;
        rt.state.history.home.days = previews(
            day,
            &[DayCount { day, dictations: 3 }],
            &rt.state.history.entries,
        );
        rt.state.history.home.snapshot = Some(Snapshot {
            synced: true,
            ..Default::default()
        });
        for enabled in [false, true] {
            rt.state.settings.labs.voice_accuracy = enabled;
            rt.invalidate();
            rt.settle_all();
            rt.frame(0.0);
            assert!(rt.find("home-measure").is_none());
            assert!(rt.find("home-accuracy").is_none());
            assert!(rt.find("home-search").is_some());
            let [x, y, w, _] = rt.presented("home-feed").unwrap().0;
            let [sx, sy, _, _] = rt.presented("home-summary").unwrap().0;
            assert!(x + w <= sx && (sy - y).abs() < 1.0);
        }
        assert!(rt.accessibility_action("home-privacy", Action::Click, None));
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.state.history.home.privacy_open);
        assert!(rt.find("home-scope").is_some());
        assert!(rt.accessibility_action(&format!("home-entry{id}"), Action::Click, None));
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        assert_eq!(rt.state.pane, Pane::History);
        assert_eq!(rt.state.history.selected, Some(id));
    }

    #[test]
    fn local_group_counts_are_independent_of_preview_limits_and_cancelled_entries() {
        let mut entries = super::super::history::HistoryPane::fixture().entries;
        let today = local_day(entries[0].timestamp_ms) + 1;
        let counts = [
            DayCount {
                day: today - 1,
                dictations: 237,
            },
            DayCount {
                day: today,
                dictations: 0,
            },
        ];
        let capped = previews(today, &counts, &[]);
        assert_eq!(capped[1].label, "Yesterday");
        assert_eq!(capped[1].count, 237);
        entries[0].final_text = "One\nline".into();
        let mut recent = vec![entries[0].clone(); 8];
        recent[1].cancelled = true;
        recent[1].final_text = "Filtered".into();
        let days = previews(today, &counts, &recent);
        assert_eq!(days[0].count, 0);
        assert_eq!(days[1].label, "Yesterday");
        assert_eq!(days[1].count, 237);
        assert_eq!(days[1].rows.len(), 5);
        assert!(days[1].rows.iter().all(|row| row.snippet == "One line"));
    }
}
