//! Recordings (finished, as tiles that open like any title) and Scheduled
//! (upcoming and running recordings, each with Cancel).

use dioxus::prelude::*;

use crate::components::CardStyle;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::item_actions::use_item_actions;
use crate::media::MediaCard;
use crate::session::use_connection;
use crate::time::{local_clock, local_day};

#[component]
pub fn Recordings() -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let list = use_resource(move || {
        let _ = actions.revision.read();
        async move { conn.server()?.recordings().await.ok() }
    });
    let loaded = list.read().clone();
    rsx! {
        match loaded {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
            Some(Some(l)) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"livetv.no_recordings\")}" } },
            Some(Some(l)) => rsx! {
                div { class: "lm-grid lm-grid-landscape", role: "list",
                    for item in l {
                        div { key: "{item.id}", class: "lm-grid-cell",
                            MediaCard { item: item.clone(), style: CardStyle::Landscape, group: "recordings".to_string() }
                        }
                    }
                }
            },
        }
    }
}

#[component]
pub fn Scheduled() -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let mut timers = use_resource(move || async move { conn.server()?.timers().await.ok() });
    let loaded = timers.read().clone();
    rsx! {
        match loaded {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
            Some(Some(l)) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"livetv.no_scheduled\")}" } },
            Some(Some(l)) => rsx! {
                div { class: "lm-tracks lm-timers", role: "list",
                    for tm in l {
                        {
                            let id = tm.id.clone();
                            let when = format!("{} {} \u{2013} {}", local_day(tm.start), local_clock(tm.start), local_clock(tm.end));
                            let chan = tm.channel_name.clone().unwrap_or_default();
                            let label = t("livetv.cancel_named").replace("{name}", &tm.title);
                            rsx! {
                                div { key: "{tm.id}", class: "lm-timer", role: "listitem",
                                    span { class: "lm-track-text",
                                        span { class: "lm-track-title",
                                            if tm.in_progress { span { class: "lm-rec-dot", "aria-label": "{t(\"livetv.recording_now\")}" } }
                                            "{tm.title}"
                                        }
                                        span { class: "lm-track-artist", "{when} \u{00b7} {chan}" }
                                    }
                                    Focusable { id: format!("timer-cancel-{}", tm.id), group: "timers".to_string(), class: "lm-button lm-button-small",
                                        label: label.clone(),
                                        onactivate: move |_| {
                                            let Some(s) = conn.server() else { return };
                                            let id = id.clone();
                                            spawn(async move {
                                                match s.cancel_timer(&id, false).await {
                                                    Ok(()) => { actions.flash(t("livetv.done_cancelled").to_string()); timers.restart(); }
                                                    Err(e) => actions.flash(crate::fault::error_text(&e)),
                                                }
                                            });
                                        },
                                        "{t(\"livetv.cancel\")}"
                                    }
                                }
                            }
                        }
                    }
                }
            },
        }
    }
}
