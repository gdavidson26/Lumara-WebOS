//! The TV guide: channels down the side, time across, programmes as blocks
//! sized by length. The D-pad moves between blocks by position (the shared
//! spatial focus engine), so left/right walks a channel's evening and
//! up/down changes channel.
//!
//! It shows a three-hour window (90 minutes on phones). Earlier / Later
//! move it by two thirds of that, Now jumps back, and the day pills jump to
//! another day. With the D-pad,
//! pressing Right on a programme that runs past the window's end (or Left
//! on one that starts before it) moves the window too, and focus lands on
//! whatever airs at that moment on the same channel. OK on something on
//! air starts watching; anything else (or the Menu key, right-click or a
//! long press on any block) opens its details, where it can be recorded.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::livetv::{Channel, Program, ProgramKind};

use super::program::ProgramDialog;
use crate::app::Route;
use crate::components::Button;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::sized_url;
use crate::session::use_connection;
use crate::time::{local_clock, local_day, local_midnight, now_unix};

/// Visible window, seconds: three hours on TVs and desktops, 90 minutes on
/// touch screens (phones), where three hours left titles unreadable.
const SPAN: i64 = 3 * 3600;
const SPAN_TOUCH: i64 = 5400;
/// How far Earlier / Later move the window: two thirds of it, so the last
/// part stays in view for context.
fn step(span: i64) -> i64 {
    span * 2 / 3
}
/// Ruler spacing and the window's alignment.
const SLOT: i64 = 1800;
/// Days the day picker offers (today plus six; guides rarely go further).
const DAYS: i64 = 7;

/// Rounds down to the ruler's half hour.
fn slot_floor(t: i64) -> i64 {
    t - t.rem_euclid(SLOT)
}

/// Where a programme sits in the window, as (left %, width %), or `None`
/// when it's outside it.
fn place(p: &Program, from: i64, span: i64) -> Option<(f64, f64)> {
    let to = from + span;
    let (s, e) = (p.start.max(from), p.end.min(to));
    if e <= s {
        return None;
    }
    let width = span as f64;
    Some((
        (s - from) as f64 / width * 100.0,
        (e - s) as f64 / width * 100.0,
    ))
}

