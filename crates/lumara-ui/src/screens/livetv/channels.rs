//! The Channels tab: one tile per channel with its logo, what's on now and
//! how far through it is. Choosing a tile starts watching.

use dioxus::prelude::*;
use lumara_core::livetv::Channel;

use crate::app::Route;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::sized_url;
use crate::screens::player::live::time_range;
use crate::session::use_connection;
use crate::time::now_unix;

#[component]
pub fn Channels() -> Element {
    let conn = use_connection();
    let channels = use_resource(move || async move { conn.server()?.live_channels().await.ok() });
    let list = channels.read().clone();
    rsx! {
        match list {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
            Some(Some(l)) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"livetv.no_channels\")}" } },
            Some(Some(l)) => rsx! {
                div { class: "lm-grid lm-grid-landscape", role: "list",
                    for c in l {
                        div { key: "{c.id}", class: "lm-grid-cell", ChannelTile { channel: c.clone() } }
                    }
                }
            },
        }
    }
}

/// A channel tile: logo on a quiet frame, then number and name, then what's
/// on with a progress line.
#[component]
pub fn ChannelTile(channel: Channel) -> Element {
    let nav = navigator();
    let logo = channel.logo.as_ref().and_then(|i| sized_url(i, 8.0));
    let now = now_unix();
    let num = channel.number.clone().unwrap_or_default();
    let id = channel.id.clone();
    let on = channel.now.clone();
    let label = format!(
        "{num} {}. {}",
        channel.name,
        on.as_ref().map(|p| p.title.clone()).unwrap_or_default()
    );
    rsx! {
        Focusable { id: format!("channel-{}", channel.id), group: "channels".to_string(), class: "lm-card lm-card-landscape lm-channel-card",
            role: "listitem", label,
            onactivate: move |_| { nav.push(Route::Player { id: id.clone(), start: 0 }); },
            div { class: "lm-card-frame lm-channel-frame",
                if let Some(l) = logo { img { class: "lm-channel-frame-logo", src: "{l}", alt: "" } } else { span { class: "lm-channel-frame-name", "{channel.name}" } }
                if let Some(p) = on.as_ref() {
                    div { class: "lm-progress", div { class: "lm-progress-fill", style: "width: {p.progress(now) * 100.0:.1}%;" } }
                }
            }
            div { class: "lm-card-title", "{num} {channel.name}" }
            if let Some(p) = on {
                div { class: "lm-card-sub", "{p.title} \u{00b7} {time_range(&p)}" }
            }
        }
    }
}
