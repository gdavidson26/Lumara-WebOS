//! Viewing history under Now playing, from Jellystat: how much was watched in
//! a period, on which days, how it reached people, and what was watched most.
//!
//! Only there when an admin linked Jellystat to the Companion plugin. Every
//! part that says something is a focus stop, because on a TV the page only
//! scrolls to what the remote can reach.

use dioxus::prelude::*;
use lumara_core::watching::{MethodTotals, Ranked, WatchOverview, WatchTotals, bars};

use crate::app::Route;
use crate::components::EmptyState;
use crate::focus::Focusable;
use crate::i18n::{decimal, t};
use crate::icons::Icon;
use crate::media::{Artwork, initials};
use crate::requests::gateway;
use crate::session::use_connection;
use crate::time::{DateStyle, date_text, days_of_ymd, runtime};

/// Periods offered, in days.
const PERIODS: [(u32, &str, &str); 3] = [
    (7, "history-7", "watching.days_7"),
    (30, "history-30", "watching.days_30"),
    (90, "history-90", "watching.days_90"),
];

/// Most bars in the chart: still easy to hit with a finger on a phone.
const BARS: usize = 30;

/// "9h 20m", for seconds.
pub(super) fn time_text(seconds: u64) -> String {
    runtime(u32::try_from(seconds / 60).unwrap_or(u32::MAX))
}

/// "12 plays, 9h 20m"
pub(super) fn totals_text(w: WatchTotals) -> String {
    let plays = plays_text(w.plays);
    if w.seconds < 60 {
        plays
    } else {
        format!("{plays}, {}", time_text(w.seconds))
    }
}

/// "12 plays"
pub(super) fn plays_text(plays: u64) -> String {
    let n = usize::try_from(plays).unwrap_or(usize::MAX);
    if n == 1 {
        return t("watching.play").to_string();
    }
    t("watching.plays").replace("{n}", &decimal(plays as f64, 0, 0))
}

/// "12 Dec", or "10 to 12 Dec" for a bar of several days.
fn span_text(first: &str, last: &str) -> String {
    let day = |s| days_of_ymd(s).map_or(String::new(), |d| date_text(d, DateStyle::DayMonth));
    if first == last {
        day(first)
    } else {
        t("watching.span")
            .replace("{first}", &day(first))
            .replace("{last}", &day(last))
    }
}

/// The whole section. Nothing at all until Jellystat is known to be linked.
#[component]
pub(super) fn History() -> Element {
    let conn = use_connection();
    let mut days = use_signal(|| 30u32);
    let mut shown = use_signal(|| None::<WatchOverview>);
    use_effect(move || {
        let days = days();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            // A failed refresh keeps what's there. An older plugin has no such
            // endpoint, and then there's nothing to show.
            if let Ok(overview) = gateway(&server).watch_overview(days).await {
                shown.set(Some(overview));
            }
        });
    });
    let Some(o) = shown().filter(|o| o.linked) else {
        return rsx! {};
    };
    let total = o.totals();
    let percent = o.methods.percent();
    rsx! {
        section { class: "lm-watch",
            div { class: "lm-watch-head",
                h2 { class: "lm-row-title", "{t(\"watching.title\")}" }
                div { class: "lm-choice-pills", role: "radiogroup", "aria-label": "{t(\"watching.period\")}",
                    for (n, id, label) in PERIODS {
                        Focusable { key: "{id}", id: id.to_string(), group: "history-period".to_string(), class: "lm-choice-pill",
                            role: "radio", current: days() == n, onactivate: move |_| if *days.peek() != n { days.set(n) },
                            "{t(label)}"
                        }
                    }
                }
            }
            if !o.reachable {
                p { class: "lm-hint", role: "status", "{t(\"watching.unreachable\")}" }
            } else if o.is_quiet() {
                EmptyState { icon: Icon::Clock, title: t("watching.quiet").to_string(), text: t("watching.quiet_help").to_string() }
            } else {
                // While another period loads, the last one stays, dimmed.
                div { class: "lm-watch-body", "data-stale": if o.days != days() { "true" } else { "false" },
                    dl { class: "lm-watch-figures",
                        div { dt { "{t(\"watching.time\")}" } dd { "{time_text(total.seconds)}" } }
                        div { dt { "{t(\"watching.play_count\")}" } dd { "{decimal(total.plays as f64, 0, 0)}" } }
                        div { dt { "{t(\"watching.daily\")}" } dd { "{time_text(total.seconds / u64::from(o.days.max(1)))}" } }
                    }
                    DayChart { key: "{o.days}", overview: o.clone() }
                    if let Some(percent) = percent { Methods { methods: o.methods, percent: percent.to_vec() } }
                    div { class: "lm-watch-ranks",
                        Titles { id: "history-films", title: t("watching.films").to_string(), list: o.movies.clone() }
                        Titles { id: "history-shows", title: t("watching.shows").to_string(), list: o.series.clone() }
                        Rank { id: "history-people", title: t("watching.people").to_string(), list: o.people.clone() }
                        Rank { id: "history-music", title: t("watching.music").to_string(), list: o.music.clone() }
                        Rank { id: "history-apps", title: t("watching.apps").to_string(), list: o.apps.clone() }
                    }
                }
            }
        }
    }
}