#[component]
pub fn Guide() -> Element {
    let conn = use_connection();
    let mut now = use_signal(now_unix);
    use_future(move || async move {
        loop {
            crate::time::sleep(Duration::from_secs(30)).await;
            now.set(now_unix());
        }
    });
    let touch = crate::state::use_app().form() == crate::form::FormFactor::Touch;
    let span = if touch { SPAN_TOUCH } else { SPAN };
    let mut from = use_signal(|| slot_floor(now_unix()));
    let mut selected = use_signal(|| None::<Program>);
    let mut reload = use_signal(|| 0u32);
    // After the window moves by the D-pad: (channel id, moment) to focus.
    let mut pending = use_signal(|| None::<(String, i64)>);
    let focus = crate::focus::use_focus();

    let channels = use_resource(move || async move { conn.server()?.live_channels().await.ok() });
    let programs = use_resource(move || {
        let start = from();
        let _ = reload();
        let ids: Vec<String> = channels
            .read()
            .clone()
            .flatten()
            .map(|l| l.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default();
        async move {
            if ids.is_empty() {
                return None;
            }
            conn.server()?.guide(&ids, start, start + span).await.ok()
        }
    });

    // Once the moved window's programmes arrive, focus the one airing at
    // the remembered moment on the remembered channel.
    use_effect(move || {
        let loaded = programs.read().clone().flatten();
        let Some(list) = loaded else { return };
        let Some((channel, at)) = pending.peek().clone() else {
            return;
        };
        if let Some(p) = list
            .iter()
            .find(|p| p.channel_id == channel && p.start <= at && at < p.end)
        {
            let (f, id) = (focus.clone(), format!("guide-p-{}", p.id));
            pending.set(None);
            dioxus::core::spawn_forever(async move {
                crate::time::sleep(Duration::from_millis(40)).await;
                f.focus(&id);
            });
        }
    });
    let onedge = move |(channel, at, later): (String, i64, bool)| {
        let f = *from.peek();
        from.set(if later {
            f + step(span)
        } else {
            f - step(span)
        });
        pending.set(Some((channel, at)));
    };

    let Some(Some(list)) = channels.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    if list.is_empty() {
        return rsx! { p { class: "lm-hint", "{t(\"livetv.no_channels\")}" } };
    }
    let start = from();
    let t_now = now();
    let progs = programs.read().clone().flatten().unwrap_or_default();
    let today = local_midnight(t_now);
    let day_of_window = local_midnight(start);
    let slots: Vec<i64> = (0..span / SLOT).map(|i| start + i * SLOT).collect();
    let now_pct = (t_now >= start && t_now < start + span)
        .then(|| (t_now - start) as f64 / span as f64 * 100.0);

    rsx! {
        div { class: "lm-guide-head",
            div { class: "lm-pill-set lm-guide-days", role: "tablist",
                for d in 0..DAYS {
                    {
                        // Days are a local midnight plus a margin, so a
                        // daylight-saving change can't land on the day before.
                        let day = local_midnight(today + d * 86_400 + 3 * 3600);
                        let label = local_day(day + 3600);
                        rsx! {
                            Focusable { key: "{d}", id: format!("guide-day-{d}"), group: "guide-days".to_string(), class: "lm-choice-pill",
                                role: "tab", current: day == day_of_window, label: label.clone(),
                                onactivate: move |_| {
                                    let t = if d == 0 { slot_floor(now_unix()) } else { day };
                                    from.set(t);
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }
            div { class: "lm-toolbar",
                Button { id: "guide-earlier", group: Some("guide-tools".to_string()), label: t("livetv.earlier").to_string(),
                    onactivate: move |_| { let f = *from.peek(); from.set(f - step(span)); } }
                Button { id: "guide-now", group: Some("guide-tools".to_string()), label: t("livetv.now").to_string(),
                    onactivate: move |_| from.set(slot_floor(now_unix())) }
                Button { id: "guide-later", group: Some("guide-tools".to_string()), label: t("livetv.later").to_string(),
                    onactivate: move |_| { let f = *from.peek(); from.set(f + step(span)); } }
            }
        }
        div { class: "lm-guide", role: "grid", "aria-label": "{t(\"livetv.guide\")}",
            div { class: "lm-guide-ruler", "aria-hidden": "true",
                div { class: "lm-guide-corner", "{local_day(start)}" }
                div { class: "lm-guide-times",
                    for s in slots {
                        span { key: "{s}", class: "lm-guide-time", style: "left: {(s - start) as f64 / span as f64 * 100.0}%", "{local_clock(s)}" }
                    }
                }
            }
            for c in list.iter() {
                GuideRow { key: "{c.id}", channel: c.clone(),
                    programs: progs.iter().filter(|p| p.channel_id == c.id).cloned().collect::<Vec<_>>(),
                    from: start, span, now: t_now, now_pct,
                    onselect: move |p: Program| selected.set(Some(p)), onedge }
            }
        }
        if let Some(p) = selected() {
            ProgramDialog { program: p, onclose: move |_| selected.set(None),
                onchange: move |_| { reload += 1; } }
        }
    }
}

/// One channel's row.
#[component]
fn GuideRow(
    channel: Channel,
    programs: Vec<Program>,
    from: i64,
    span: i64,
    now: i64,
    now_pct: Option<f64>,
    onselect: EventHandler<Program>,
    onedge: EventHandler<(String, i64, bool)>,
) -> Element {
    let nav = navigator();
    let logo = channel.logo.as_ref().and_then(|i| sized_url(i, 3.0));
    let num = channel.number.clone().unwrap_or_default();
    let channel_id = channel.id.clone();
    rsx! {
        div { class: "lm-guide-row", role: "row",
            Focusable { id: format!("guide-ch-{}", channel.id), group: "guide-channels".to_string(), class: "lm-guide-channel",
                role: "rowheader", label: format!("{num} {}", channel.name),
                onactivate: move |_| { nav.push(Route::Player { id: channel_id.clone(), start: 0 }); },
                div { class: "lm-channel-logo",
                    if let Some(l) = logo { img { src: "{l}", alt: "" } } else { span { "{num}" } }
                }
                span { class: "lm-guide-channel-text",
                    span { class: "lm-guide-channel-num", "{num}" }
                    span { class: "lm-guide-channel-name", "{channel.name}" }
                }
            }
            div { class: "lm-guide-line",
                if programs.is_empty() {
                    span { class: "lm-guide-empty", "{t(\"livetv.no_guide\")}" }
                }
                for p in programs.into_iter() {
                    if let Some((left, width)) = place(&p, from, span) {
                        GuideCell { key: "{p.id}", program: p.clone(), left, width, now, from, span, onselect, onedge }
                    }
                }
                if let Some(pct) = now_pct {
                    div { class: "lm-guide-now", style: "left: {pct}%", "aria-hidden": "true" }
                }
            }
        }
    }
}

/// One programme block.
#[component]
fn GuideCell(
    program: Program,
    left: f64,
    width: f64,
    now: i64,
    from: i64,
    span: i64,
    onselect: EventHandler<Program>,
    onedge: EventHandler<(String, i64, bool)>,
) -> Element {
    let nav = navigator();
    let airing = program.airing_at(now);
    let past = program.end <= now;
    let recording = program.timer_id.is_some() || program.series_timer_id.is_some();
    let kind = match program.kind {
        ProgramKind::Movie => "movie",
        ProgramKind::Series => "series",
        ProgramKind::News => "news",
        ProgramKind::Kids => "kids",
        ProgramKind::Sports => "sports",
        ProgramKind::Other => "other",
    };
    let times = format!(
        "{} \u{2013} {}",
        local_clock(program.start),
        local_clock(program.end)
    );
    let label = format!(
        "{}{}. {times}",
        program.title,
        if airing {
            format!(", {}", t("livetv.on_now"))
        } else {
            String::new()
        }
    );
    let (for_menu, for_ok) = (program.clone(), program.clone());
    // Right on a block cut off by the window's end (or Left on one cut off
    // by its start) moves the window; the moment just past the edge is
    // where focus should land.
    let (edge_channel, runs_past, starts_before) = (
        program.channel_id.clone(),
        program.end >= from + span,
        program.start < from,
    );
    let on_key = Callback::new(move |key: String| match key.as_str() {
        "ArrowRight" if runs_past => {
            onedge.call((edge_channel.clone(), from + span, true));
            true
        }
        "ArrowLeft" if starts_before => {
            onedge.call((edge_channel.clone(), from - 1, false));
            true
        }
        _ => false,
    });
    rsx! {
        // The wrapper places the block; a 2px gap separates neighbours.
        div { class: "lm-guide-slot", style: "left: {left}%; width: {width}%;",
            "data-kind": "{kind}", "data-past": if past { "true" } else { "false" },
        Focusable { id: format!("guide-p-{}", program.id), group: "guide".to_string(), class: "lm-guide-cell",
            role: "gridcell", label, current: airing,
            oncontext: move |_| onselect.call(for_menu.clone()),
            onkey: on_key,
            onactivate: move |_| {
                if for_ok.airing_at(now_unix()) {
                    nav.push(Route::Player { id: for_ok.channel_id.clone(), start: 0 });
                } else {
                    onselect.call(for_ok.clone());
                }
            },
            span { class: "lm-guide-cell-title",
                if recording { span { class: "lm-rec-dot", "aria-label": "{t(\"livetv.recording_set\")}" } }
                "{program.title}"
            }
            span { class: "lm-guide-cell-time", "{times}" }
        }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: i64, end: i64) -> Program {
        Program {
            id: "p".into(),
            channel_id: "c".into(),
            title: "t".into(),
            episode_title: None,
            overview: None,
            start,
            end,
            image: None,
            kind: ProgramKind::Other,
            season_episode: None,
            is_series: false,
            timer_id: None,
            series_timer_id: None,
        }
    }

    #[test]
    fn places_programmes_in_the_window() {
        let from = 36_000;
        // Fully inside: starts 30 min in, lasts 30 min of a 3 h window.
        let (l, w) = place(&p(from + 1800, from + 3600), from, SPAN).unwrap_or_default();
        assert!((l - 100.0 / 6.0).abs() < 1e-9 && (w - 100.0 / 6.0).abs() < 1e-9);
        // Started before the window: clipped to its left edge.
        assert_eq!(
            place(&p(from - 600, from + 1800), from, SPAN).map(|x| x.0),
            Some(0.0)
        );
        // Outside.
        assert_eq!(place(&p(from - 3600, from), from, SPAN), None);
        assert_eq!(place(&p(from + SPAN, from + SPAN + 60), from, SPAN), None);
        assert_eq!(step(SPAN_TOUCH), 3600);
        assert_eq!(slot_floor(from + 1799), from);
    }
}
