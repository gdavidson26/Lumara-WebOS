//! The Calendar tab: upcoming episodes (Sonarr, Shoko), film releases
//! (Radarr: in cinemas, digital, on disc) and albums (Lidarr), as an agenda,
//! a week or a month (Settings, Requests, Calendar layout).
//!
//! Episodes have an air time and are placed on the viewer's local day; film
//! and album releases are dates only, so they stay on that date whatever the
//! time zone (a UTC-midnight release would otherwise slip to the day before
//! in the Americas).

use dioxus::prelude::*;
use lumara_core::requests::CalendarEntry;

use crate::app::Route;
use crate::components::{Button, IconButton};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::requests::cards::PosterArt;
use crate::requests::{asset, gateway};
use crate::session::use_connection;
use crate::state::use_app;
use crate::time::{civil_from_days, day_label, days_from_civil, today_days, weekday, ymd_string};

/// Days the agenda shows at once.
const AGENDA_DAYS: i64 = 28;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Agenda,
    Week,
    Month,
}

impl View {
    fn from_id(id: &str) -> Self {
        match id {
            "week" => View::Week,
            "month" => View::Month,
            _ => View::Agenda,
        }
    }

    fn id(self) -> &'static str {
        match self {
            View::Agenda => "agenda",
            View::Week => "week",
            View::Month => "month",
        }
    }
}

fn view_label(v: View) -> &'static str {
    t(&format!("settings.requests.calendar_view.{}", v.id()))
}

fn more_label(n: usize) -> String {
    t("calendar.more").replace("{n}", &n.to_string())
}

/// An entry placed on a local day.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    day: i64,
    /// Minutes after midnight, for sorting; 0 for date-only releases.
    minute: u32,
    /// "8:00 PM" or "20:00", or empty for date-only releases.
    clock: String,
    entry: CalendarEntry,
}

/// Puts each entry on its day (see the module notes on time zones).
fn place(entries: Vec<CalendarEntry>) -> Vec<Placed> {
    let mut out: Vec<Placed> = entries
        .into_iter()
        .filter_map(|e| {
            if e.all_day {
                Some(Placed {
                    day: crate::time::days_of_ymd(&e.date)?,
                    minute: 0,
                    clock: String::new(),
                    entry: e,
                })
            } else {
                let at = crate::time::local_moment(&e.date)?;
                Some(Placed {
                    day: at.day,
                    minute: at.minute,
                    clock: at.clock,
                    entry: e,
                })
            }
        })
        .collect();
    // Date-only releases first, then by time.
    out.sort_by(|a, b| {
        let key = |p: &Placed| (p.day, !p.clock.is_empty(), p.minute);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.entry.title.cmp(&b.entry.title))
    });
    out
}

/// The days a view shows around `anchor`: (first day, day after the last).
fn range(view: View, anchor: i64) -> (i64, i64) {
    match view {
        View::Agenda => (anchor, anchor + AGENDA_DAYS),
        View::Week => {
            let start = anchor - weekday(anchor) as i64;
            (start, start + 7)
        }
        View::Month => {
            let (y, m, _) = civil_from_days(anchor);
            let first = days_from_civil(y, m, 1);
            let start = first - weekday(first) as i64;
            (start, start + 42)
        }
    }
}

/// Moves the anchor one view-length back (`-1`) or forward (`1`).
fn step(view: View, anchor: i64, dir: i64) -> i64 {
    match view {
        View::Agenda => anchor + dir * AGENDA_DAYS,
        View::Week => anchor + dir * 7,
        View::Month => {
            let (y, m, _) = civil_from_days(anchor);
            let months = y as i64 * 12 + (m as i64 - 1) + dir;
            days_from_civil(
                months.div_euclid(12) as i32,
                (months.rem_euclid(12) + 1) as u32,
                1,
            )
        }
    }
}

