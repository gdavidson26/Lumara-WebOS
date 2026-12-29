//! The mini player: a slim glass bar along the bottom of every screen while
//! music plays. Cover, song and artist (choose them to open Now playing),
//! previous, play/pause, next, and close (stops the music). A thin line
//! along its top edge shows how far into the song you are.
//!
//! It's hidden on the Now playing screen itself, and the content above it
//! gets bottom padding (`data-mini="on"` on the app root) so the last row
//! of a page can always scroll clear of it.

use dioxus::prelude::*;

use super::use_music;
use crate::app::Route;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::{artist_names, sized_url};

/// The bar itself; renders nothing while no music is playing.
#[component]
pub fn MiniPlayer() -> Element {
    let music = use_music();
    let nav = navigator();
    let route = use_route::<Route>();
    if !music.active() || matches!(route, Route::Music {}) {
        return rsx! {};
    }
    let Some(song) = music.song() else {
        return rsx! {};
    };
    let cover = song.primary.as_ref().and_then(|i| sized_url(i, 3.0));
    let artist = artist_names(&song);
    let paused = (music.paused)();
    let duration = (music.duration)();
    let pct = if duration > 0.0 {
        ((music.position)() / duration * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let line = match (music.error)() {
        Some(e) => e,
        None if (music.loading)() => t("common.loading").to_string(),
        None => artist,
    };
    let open_label = t("music.open_now_playing").replace("{title}", &song.title);
    let g = "mini-player".to_string();
    rsx! {
        div { class: "lm-mini lm-glass", role: "region", "aria-label": "{t(\"music.now_playing\")}",
            div { class: "lm-mini-progress", "aria-hidden": "true",
                div { class: "lm-mini-progress-fill", style: "width: {pct:.1}%" }
            }
            Focusable { id: "mini-open", group: g.clone(), class: "lm-mini-info", label: open_label,
                onactivate: move |_| { nav.push(Route::Music {}); },
                div { class: "lm-mini-cover",
                    if let Some(src) = cover { img { src: "{src}", alt: "" } }
                }
                div { class: "lm-mini-text",
                    span { class: "lm-mini-title", "{song.title}" }
                    span { class: "lm-mini-artist", "{line}" }
                }
            }
            div { class: "lm-mini-buttons",
                Focusable { id: "mini-prev", group: g.clone(), class: "lm-icon-button", label: t("music.previous").to_string(),
                    onactivate: move |_| music.previous(),
                    span { class: "lm-flip", IconView { icon: Icon::Next } }
                }
                Focusable { id: "mini-play", group: g.clone(), class: "lm-icon-button",
                    label: if paused { t("player.play").to_string() } else { t("player.pause").to_string() },
                    onactivate: move |_| music.toggle(),
                    IconView { icon: if paused { Icon::Play } else { Icon::Pause } }
                }
                Focusable { id: "mini-next", group: g.clone(), class: "lm-icon-button", label: t("music.next").to_string(),
                    onactivate: move |_| music.next(),
                    IconView { icon: Icon::Next }
                }
                Focusable { id: "mini-close", group: g.clone(), class: "lm-icon-button", label: t("music.stop").to_string(),
                    onactivate: move |_| music.stop(),
                    IconView { icon: Icon::Close }
                }
            }
        }
    }
}
