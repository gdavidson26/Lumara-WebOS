//! Album and artist pages.
//!
//! An album shows its cover, artists (links to their pages), year and
//! length, Play all and Shuffle, then its tracks as a list: choosing a track
//! plays the album from there. An artist shows their photo and biography,
//! Play all / Shuffle across everything of theirs, and their albums.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};

use crate::app::{Route, use_initial_focus};
use crate::browse::BrowseGrid;
use crate::components::{Button, IconButton};
use crate::focus::Focusable;
use crate::i18n::{count, t};
use crate::icons::Icon;
use crate::item_actions::use_item_actions;
use crate::media::{Artwork, sized_url};
use crate::queue::use_play_queue;
use crate::session::use_connection;

/// Most tracks "Play all" on an artist page queues (a big discography would
/// otherwise mean one huge request on a TV).
const ARTIST_TRACKS: u32 = 300;

#[component]
pub fn AlbumPage(album: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let queue = use_play_queue();
    let nav = navigator();
    let id = album.id.clone();
    let tracks = use_resource(move || {
        let id = id.clone();
        let _ = actions.revision.read();
        async move { conn.server()?.album_tracks(&id).await.ok() }
    });
    use_initial_focus("details-play-all");

    let list = tracks.read().clone().flatten();
    let all = list.clone().unwrap_or_default();
    let seconds: u32 = all
        .iter()
        .filter_map(|t| t.music.as_ref().and_then(|m| m.seconds))
        .sum();
    let mut meta = Vec::new();
    if let Some(y) = album.year {
        meta.push(y.to_string());
    }
    if list.is_some() {
        meta.push(count(all.len(), "music.tracks_one", "music.tracks_count"));
    }
    if seconds >= 60 {
        meta.push(t("lists.minutes").replace("{m}", &(seconds / 60).to_string()));
    }
    let artists = album
        .music
        .as_ref()
        .map(|m| m.artists.clone())
        .unwrap_or_default();
    // Show disc numbers only when the album has more than one disc.
    let multi_disc = all
        .iter()
        .filter_map(|t| t.music.as_ref().and_then(|m| m.disc))
        .any(|d| d > 1);
    let (play_list, shuffle_list) = (all.clone(), all.clone());
    let menu_item = album.clone();
    let album_artist = crate::media::artist_names(&album);

    rsx! {
        SideHeader { item: album.clone(), kicker: t("music.album").to_string(),
            div { class: "lm-side-links",
                for (i, (aid, name)) in artists.into_iter().enumerate() {
                    {
                        let target = aid.clone();
                        rsx! {
                            Focusable { key: "{aid}", id: format!("album-artist-{i}"), group: "details-tags".to_string(), class: "lm-tag-link",
                                role: "link", label: t("music.artist_link").replace("{name}", &name),
                                onactivate: move |_| { nav.push(Route::Details { id: target.clone() }); },
                                "{name}"
                            }
                        }
                    }
                }
            }
            if !meta.is_empty() { p { class: "lm-meta", "{meta.join(\" \u{00b7} \")}" } }
            div { class: "lm-form-actions",
                Button { id: "details-play-all", group: crate::focus::ACTIONS.to_string(), primary: true, icon: Some(Icon::Play), label: t("lists.play_all").to_string(),
                    onactivate: move |_| queue.play(play_list.clone(), false) }
                IconButton { id: "details-shuffle", group: crate::focus::ACTIONS.to_string(), icon: Icon::Shuffle, label: t("lists.shuffle").to_string(),
                    onactivate: move |_| queue.play(shuffle_list.clone(), true) }
                FavoriteButton { item: album.clone() }
                IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(),
                    onactivate: move |_| actions.open(menu_item.clone()) }
            }
        }
        match list {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(l) if l.is_empty() => rsx! { p { class: "lm-hint", "{t(\"music.no_tracks\")}" } },
            Some(l) => rsx! {
                div { class: "lm-tracks", role: "list",
                    for track in l.iter() {
                        TrackRow { key: "{track.id}", track: track.clone(), tracks: all.clone(), multi_disc, album_artist: album_artist.clone() }
                    }
                }
            },
        }
    }
}

/// One line in an album's track list.
#[component]
fn TrackRow(
    track: MediaItem,
    tracks: Vec<MediaItem>,
    multi_disc: bool,
    album_artist: String,
) -> Element {
    let queue = use_play_queue();
    let actions = use_item_actions();
    let m = track.music.clone().unwrap_or_default();
    let number = match (multi_disc, m.disc, m.track) {
        (true, Some(d), Some(n)) => format!("{d}.{n}"),
        (_, _, Some(n)) => n.to_string(),
        _ => String::new(),
    };
    let length = m.seconds.map(clock).unwrap_or_default();
    // Only name the artist when it isn't the album's (a guest or a
    // compilation track).
    let artists = crate::media::artist_names(&track);
    let show_artist = !artists.is_empty() && artists != album_artist;
    let from = track.id.clone();
    let menu_item = track.clone();
    let label = format!("{number} {} {length}", track.title);
    rsx! {
        Focusable { id: format!("track-{}", track.id), group: "tracks".to_string(), class: "lm-track", role: "listitem", label,
            oncontext: move |_| actions.open(menu_item.clone()),
            onactivate: move |_| queue.play_from(tracks.clone(), &from),
            span { class: "lm-track-num", "{number}" }
            span { class: "lm-track-text",
                span { class: "lm-track-title", "{track.title}" }
                if show_artist { span { class: "lm-track-artist", "{artists}" } }
            }
            if track.user.favorite { span { class: "lm-track-fav", "aria-label": "{t(\"actions.unfavorite\")}", crate::icons::IconView { icon: Icon::HeartFilled } } }
            span { class: "lm-track-len", "{length}" }
        }
    }
}