/// Plays per day. One focus stop: Left and Right walk through the days, a
/// pointer or finger picks one, and the line above says what it holds.
#[component]
fn DayChart(overview: WatchOverview) -> Element {
    let data = bars(&overview.daily, BARS);
    let mut picked = use_signal(|| None::<usize>);
    let most = data.iter().map(|b| b.2).max().unwrap_or(0).max(1);
    let last = data.len().saturating_sub(1);
    let busiest = data.iter().rev().max_by_key(|b| b.2);
    let sentence = |b: &(String, String, u64, u64)| {
        format!(
            "{}: {}",
            span_text(&b.0, &b.1),
            totals_text(WatchTotals {
                plays: b.2,
                seconds: b.3 * 60
            })
        )
    };
    let line = match picked().and_then(|i| data.get(i)) {
        Some(b) => sentence(b),
        None => busiest.map_or(String::new(), |b| {
            t("watching.busiest").replace("{day}", &sentence(b))
        }),
    };
    let first_day = data
        .first()
        .map_or(String::new(), |b| span_text(&b.0, &b.0));
    let last_day = data.last().map_or(String::new(), |b| span_text(&b.1, &b.1));
    let key = Callback::new(move |key: String| {
        let at = picked.peek().unwrap_or(last);
        let next = match key.as_str() {
            "ArrowLeft" if at > 0 => at - 1,
            // Nothing is to the right of the newest day, so the key stops there
            // rather than landing on something further down the page.
            "ArrowRight" => (at + 1).min(last),
            // Left from the oldest day goes to the Server menu.
            _ => return false,
        };
        picked.set(Some(next));
        true
    });
    rsx! {
        div { class: "lm-chart", onmouseleave: move |_| picked.set(None), onfocusout: move |_| picked.set(None),
            div { class: "lm-chart-head",
                h3 { "{t(\"watching.per_day\")}" }
                p { class: "lm-chart-line lm-tabular", "aria-live": "polite", "{line}" }
            }
            Focusable { id: "history-chart", class: "lm-chart-plot", role: "group", label: format!("{}. {line}", t("watching.per_day")),
                onkey: key, onfocus: move |_| if picked.peek().is_none() { picked.set(Some(last)) },
                span { class: "lm-chart-top lm-tabular", "aria-hidden": "true", "{decimal(most as f64, 0, 0)}" }
                for (i, b) in data.iter().enumerate() {
                    {
                        let height = b.2 as f64 / most as f64 * 100.0;
                        rsx! {
                            span { key: "{i}", class: "lm-chart-day", "data-picked": if picked() == Some(i) { "true" } else { "false" },
                                onmouseenter: move |_| picked.set(Some(i)), onclick: move |_| picked.set(Some(i)),
                                if b.2 > 0 { span { class: "lm-chart-bar", style: "height: {height:.1}%;" } }
                            }
                        }
                    }
                }
            }
            div { class: "lm-chart-days lm-tabular", "aria-hidden": "true", span { "{first_day}" } span { "{last_day}" } }
        }
    }
}