/// "20 Oct – 26 Oct 2026", "October 2026", "From 19 Oct" (dates in the
/// device's own format on the web).
fn range_label(view: View, anchor: i64) -> String {
    let (start, end) = range(view, anchor);
    use crate::time::{DateStyle, date_text};
    match view {
        View::Month => date_text(anchor, DateStyle::MonthYear),
        View::Week => {
            let last = end - 1;
            let (y1, ..) = civil_from_days(start);
            let (y2, ..) = civil_from_days(last);
            // Each end in the device's own format; the year once when both
            // ends share it.
            let first = if y1 == y2 {
                DateStyle::DayMonth
            } else {
                DateStyle::DayMonthYear
            };
            format!(
                "{} \u{2013} {}",
                date_text(start, first),
                date_text(last, DateStyle::DayMonthYear)
            )
        }
        View::Agenda => t("calendar.from").replace("{d}", &date_text(start, DateStyle::DayMonth)),
    }
}

/// The calendar.
#[component]
pub fn Calendar() -> Element {
    let conn = use_connection();
    let app = use_app();
    let mut view = use_signal(|| View::from_id(&app.choice("requests.calendar_view", "agenda")));
    let mut anchor = use_signal(today_days);
    let mut picked = use_signal(|| None::<i64>);
    let data = use_resource(move || {
        let (v, a) = (view(), anchor());
        async move {
            let (start, end) = range(v, a);
            // One day either side: entries are stored in UTC and placed on
            // local days, which can fall a day earlier or later.
            let server = conn.server()?;
            let list = gateway(&server)
                .calendar(&ymd_string(start - 1), &ymd_string(end + 1))
                .await
                .ok()?;
            Some(
                place(list)
                    .into_iter()
                    .filter(|p| p.day >= start && p.day < end)
                    .collect::<Vec<_>>(),
            )
        }
    });
    let v = view();
    let a = anchor();
    let (start, end) = range(v, a);
    let label = range_label(v, a);
    rsx! {
        div { class: "lm-cal-bar",
            div { class: "lm-cal-nav",
                h2 { class: "lm-cal-range", "aria-live": "polite", "{label}" }
                IconButton { id: "cal-prev", group: Some("cal-bar".to_string()), icon: Icon::Back, label: t("calendar.previous").to_string(),
                    onactivate: move |_| { anchor.set(step(v, a, -1)); picked.set(None); } }
                Button { id: "cal-today", group: Some("cal-bar".to_string()), label: t("livetv.today").to_string(),
                    onactivate: move |_| { anchor.set(today_days()); picked.set(None); } }
                IconButton { id: "cal-next", group: Some("cal-bar".to_string()), icon: Icon::ChevronRight, label: t("calendar.next").to_string(),
                    onactivate: move |_| { anchor.set(step(v, a, 1)); picked.set(None); } }
            }
            div { class: "lm-cal-views", role: "tablist",
                for vw in [View::Agenda, View::Week, View::Month] {
                    Focusable { key: "{vw.id()}", id: format!("cal-view-{}", vw.id()), group: "cal-bar".to_string(), class: "lm-chip-toggle",
                        current: v == vw, role: "tab", onactivate: move |_| { view.set(vw); picked.set(None); },
                        "{view_label(vw)}"
                    }
                }
            }
        }
        match data.read().clone() {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"requests.load_failed\")}" } },
            Some(Some(list)) => match v {
                View::Agenda => rsx! { Agenda { entries: list } },
                View::Week => rsx! { Week { entries: list, start } },
                View::Month => rsx! {
                    Month { entries: list.clone(), start, end, month: civil_from_days(a).1, picked: picked(), onpick: move |d| picked.set(Some(d)) }
                    if let Some(d) = picked() {
                        Agenda { entries: list.into_iter().filter(|p| p.day == d).collect::<Vec<_>>() }
                    }
                },
            },
        }
    }
}