#[component]
pub fn ArtistPage(artist: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let queue = use_play_queue();
    let mut expanded = use_signal(|| false);
    use_initial_focus("details-play-all");
    let bio = artist.overview.clone().unwrap_or_default();
    let long = bio.chars().count() > 420;
    let more_label = t(if expanded() {
        "person.less"
    } else {
        "person.more"
    });
    let menu_item = artist.clone();

    // Every track by the artist, for Play all / Shuffle. Asked for when
    // pressed rather than on load: most visits are to browse the albums.
    let artist_id = artist.id.clone();
    let play = Callback::new(move |shuffle: bool| {
        let artist_id = artist_id.clone();
        let server = conn.server();
        spawn(async move {
            let Some(server) = server else { return };
            let q = ItemQuery {
                artist_id: Some(artist_id),
                kinds: vec![ItemKind::Track],
                sort: SortOrder::ReleaseDate,
                reverse: true,
                limit: ARTIST_TRACKS,
                ..Default::default()
            };
            if let Ok(page) = server.items(&q).await {
                queue.play(page.items, shuffle);
            }
        });
    });

    let base = ItemQuery {
        artist_id: Some(artist.id.clone()),
        kinds: vec![ItemKind::Album],
        ..Default::default()
    };
    rsx! {
        SideHeader { item: artist.clone(), kicker: t("music.artist").to_string(),
            if !bio.is_empty() {
                p { class: if long && !expanded() { "lm-overview lm-clamp-5" } else { "lm-overview" }, "{bio}" }
                if long {
                    Focusable { id: "person-more", class: "lm-link", label: more_label.to_string(),
                        onactivate: move |_| expanded.toggle(), "{more_label}" }
                }
            }
            div { class: "lm-form-actions",
                Button { id: "details-play-all", group: crate::focus::ACTIONS.to_string(), primary: true, icon: Some(Icon::Play), label: t("lists.play_all").to_string(),
                    onactivate: move |_| play.call(false) }
                IconButton { id: "details-shuffle", group: crate::focus::ACTIONS.to_string(), icon: Icon::Shuffle, label: t("lists.shuffle").to_string(),
                    onactivate: move |_| play.call(true) }
                FavoriteButton { item: artist.clone() }
                IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(),
                    onactivate: move |_| actions.open(menu_item.clone()) }
            }
        }
        BrowseGrid { title: t("music.albums").to_string(), base, subheading: true,
            default_sort: SortOrder::ReleaseDate, group: "albums".to_string() }
    }
}

/// Picture beside kicker, name and whatever the page adds (links, buttons).
#[component]
fn SideHeader(item: MediaItem, kicker: String, children: Element) -> Element {
    let photo = item.primary.as_ref();
    let src = photo.and_then(|i| sized_url(i, 11.0));
    let hash = photo.and_then(|i| i.blurhash.clone());
    rsx! {
        section { class: "lm-side-head",
            div { class: "lm-side-art lm-side-art-square",
                Artwork { src, blurhash: hash, aspect: 1.0, alt: item.title.clone(), fallback: item.title.clone(), class: "lm-card-art".to_string() }
            }
            div { class: "lm-side-body",
                p { class: "lm-form-kicker", "{kicker}" }
                h1 { class: "lm-spotlight-title", "{item.title}" }
                {children}
            }
        }
    }
}

/// The heart button, shared by album and artist pages.
#[component]
fn FavoriteButton(item: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let favorite = item.user.favorite;
    let label = t(if favorite {
        "actions.unfavorite"
    } else {
        "actions.favorite"
    })
    .to_string();
    rsx! {
        IconButton { id: "details-favorite", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart }, label, pressed: favorite,
            onactivate: move |_| {
                let id = item.id.clone();
                let server = conn.server();
                spawn(async move {
                    if let Some(s) = server
                        && s.set_favorite(&id, !favorite).await.is_ok()
                    {
                        actions.flash(t(if favorite { "actions.done_unfavorite" } else { "actions.done_favorite" }).to_string());
                        actions.changed();
                    }
                });
            } }
    }
}

/// "3:07", "1:02:45".
fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn clock_formats() {
        assert_eq!(clock(20), "0:20");
        assert_eq!(clock(187), "3:07");
        assert_eq!(clock(3765), "1:02:45");
    }
}
