//! Live TV in the player. A channel has no fixed length, so instead of the
//! scrub bar the controls show a Live badge, what's on now with its times,
//! and how far through it is (refreshed every minute). A Channels menu lists
//! every channel with what's on, to switch without leaving the player.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::livetv::Program;

use super::Ctl;
use super::session::Prepared;
use crate::app::Route;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::sized_url;
use crate::session::use_connection;
use crate::time::{local_clock, now_unix};

/// Whether the player is showing a live channel.
pub fn is_live(prepared: &Prepared) -> bool {
    prepared.item.kind == lumara_core::model::ItemKind::Channel
}

/// "20:00 – 20:30".
pub fn time_range(p: &Program) -> String {
    format!("{} \u{2013} {}", local_clock(p.start), local_clock(p.end))
}

/// The programme bar shown in place of the scrub bar.
#[component]
pub fn LiveBar(channel_id: String) -> Element {
    let conn = use_connection();
    // Ticks every minute so the progress and "what's on" move along.
    let mut minute = use_signal(now_unix);
    use_future(move || async move {
        loop {
            crate::time::sleep(Duration::from_secs(30)).await;
            minute.set(now_unix());
        }
    });
    let id = channel_id.clone();
    let on_now = use_resource(move || {
        let id = id.clone();
        let now = minute();
        async move {
            let list = conn.server()?.guide(&[id], now, now + 60).await.ok()?;
            list.into_iter().find(|p| p.airing_at(now))
        }
    });
    let now = minute();
    let program = on_now.read().clone().flatten();
    rsx! {
        div { class: "lm-live-bar",
            span { class: "lm-live-pill", "{t(\"livetv.live\")}" }
            match program {
                Some(p) => rsx! {
                    span { class: "lm-live-title",
                        "{p.title}"
                        if let Some(e) = p.episode_title.clone() { span { class: "lm-live-episode", " \u{00b7} {e}" } }
                    }
                    span { class: "lm-live-time", "{time_range(&p)}" }
                    div { class: "lm-live-progress", "aria-hidden": "true",
                        div { class: "lm-live-progress-fill", style: "width: {p.progress(now) * 100.0:.1}%" }
                    }
                },
                None => rsx! { span { class: "lm-live-title", "{t(\"livetv.no_guide\")}" } },
            }
        }
    }
}

/// The Channels menu: every channel with what's on now; choosing one
/// switches to it.
#[component]
pub fn ChannelsPanel(prepared: Prepared) -> Element {
    let conn = use_connection();
    let ctl = use_context::<Ctl>();
    let nav = navigator();
    let channels = use_resource(move || async move { conn.server()?.live_channels().await.ok() });
    let current = prepared.item.id.clone();
    let title = t("livetv.channels");
    let list = channels.read().clone().flatten();
    // Start on the channel being watched.
    let focus = crate::focus::use_focus();
    let focus_id = format!("player-channel-{current}");
    use_effect(move || {
        if channels.read().is_some() {
            let (f, id) = (focus.clone(), focus_id.clone());
            dioxus::core::spawn_forever(async move {
                crate::time::sleep(Duration::from_millis(60)).await;
                f.focus(&id);
            });
        }
    });
    rsx! {
        div { class: "lm-player-menu lm-player-chapters lm-glass", role: "dialog", "aria-label": "{title}",
            h2 { "{title}" }
            match list {
                None => rsx! { p { class: "lm-hint", "{t(\"common.loading\")}" } },
                Some(list) => rsx! {
                    for c in list {
                        {
                            let id = c.id.clone();
                            let logo = c.logo.as_ref().and_then(|i| sized_url(i, 3.0));
                            let on = c.now.as_ref().map(|p| p.title.clone()).unwrap_or_default();
                            let num = c.number.clone().unwrap_or_default();
                            let here = c.id == current;
                            rsx! {
                                Focusable { key: "{c.id}", id: format!("player-channel-{}", c.id), group: "player-menu".to_string(),
                                    class: "lm-chapter-item", role: "menuitemradio", current: here,
                                    label: format!("{num} {} {on}", c.name),
                                    onactivate: move |_| {
                                        let mut m = ctl.menu;
                                        m.set(None);
                                        if !here {
                                            // Replace, so Back leaves the player rather than
                                            // stepping through every channel watched.
                                            nav.replace(Route::Player { id: id.clone(), start: 0 });
                                        }
                                    },
                                    div { class: "lm-channel-logo",
                                        if let Some(l) = logo { img { src: "{l}", alt: "" } } else { span { "{num}" } }
                                    }
                                    span { class: "lm-chapter-text",
                                        span { class: "lm-chapter-name", "{num} {c.name}" }
                                        span { class: "lm-menu-detail", "{on}" }
                                    }
                                }
                            }
                        }
                    }
                },
            }
        }
    }
}