/// Days with their entries, one after another.
#[component]
fn Agenda(entries: Vec<Placed>) -> Element {
    if entries.is_empty() {
        return rsx! { p { class: "lm-empty", "{t(\"calendar.none\")}" } };
    }
    let mut days: Vec<(i64, Vec<Placed>)> = Vec::new();
    for p in entries {
        match days.last_mut() {
            Some((d, list)) if *d == p.day => list.push(p),
            _ => days.push((p.day, vec![p])),
        }
    }
    rsx! {
        div { class: "lm-cal-agenda",
            for (day, list) in days {
                section { key: "{day}", class: "lm-cal-day", "aria-label": "{day_label(day)}",
                    h3 { class: "lm-cal-day-title", "data-today": "{day == today_days()}", "{day_label(day)}" }
                    ul { class: "lm-req-list",
                        for p in list { EntryRow { key: "{p.entry.id}", placed: p.clone() } }
                    }
                }
            }
        }
    }
}

/// "S2 E4 · The Gift" / "Digital release" / album title.
fn entry_detail(e: &CalendarEntry) -> String {
    let mut parts: Vec<String> = Vec::new();
    match (e.season, e.episode) {
        (Some(s), Some(n)) => parts.push(format!("S{s} E{n}")),
        (None, Some(n)) => parts.push(t("calendar.episode").replace("{n}", &n.to_string())),
        _ => {}
    }
    // Sonarr says "TBA" until an episode has a name; that's noise here.
    if !e.subtitle.is_empty() && e.subtitle != "TBA" && e.kind != "movie" {
        parts.push(e.subtitle.clone());
    }
    if e.kind == "movie" {
        parts.push(t(&format!("calendar.release.{}", known_release(&e.release))).to_string());
    }
    parts.join(" \u{00b7} ")
}

fn known_release(r: &str) -> &'static str {
    match r {
        "cinema" => "cinema",
        "digital" => "digital",
        "physical" => "physical",
        "album" => "album",
        _ => "airing",
    }
}

#[component]
fn EntryRow(placed: Placed) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let e = placed.entry.clone();
    let poster = conn
        .server()
        .as_ref()
        .and_then(|s| asset(s, e.poster.as_deref()));
    let detail = entry_detail(&e);
    let when = if placed.clock.is_empty() {
        t("calendar.all_day").to_string()
    } else {
        placed.clock.clone()
    };
    let target = e.item_id.clone();
    rsx! {
        li { class: "lm-req-row",
            Focusable { id: format!("cal-{}", e.id), group: "cal-list".to_string(), class: "lm-req-main",
                label: format!("{when}. {}. {detail}", e.title),
                onactivate: move |_| { if let Some(id) = &target { nav.push(Route::Details { id: id.clone() }); } },
                // Films and albums come out on a day, not at an hour. Saying so
                // on every line would only fill the column.
                div { class: "lm-cal-time lm-tabular", "{placed.clock}" }
                div { class: "lm-req-thumb", PosterArt { src: poster, title: e.title.clone() } }
                div { class: "lm-req-text",
                    div { class: "lm-req-title", "{e.title}" }
                    if !detail.is_empty() { div { class: "lm-req-detail", "{detail}" } }
                }
                if e.has_file { span { class: "lm-status-pill", "data-status": "available", "{t(\"calendar.downloaded\")}" } }
            }
        }
    }
}

