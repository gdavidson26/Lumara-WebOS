//! Now playing: the full view of the music player. A large cover beside the
//! song, artist and album (links to their pages), a seek bar, previous /
//! play-pause / next, and the rest of the queue (choose a song to jump to
//! it). Opened from the mini player.

use std::rc::Rc;

use dioxus::prelude::*;
use lumara_core::model::LibraryKind;

use crate::app::{Route, use_initial_focus};
use crate::components::{Button, EmptyState};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::{Artwork, artist_names, sized_url};
use crate::music::use_music;
use crate::screens::player::session::format_time;

/// Seconds Left/Right move on the seek bar.
const SEEK_STEP: f64 = 10.0;

/// The Now playing screen.
#[component]
pub fn Music() -> Element {
    let music = use_music();
    let nav = navigator();
    let mut bar = use_signal(|| None::<Rc<MountedData>>);
    // Scrub drag: the bar's (left, width) and where the drag is, in seconds.
    let mut rect = use_signal(|| (0.0f64, 0.0f64));
    let mut drag = use_signal(|| None::<f64>);
    use_initial_focus("music-play");
    let conn = crate::session::use_connection();
    let Some(song) = music.song() else {
        let library = conn
            .libraries
            .read()
            .as_ref()
            .and_then(|l| l.iter().find(|x| x.kind == LibraryKind::Music))
            .map(|l| l.id.clone());
        return rsx! {
            EmptyState { icon: Icon::Music, title: t("music.nothing_title").to_string(), text: t("music.nothing_playing").to_string(),
                if let Some(id) = library {
                    Button { id: "music-play", primary: true, label: t("music.browse").to_string(),
                        onactivate: move |_| { nav.push(Route::Library { id: id.clone() }); } }
                } else {
                    Button { id: "music-play", primary: true, label: t("common.back").to_string(), onactivate: move |_| crate::app::go_back() }
                }
            }
        };
    };
    let paused = (music.paused)();
    let (position, duration) = ((music.position)(), (music.duration)());
    let dragging = drag();
    let shown = dragging.unwrap_or(position);
    let pct = if duration > 0.0 {
        (shown / duration * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let photo = song.primary.as_ref();
    let src = photo.and_then(|i| sized_url(i, 18.0));
    let wash = photo.and_then(|i| sized_url(i, 8.0));
    let hash = photo.and_then(|i| i.blurhash.clone());
    let info = song.music.clone().unwrap_or_default();
    let queue = music.queue.read().clone();
    let index = *music.index.read();
    let artist_text = artist_names(&song);
    rsx! {
        section { class: "lm-music",
            if let Some(w) = wash { div { class: "lm-music-wash", style: "background-image: url('{w}');" } }
            div { class: "lm-music-cover",
                Artwork { src, blurhash: hash, aspect: 1.0, alt: song.title.clone(), fallback: song.title.clone(), class: "lm-card-art".to_string() }
            }
            div { class: "lm-music-body",
                p { class: "lm-form-kicker", "{t(\"music.now_playing\")}" }
                h1 { class: "lm-spotlight-title", "{song.title}" }
                div { class: "lm-side-links",
                    for (i, (aid, name)) in info.artists.iter().cloned().enumerate() {
                        Focusable { key: "{aid}", id: format!("music-artist-{i}"), group: "music-links".to_string(), class: "lm-tag-link",
                            role: "link", label: t("music.artist_link").replace("{name}", &name),
                            onactivate: move |_| { nav.push(Route::Details { id: aid.clone() }); },
                            "{name}"
                        }
                    }
                    if info.artists.is_empty() && !artist_text.is_empty() { span { "{artist_text}" } }
                }
                if let (Some(album_id), Some(album)) = (info.album_id.clone(), info.album.clone()) {
                    Focusable { id: "music-album", group: "music-links".to_string(), class: "lm-tag-link lm-music-album", role: "link",
                        label: t("music.album_link").replace("{name}", &album),
                        onactivate: move |_| { nav.push(Route::Details { id: album_id.clone() }); },
                        "{album}"
                    }
                }
                if let Some(e) = (music.error)() { p { class: "lm-form-error", role: "alert", "{e}" } }
                Focusable { id: "music-scrub", group: "music-scrub".to_string(),
                    class: if dragging.is_some() { "lm-music-scrub lm-music-scrub-dragging" } else { "lm-music-scrub" },
                    role: "slider",
                    label: t("music.seek").replace("{t}", &format_time(position)),
                    onkey: Callback::new(move |key: String| match key.as_str() {
                        // Read the position into a local: a `peek()` guard
                        // alive during `seek` (which writes it) would panic.
                        "ArrowLeft" => { let at = *music.position.peek(); music.seek(at - SEEK_STEP); true }
                        "ArrowRight" => { let at = *music.position.peek(); music.seek(at + SEEK_STEP); true }
                        _ => false,
                    }),
                    // Press, drag, release to seek; a press alone seeks too.
                    div { class: "lm-music-hit",
                        onpointerdown: move |e: PointerEvent| {
                            if !e.is_primary() {
                                return;
                            }
                            e.prevent_default();
                            let x = crate::drag::Point::of(&e).x;
                            let el = bar.peek().clone();
                            spawn(async move {
                                if let Some(el) = el && let Ok(r) = el.get_client_rect().await {
                                    rect.set((r.origin.x, r.size.width));
                                    let d = *music.duration.peek();
                                    drag.set(Some(crate::drag::fraction(x, r.origin.x, r.size.width) * d));
                                }
                            });
                        },
                        div { class: "lm-music-track",
                            onmounted: move |e: MountedEvent| bar.set(Some(e.data())),
                            div { class: "lm-music-played", style: "width: {pct:.2}%" }
                            div { class: "lm-music-thumb", style: "left: {pct:.2}%" }
                        }
                    }
                }
                if dragging.is_some() {
                    crate::drag::DragCatcher {
                        onmove: move |p: crate::drag::Point| {
                            let (left, w) = *rect.peek();
                            let d = *music.duration.peek();
                            drag.set(Some(crate::drag::fraction(p.x, left, w) * d));
                        },
                        onend: move |(_, released): (crate::drag::Point, bool)| {
                            let target = *drag.peek();
                            drag.set(None);
                            if released && let Some(t) = target {
                                music.seek(t);
                            }
                        },
                    }
                }
                div { class: "lm-player-times",
                    span { "{format_time(position)}" }
                    span { "-{format_time((duration - position).max(0.0))}" }
                }
                div { class: "lm-music-buttons",
                    Focusable { id: "music-prev", group: "music-buttons".to_string(), class: "lm-icon-button", label: t("music.previous").to_string(),
                        onactivate: move |_| music.previous(),
                        span { class: "lm-flip", IconView { icon: Icon::Next } }
                    }
                    Focusable { id: "music-play", group: "music-buttons".to_string(), class: "lm-icon-button lm-icon-button-main",
                        label: if paused { t("player.play").to_string() } else { t("player.pause").to_string() },
                        onactivate: move |_| music.toggle(),
                        IconView { icon: if paused { Icon::Play } else { Icon::Pause } }
                    }
                    Focusable { id: "music-next", group: "music-buttons".to_string(), class: "lm-icon-button", label: t("music.next").to_string(),
                        onactivate: move |_| music.next(),
                        IconView { icon: Icon::Next }
                    }
                }
            }
        }
        if index + 1 < queue.len() {
            h2 { class: "lm-row-title", "{t(\"music.up_next\")}" }
            div { class: "lm-tracks", role: "list",
                for (i, s) in queue.iter().enumerate().skip(index + 1) {
                    Focusable { key: "{i}-{s.id}", id: format!("music-queue-{i}"), group: "music-queue".to_string(), class: "lm-track",
                        role: "listitem", label: s.title.clone(),
                        onactivate: move |_| music.jump(i),
                        span { class: "lm-track-num", "{i - index}" }
                        span { class: "lm-track-text",
                            span { class: "lm-track-title", "{s.title}" }
                            span { class: "lm-track-artist", "{artist_names(s)}" }
                        }
                        span { class: "lm-track-len", {s.music.as_ref().and_then(|m| m.seconds).map(|x| format_time(x as f64)).unwrap_or_default()} }
                    }
                }
            }
        }
    }
}
