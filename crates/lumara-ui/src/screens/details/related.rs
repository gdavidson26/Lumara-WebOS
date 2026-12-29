//! Rows and links that lead from a title to others: its genres and studios
//! as links, its scenes (chapters), its extras (behind the scenes,
//! trailers...), and "More like this".

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};

use crate::app::Route;
use crate::components::{CardStyle, Row};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::MediaCard;
use crate::session::use_connection;

/// How many similar titles to ask for.
const SIMILAR: u32 = 16;

/// Genres, then the studio or network, as quiet links to their pages.
#[component]
pub fn TagLinks(item: MediaItem) -> Element {
    let nav = navigator();
    // The first studio is the one that matters to viewers; long lists of
    // co-producers would push everything else down.
    let studios: Vec<String> = item.studios.iter().take(2).cloned().collect();
    if item.genres.is_empty() && studios.is_empty() {
        return rsx! {};
    }
    let links = item
        .genres
        .iter()
        .map(|g| (g.clone(), true))
        .chain(studios.into_iter().map(|s| (s, false)))
        .collect::<Vec<_>>();
    let last = links.len().saturating_sub(1);
    rsx! {
        p { class: "lm-genres",
            for (i, (name, genre)) in links.into_iter().enumerate() {
                {
                    let label = if genre {
                        t("details.genre_link").replace("{name}", &name)
                    } else {
                        t("details.studio_link").replace("{name}", &name)
                    };
                    let target = name.clone();
                    rsx! {
                        Focusable { key: "{i}", id: format!("tag-{i}"), group: "details-tags".to_string(), class: "lm-tag-link",
                            role: "link", label,
                            onactivate: move |_| {
                                let name = target.clone();
                                nav.push(if genre { Route::Genre { name } } else { Route::Studio { name } });
                            },
                            "{name}"
                        }
                        if i < last { span { class: "lm-tag-sep", "aria-hidden": "true", "\u{00b7}" } }
                    }
                }
            }
        }
    }
}

/// Scenes: the title's chapters as stills; choosing one plays from there.
/// Only shown when the server made chapter stills (names alone make a poor
/// row; the player's Chapters menu still lists them).
#[component]
pub fn Scenes(item: MediaItem) -> Element {
    let nav = navigator();
    if item.chapters.len() < 2 || item.chapters.iter().all(|c| c.image.is_none()) {
        return rsx! {};
    }
    rsx! {
        Row { id: "scenes".to_string(), title: t("details.scenes").to_string(),
            for (i, c) in item.chapters.iter().enumerate() {
                {
                    let src = c.image.as_ref().and_then(|img| crate::media::sized_url(img, 15.0));
                    let time = crate::screens::player::session::format_time(c.start);
                    let (id, start) = (item.id.clone(), c.start as u64);
                    rsx! {
                        Focusable { key: "{i}", id: format!("scene-{i}"), group: "scenes".to_string(), class: "lm-card lm-card-landscape",
                            role: "listitem", label: format!("{} {time}", c.name),
                            onactivate: move |_| { nav.push(Route::Player { id: id.clone(), start }); },
                            div { class: "lm-card-frame",
                                crate::media::Artwork { src, blurhash: None, aspect: 16.0 / 9.0, alt: String::new(), class: "lm-card-art".to_string() }
                            }
                            div { class: "lm-card-title", "{c.name}" }
                            div { class: "lm-card-sub", "{time}" }
                        }
                    }
                }
            }
        }
    }
}

/// Special features and local trailers. A card plays the extra straight
/// away: extras have no page of their own worth opening.
#[component]
pub fn Extras(item: MediaItem) -> Element {
    let conn = use_connection();
    let id = item.id.clone();
    let extras = use_resource(move || {
        let id = id.clone();
        async move { conn.server()?.extras(&id).await.ok() }
    });
    let list = extras.read().clone().flatten().unwrap_or_default();
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        Row { id: "extras".to_string(), title: t("details.extras").to_string(),
            for e in list {
                MediaCard { key: "{e.id}", item: e.clone(), style: CardStyle::Landscape, group: "extras".to_string(), play_from: Some(0) }
            }
        }
    }
}

/// "More like this": the server's similar titles (same genres, people and
/// tags), for films and shows.
#[component]
pub fn MoreLikeThis(item: MediaItem) -> Element {
    let conn = use_connection();
    let id = item.id.clone();
    let similar = use_resource(move || {
        let id = id.clone();
        async move { conn.server()?.similar(&id, SIMILAR).await.ok() }
    });
    if !matches!(item.kind, ItemKind::Movie | ItemKind::Series) {
        return rsx! {};
    }
    let list = similar.read().clone().flatten().unwrap_or_default();
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        Row { id: "similar".to_string(), title: t("details.more_like_this").to_string(),
            for s in list {
                MediaCard { key: "{s.id}", item: s.clone(), style: CardStyle::Poster, group: "similar".to_string() }
            }
        }
    }
}