/// Seven day columns.
#[component]
fn Week(entries: Vec<Placed>, start: i64) -> Element {
    let nav = navigator();
    rsx! {
        div { class: "lm-cal-week",
            for d in start..start + 7 {
                section { key: "{d}", class: "lm-cal-col", "data-today": "{d == today_days()}",
                    h3 { class: "lm-cal-col-title", "{day_label(d)}" }
                    for p in entries.iter().filter(|p| p.day == d) {
                        {
                            let target = p.entry.item_id.clone();
                            let detail = entry_detail(&p.entry);
                            rsx! {
                                Focusable { key: "{p.entry.id}", id: format!("calw-{}", p.entry.id), group: "cal-week".to_string(), class: "lm-cal-chip",
                                    label: format!("{} {}. {detail}", p.clock, p.entry.title),
                                    onactivate: move |_| { if let Some(id) = &target { nav.push(Route::Details { id: id.clone() }); } },
                                    if !p.clock.is_empty() { span { class: "lm-cal-chip-time lm-tabular", "{p.clock}" } }
                                    span { class: "lm-cal-chip-title", "{p.entry.title}" }
                                    if !detail.is_empty() { span { class: "lm-cal-chip-detail", "{detail}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A month grid; picking a day lists it underneath.
#[component]
fn Month(
    entries: Vec<Placed>,
    start: i64,
    end: i64,
    month: u32,
    picked: Option<i64>,
    onpick: EventHandler<i64>,
) -> Element {
    const HEAD: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    rsx! {
        div { class: "lm-cal-month", role: "grid",
            for h in HEAD { div { key: "{h}", class: "lm-cal-head", role: "columnheader", "{h}" } }
            for d in start..end {
                {
                    let (_, m, day) = civil_from_days(d);
                    let todays: Vec<&Placed> = entries.iter().filter(|p| p.day == d).collect();
                    let n = todays.len();
                    let label = format!("{}. {}", day_label(d), crate::i18n::count(n, "calendar.count_one", "calendar.count"));
                    rsx! {
                        Focusable { key: "{d}", id: format!("calm-{d}"), group: "cal-month".to_string(), class: "lm-cal-cell", role: "gridcell",
                            label, current: picked == Some(d),
                            onactivate: move |_| onpick.call(d),
                            div { class: "lm-cal-cell-day", "data-other": "{m != month}", "data-today": "{d == today_days()}", "{day}" }
                            for p in todays.iter().take(2) {
                                div { key: "{p.entry.id}", class: "lm-cal-cell-entry", "{p.entry.title}" }
                            }
                            if n > 2 { div { class: "lm-cal-cell-more", "{more_label(n - 2)}" } }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(date: &str, all_day: bool) -> CalendarEntry {
        CalendarEntry {
            id: date.into(),
            date: date.into(),
            all_day,
            kind: "movie".into(),
            source: "radarr".into(),
            title: "X".into(),
            subtitle: String::new(),
            season: None,
            episode: None,
            release: "digital".into(),
            has_file: false,
            poster: None,
            item_id: None,
        }
    }

    #[test]
    fn date_only_releases_keep_their_date() {
        let placed = place(vec![entry("2026-10-20T00:00:00Z", true)]);
        assert_eq!(placed[0].day, days_from_civil(2026, 10, 20));
        assert!(placed[0].clock.is_empty());
    }

    #[test]
    fn a_day_runs_from_all_day_releases_to_the_evening() {
        let placed = place(vec![
            entry("2026-10-20T22:00:00Z", false),
            entry("2026-10-20T09:00:00Z", false),
            entry("2026-10-20T00:00:00Z", true),
            entry("2026-10-20T00:30:00Z", false),
        ]);
        let minutes: Vec<_> = placed
            .iter()
            .map(|p| (p.clock.is_empty(), p.minute))
            .collect();
        assert_eq!(
            minutes,
            [(true, 0), (false, 30), (false, 540), (false, 1320)]
        );
    }

    #[test]
    fn ranges_and_steps() {
        let mon = days_from_civil(2026, 10, 19);
        let thu = mon + 3;
        assert_eq!(range(View::Week, thu), (mon, mon + 7));
        let (s, e) = range(View::Month, days_from_civil(2026, 10, 15));
        assert_eq!(weekday(s), 0);
        assert!(s <= days_from_civil(2026, 10, 1) && e - s == 42);
        assert_eq!(
            step(View::Month, days_from_civil(2026, 12, 5), 1),
            days_from_civil(2027, 1, 1)
        );
        assert_eq!(
            step(View::Month, days_from_civil(2026, 1, 5), -1),
            days_from_civil(2025, 12, 1)
        );
        assert_eq!(range_label(View::Week, mon), "19 Oct \u{2013} 25 Oct 2026");
        assert_eq!(range_label(View::Month, mon), "October 2026");
        assert_eq!(range_label(View::Agenda, mon), "From 19 Oct");
    }

    #[test]
    fn tba_titles_are_left_out() {
        let mut e = entry("2026-10-20T03:00:00Z", false);
        e.kind = "episode".into();
        e.season = Some(31);
        e.episode = Some(115);
        e.subtitle = "TBA".into();
        assert_eq!(entry_detail(&e), "S31 E115");
    }
}
