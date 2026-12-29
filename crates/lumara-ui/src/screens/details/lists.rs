//! Pages for titles that are lists of other titles: collections (box sets
//! such as "The Lord of the Rings Collection") and playlists.
//!
//! Each page has a banner with the list's own artwork (or its first title's),
//! a favorite and More button, and the titles as cards. A card's actions
//! menu (right-click, long press, Menu key) knows which list it's in, so it
//! offers "Remove from ..." where the account may change the list.

use dioxus::prelude::*;
use lumara_core::model::MediaItem;

use crate::app::use_initial_focus;
use crate::components::{Button, CardStyle, IconButton};
use crate::i18n::t;
use crate::icons::Icon;
use crate::item_actions::{Origin, use_item_actions};
use crate::media::{Artwork, MediaCard, backdrop_url, hero_images, use_backdrop};
use crate::session::use_connection;

/// A collection's page: its titles in release order.
#[component]
pub fn CollectionPage(collection: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let id = collection.id.clone();
    let items = use_resource(move || {
        let id = id.clone();
        let _ = actions.revision.read();
        async move { conn.server()?.collection_items(&id).await.ok() }
    });
    let list = items.read().clone().flatten();
    let origin = Origin::Collection(collection.id.clone(), collection.title.clone());
    let count = list.as_ref().map(Vec::len);
    rsx! {
        ListHeader { item: collection.clone(), titles: list.clone().unwrap_or_default(),
            count_line: count.map(|n| crate::i18n::count(n, "actions.titles_one", "actions.titles_count")) }
        match list {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(l) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"lists.collection_empty\")}" } },
            Some(l) => rsx! {
                div { class: "lm-grid", role: "list",
                    for item in l {
                        div { key: "{item.id}", class: "lm-grid-cell",
                            MediaCard { item: item.clone(), style: CardStyle::Poster, group: "collection".to_string(),
                                origin: origin.clone() }
                        }
                    }
                }
            },
        }
    }
}

/// A playlist's page: its entries in order.
#[component]
pub fn PlaylistPage(playlist: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let id = playlist.id.clone();
    let entries = use_resource(move || {
        let id = id.clone();
        let _ = actions.revision.read();
        async move { conn.server()?.playlist_entries(&id).await.ok() }
    });
    let list = entries.read().clone().flatten();
    let minutes: u32 = list
        .as_ref()
        .map(|l| l.iter().filter_map(|e| e.item.runtime_minutes).sum())
        .unwrap_or(0);
    let count_line = list.as_ref().map(|l| {
        let n = crate::i18n::count(l.len(), "actions.items_one", "actions.items_count");
        if minutes > 0 {
            format!("{n} \u{00b7} {}", duration_text(minutes))
        } else {
            n
        }
    });
    rsx! {
        ListHeader { item: playlist.clone(), titles: list.as_ref().map(|l| l.iter().map(|e| e.item.clone()).collect()).unwrap_or_default(), count_line }
        match list {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(l) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"lists.playlist_empty\")}" } },
            Some(l) => rsx! {
                div { class: "lm-grid lm-grid-landscape", role: "list",
                    for (pos, e) in l.iter().enumerate() {
                        div { key: "{e.entry_id}", class: "lm-grid-cell",
                            MediaCard { item: e.item.clone(), style: CardStyle::Landscape, group: "playlist".to_string(),
                                focus_id: format!("playlist-{}", e.entry_id),
                                origin: Origin::Playlist {
                                    id: playlist.id.clone(), entry: e.entry_id.clone(), name: playlist.title.clone(),
                                    pos, len: l.len(),
                                } }
                        }
                    }
                }
            },
        }
    }
}

/// "1 h 52 min" / "48 min".
fn duration_text(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => t("lists.minutes").replace("{m}", &m.to_string()),
        (h, 0) => t("lists.hours").replace("{h}", &h.to_string()),
        (h, m) => t("lists.hours_minutes")
            .replace("{h}", &h.to_string())
            .replace("{m}", &m.to_string()),
    }
}

/// Banner for a list page: the list's art (or its first title's), its name,
/// summary, how many titles, Play all and Shuffle (when it holds anything
/// playable), and the favorite and More buttons.
#[component]
fn ListHeader(item: MediaItem, titles: Vec<MediaItem>, count_line: Option<String>) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let queue = crate::queue::use_play_queue();
    let first = titles.first().cloned();
    let playable = titles.iter().any(|t| t.kind.is_playable());
    let (play_titles, shuffle_titles) = (titles.clone(), titles.clone());
    let mut backdrop = use_backdrop();
    use_initial_focus(if playable {
        "details-play-all"
    } else {
        "details-primary"
    });
    // Collections often have no backdrop of their own; borrow the first title's.
    let art_from = if item.backdrop.is_some() {
        item.clone()
    } else {
        first.unwrap_or_else(|| item.clone())
    };
    if let Some(b) = backdrop_url(&art_from)
        && backdrop.url.peek().as_ref() != Some(&b)
    {
        backdrop.url.set(Some(b));
    }
    let (back, back_hash, _) = hero_images(&art_from);
    let favorite = item.user.favorite;
    let fav_id = item.id.clone();
    let toggle_favorite = move |_| {
        let id = fav_id.clone();
        let server = conn.server();
        spawn(async move {
            if let Some(s) = server
                && s.set_favorite(&id, !favorite).await.is_ok()
            {
                actions.flash(
                    t(if favorite {
                        "actions.done_unfavorite"
                    } else {
                        "actions.done_favorite"
                    })
                    .to_string(),
                );
                actions.changed();
            }
        });
    };
    let menu_item = item.clone();
    let fav_label = t(if favorite {
        "actions.unfavorite"
    } else {
        "actions.favorite"
    })
    .to_string();
    let kicker = t(if item.kind == lumara_core::model::ItemKind::Playlist {
        "lists.kicker_playlist"
    } else {
        "lists.kicker_collection"
    });
    rsx! {
        section { class: "lm-details lm-details-list",
            div { class: "lm-details-banner",
                Artwork { src: back, blurhash: back_hash, aspect: 16.0 / 9.0, alt: String::new(), class: "lm-spotlight-art".to_string() }
                div { class: "lm-spotlight-shade" }
            }
            div { class: "lm-details-body",
                p { class: "lm-form-kicker", "{kicker}" }
                h1 { class: "lm-spotlight-title", "{item.title}" }
                if let Some(c) = count_line { p { class: "lm-meta", "{c}" } }
                if let Some(o) = item.overview.clone() { p { class: "lm-overview lm-clamp-3", "{o}" } }
                div { class: "lm-form-actions",
                    if playable {
                        Button { id: "details-play-all", group: crate::focus::ACTIONS.to_string(), primary: true, icon: Some(Icon::Play), label: t("lists.play_all").to_string(),
                            onactivate: move |_| queue.play(play_titles.clone(), false) }
                        IconButton { id: "details-shuffle", group: crate::focus::ACTIONS.to_string(), icon: Icon::Shuffle, label: t("lists.shuffle").to_string(),
                            onactivate: move |_| queue.play(shuffle_titles.clone(), true) }
                    }
                    IconButton { id: "details-primary", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart },
                        label: fav_label, pressed: favorite, onactivate: toggle_favorite }
                    IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(),
                        onactivate: move |_| actions.open(menu_item.clone()) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::duration_text;

    #[test]
    fn durations() {
        assert_eq!(duration_text(48), "48 min");
        assert_eq!(duration_text(120), "2 h");
        assert_eq!(duration_text(112), "1 h 52 min");
    }
}