/// How plays reached people: one bar in three parts, each named with its
/// share. The parts are steps of one color, from no work for the server to
/// the most.
#[component]
fn Methods(methods: MethodTotals, percent: Vec<u32>) -> Element {
    let parts = [
        ("direct", "watching.direct", methods.direct),
        ("remuxed", "watching.remuxed", methods.remuxed),
        ("converted", "watching.converted", methods.converted),
    ];
    let spoken = parts
        .iter()
        .zip(&percent)
        .map(|((_, name, _), p)| format!("{} {p}%", t(name)))
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        Focusable { id: "history-methods", class: "lm-watch-methods lm-watch-still", role: "group", label: format!("{}: {spoken}", t("watching.how")),
            h3 { "{t(\"watching.how\")}" }
            div { class: "lm-parts", "aria-hidden": "true",
                for (kind, _, n) in parts {
                    if n > 0 { span { key: "{kind}", class: "lm-part", "data-part": "{kind}", style: "flex-grow: {n};" } }
                }
            }
            div { class: "lm-parts-key", "aria-hidden": "true",
                for ((kind, name, _), p) in parts.into_iter().zip(percent) {
                    span { key: "{kind}", class: "lm-part-name",
                        span { class: "lm-part-dot", "data-part": "{kind}" }
                        "{t(name)}"
                        strong { class: "lm-tabular", "{p}%" }
                    }
                }
            }
        }
    }
}

/// The share of a list's first entry, for the thin bar under a name.
fn share(r: &Ranked, list: &[Ranked]) -> f64 {
    let most = list.iter().map(|r| r.plays).max().unwrap_or(1).max(1);
    r.plays as f64 / most as f64 * 100.0
}

/// "34 plays, 21h", for a list's entry.
fn ranked_text(r: &Ranked) -> String {
    totals_text(WatchTotals {
        plays: r.plays,
        seconds: r.seconds,
    })
}

/// Films or shows, each a way to its page.
#[component]
fn Titles(id: String, title: String, list: Vec<Ranked>) -> Element {
    let conn = use_connection();
    let nav = use_navigator();
    if list.is_empty() {
        return rsx! {};
    }
    let rows = list.clone();
    let server = conn.server();
    rsx! {
        section { class: "lm-rank",
            h3 { "{title}" }
            for r in rows {
                {
                    // No tag: Jellystat doesn't know it, and the server then
                    // answers with whatever poster the title has now.
                    let art = server.as_ref().filter(|_| !r.id.is_empty()).and_then(|_| crate::media::sized_url(&lumara_core::model::ImageRef {
                        item_id: r.id.clone(), kind: lumara_core::model::ImageKind::Primary, tag: String::new(), blurhash: None }, 3.0));
                    let (key, gone, open) = (format!("{id}-{}", r.name), r.id.is_empty(), r.id.clone());
                    let totals = ranked_text(&r);
                    rsx! {
                        Focusable { key: "{key}", id: key.clone(), group: id.clone(), class: "lm-rank-title",
                            role: if gone { "group" } else { "link" }, label: format!("{}, {totals}", r.name),
                            onactivate: move |_| if !gone { nav.push(Route::Details { id: open.clone() }); },
                            div { class: "lm-rank-art",
                                Artwork { src: art, blurhash: None, aspect: 2.0 / 3.0, class: "lm-card-art".to_string(), fallback: initials(&r.name) }
                            }
                            div { class: "lm-rank-text",
                                span { class: "lm-rank-name", "{r.name}" }
                                span { class: "lm-rank-count lm-tabular", "{totals}" }
                                span { class: "lm-rank-track", span { class: "lm-rank-fill", style: "width: {share(&r, &list):.0}%;" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// People, apps or music: a list to read, one focus stop in all.
#[component]
fn Rank(id: String, title: String, list: Vec<Ranked>) -> Element {
    if list.is_empty() {
        return rsx! {};
    }
    let spoken = list
        .iter()
        .map(|r| format!("{} {}", r.name, plays_text(r.plays)))
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        Focusable { id, class: "lm-rank lm-watch-still", role: "group", label: format!("{title}: {spoken}"),
            h3 { "{title}" }
            for r in list.iter() {
                div { key: "{r.name}", class: "lm-rank-row",
                    span { class: "lm-rank-name", "{r.name}" }
                    span { class: "lm-rank-count lm-tabular", {ranked_text(r)} }
                    span { class: "lm-rank-track", span { class: "lm-rank-fill", style: "width: {share(r, &list):.0}%;" } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_read_well() {
        let w = |plays, seconds| WatchTotals { plays, seconds };
        assert_eq!(totals_text(w(1, 3600)), "1 play, 1h");
        assert_eq!(totals_text(w(12, 33_600)), "12 plays, 9h 20m");
        // Seconds alone aren't worth saying.
        assert_eq!(totals_text(w(3, 20)), "3 plays");
    }

    #[test]
    fn a_bar_names_its_days() {
        assert_eq!(span_text("2026-12-03", "2026-12-03"), "3 Dec");
        assert_eq!(span_text("2026-12-03", "2026-12-05"), "3 Dec to 5 Dec");
    }
}
