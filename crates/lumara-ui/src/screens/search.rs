//! Search across the user's libraries.
//!
//! Results update as you type, after a short pause (so a TV's on-screen
//! keyboard doesn't fire a request per letter), in rows by type: films,
//! shows, episodes, people, collections, then music (artists, albums, songs)
//! and live TV channels when the server has those libraries. With Seerr
//! behind the Companion plugin, titles that aren't in the library follow,
//! ready to request.
//!
//! Each kind of result is its own request (one resource each), so a common
//! word can't fill every slot with films and hide the person you meant, and
//! the rows arrive side by side. On computers and touch screens, chips above
//! the results narrow the search to one type (and show more of it); TVs keep
//! the plain rows, which a remote moves through more easily than chips.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, LibraryKind, MediaItem};

use crate::app::{Route, use_initial_focus};
use crate::components::{CardStyle, EmptyState, Row};
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::icons::Icon;
use crate::media::MediaCard;
use crate::session::use_connection;

/// A group of result types searched with one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    /// Films, shows and episodes.
    Titles,
    People,
    Collections,
    /// Artists, albums and songs.
    Music,
    /// Live TV channels.
    LiveTv,
}

impl Family {
    /// In the order the rows appear.
    const ALL: [Family; 5] = [
        Family::Titles,
        Family::People,
        Family::Collections,
        Family::Music,
        Family::LiveTv,
    ];

    /// The item kinds it asks for.
    fn kinds(self) -> Vec<ItemKind> {
        match self {
            Family::Titles => vec![ItemKind::Movie, ItemKind::Series, ItemKind::Episode],
            Family::People => vec![ItemKind::Person],
            Family::Collections => vec![ItemKind::Collection],
            Family::Music => vec![ItemKind::Artist, ItemKind::Album, ItemKind::Track],
            Family::LiveTv => vec![ItemKind::Channel],
        }
    }

    /// Its rows: (title key, kind, card style).
    fn rows(self) -> &'static [(&'static str, ItemKind, CardStyle)] {
        match self {
            Family::Titles => &[
                ("search.movies", ItemKind::Movie, CardStyle::Poster),
                ("search.shows", ItemKind::Series, CardStyle::Poster),
                ("search.episodes", ItemKind::Episode, CardStyle::Landscape),
            ],
            Family::People => &[("search.people", ItemKind::Person, CardStyle::Poster)],
            Family::Collections => &[(
                "search.collections",
                ItemKind::Collection,
                CardStyle::Poster,
            )],
            Family::Music => &[
                ("search.artists", ItemKind::Artist, CardStyle::Poster),
                ("search.albums", ItemKind::Album, CardStyle::Poster),
                ("search.songs", ItemKind::Track, CardStyle::Compact),
            ],
            Family::LiveTv => &[("search.channels", ItemKind::Channel, CardStyle::Poster)],
        }
    }

    /// The chip's label.
    fn chip_key(self) -> &'static str {
        match self {
            Family::Titles => "search.chip.titles",
            Family::People => "search.chip.people",
            Family::Collections => "search.chip.collections",
            Family::Music => "search.chip.music",
            Family::LiveTv => "search.chip.livetv",
        }
    }
}

/// The families this server can have results for: music and live TV only
/// when it has such a library (so no request is wasted on them).
fn available(has_music: bool, has_livetv: bool) -> Vec<Family> {
    Family::ALL
        .into_iter()
        .filter(|f| match f {
            Family::Music => has_music,
            Family::LiveTv => has_livetv,
            _ => true,
        })
        .collect()
}

/// How many results a family asks for: the films/shows/episodes request is
/// shared by three rows; a chip narrowed to one family shows more.
fn limit(family: Family, narrowed: bool) -> u32 {
    match (family, narrowed) {
        (_, true) => 100,
        (Family::Titles | Family::Music, false) => 60,
        (_, false) => 20,
    }
}

/// Whether `family` is searched with the chip `only` selected (`None` = all).
fn searched(family: Family, only: Option<Family>) -> bool {
    only.is_none_or(|o| o == family)
}

/// The search screen.
#[component]
pub fn Search() -> Element {
    let conn = use_connection();
    let app = crate::state::use_app();
    // Back from a result finds the same results again.
    let focus = crate::focus::use_focus();
    let mut query = use_signal(|| focus.take_note().unwrap_or_default());
    let mut only = use_signal(|| None::<Family>);
    use_initial_focus("search-input");

    let libs = conn.libraries.read().clone().unwrap_or_default();
    let has = |k: LibraryKind| libs.iter().any(|l| l.kind == k);
    let families = available(has(LibraryKind::Music), has(LibraryKind::LiveTv));
    let chips = app.form() != crate::form::FormFactor::Tv;

    // One resource per family; each skips its request when it isn't wanted.
    // The library list is read inside, so a list that loads after the
    // screen opens still switches music and live TV on.
    let mut resources = Vec::new();
    for family in Family::ALL {
        resources.push((
            family,
            use_resource(move || async move {
                let q = query().trim().to_string();
                let o = only();
                let wanted = {
                    let libs = conn.libraries.read();
                    let has = |k: LibraryKind| {
                        libs.as_ref().is_some_and(|l| l.iter().any(|x| x.kind == k))
                    };
                    available(has(LibraryKind::Music), has(LibraryKind::LiveTv)).contains(&family)
                };
                if !wanted || q.chars().count() < 2 || !searched(family, o) {
                    return None;
                }
                // Debounce: if the text changes during this pause, this run is
                // replaced by a newer one and its result discarded.
                crate::time::sleep(Duration::from_millis(350)).await;
                let server = conn.server()?;
                let page = server
                    .items(&ItemQuery {
                        search: Some(q),
                        kinds: family.kinds(),
                        limit: limit(family, o.is_some()),
                        ..Default::default()
                    })
                    .await
                    .ok()?;
                Some(page.items)
            }),
        ));
    }

    let mut rows: Vec<(&'static str, CardStyle, Vec<MediaItem>)> = Vec::new();
    let mut answered = 0;
    let mut asked = 0;
    for (family, res) in &resources {
        if !families.contains(family) || !searched(*family, only()) {
            continue;
        }
        asked += 1;
        let Some(items) = res.read().clone().flatten() else {
            continue;
        };
        answered += 1;
        for (label, kind, style) in family.rows() {
            let of_kind: Vec<MediaItem> =
                items.iter().filter(|i| i.kind == *kind).cloned().collect();
            if !of_kind.is_empty() {
                rows.push((label, *style, of_kind));
            }
        }
    }
    let typed = query().trim().chars().count() >= 2;
    let done = typed && asked > 0 && answered == asked;

    rsx! {
        div { class: "lm-search-bar",
            TextField { id: "search-input", label: t("search.label").to_string(), value: query(),
                placeholder: t("search.placeholder").to_string(), kind: "search".to_string(),
                oninput: move |v: String| { focus.keep(&v); query.set(v); } }
        }
        if chips {
            div { class: "lm-choice-pills lm-search-chips", role: "radiogroup", "aria-label": "{t(\"search.chip.label\")}",
                Focusable { id: "search-chip-all", group: "search-chips".to_string(), class: "lm-choice-pill", role: "radio",
                    current: only().is_none(), onactivate: move |_| only.set(None), "{t(\"search.chip.all\")}" }
                for f in families.iter().copied() {
                    Focusable { key: "{f.chip_key()}", id: format!("search-{}", f.chip_key().replace('.', "-")),
                        group: "search-chips".to_string(), class: "lm-choice-pill", role: "radio",
                        current: only() == Some(f), onactivate: move |_| only.set(Some(f)),
                        "{t(f.chip_key())}" }
                }
            }
        }
        if done && rows.is_empty() {
            EmptyState { icon: Icon::Search, title: t("search.none").to_string(), text: t("search.none_text").to_string() }
        }
        if !typed { Genres {} }
        for (label, style, items) in rows {
            Row { key: "{label}", id: label.to_string(), title: t(label).to_string(),
                for item in items {
                    MediaCard { key: "{item.id}", item: item.clone(), style, group: label.to_string() }
                }
            }
        }
        if typed && searched(Family::Titles, only()) {
            RequestableResults { query: query().trim().to_string() }
        }
    }
}

/// What Search shows before anything is typed: the library's genres, for
/// people who don't have a title in mind.
#[component]
fn Genres() -> Element {
    let conn = use_connection();
    let nav = navigator();
    let genres = use_resource(move || async move {
        let kinds = [ItemKind::Movie, ItemKind::Series];
        let all = conn.server()?.filter_options(None, &kinds).await.ok()?;
        Some(all.genres)
    });
    let list = genres.read().clone().flatten().unwrap_or_default();
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "lm-genre-section", "aria-label": "{t(\"search.genres\")}",
            h2 { class: "lm-row-title", "{t(\"search.genres\")}" }
            div { class: "lm-search-genre-tiles", role: "list",
                for (i, name) in list.into_iter().enumerate() {
                    {
                        let target = name.clone();
                        rsx! {
                            div { key: "{name}", class: "lm-search-genre-cell", role: "listitem",
                                Focusable { id: format!("search-genre-{i}"), group: "search-genres".to_string(), class: "lm-search-genre-tile", role: "link",
                                    label: t("details.genre_link").replace("{name}", &name),
                                    onactivate: move |_| { nav.push(Route::Genre { name: target.clone() }); },
                                    // One of the eight tile colors, in turn.
                                    span { class: "lm-search-genre-wash", "data-tone": "{i % 8}", "aria-hidden": "true" }
                                    span { class: "lm-search-genre-name", "{name}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Titles not in the library that can be requested, from Seerr (through the
/// Companion plugin). Shown under the library results when the person can
/// request and "Show titles you can request" is on. A trailing year
/// ("Dune 1984") narrows the results to that year.
#[component]
fn RequestableResults(query: String) -> Element {
    let conn = use_connection();
    let requests = crate::requests::use_requests();
    let app = crate::state::use_app();
    let on = app.flag("requests.search", true)
        && requests.features.read().can_discover()
        && !crate::kids::use_kids().locked();
    let hide = app.flag("requests.hide_available", true);
    let q = query.clone();
    let results = use_resource(use_reactive!(|(q, on)| async move {
        if !on {
            return None;
        }
        // Same pause as the library search.
        crate::time::sleep(Duration::from_millis(350)).await;
        let server = conn.server()?;
        crate::requests::gateway(&server).search(&q, 1).await.ok()
    }));
    let Some(Some(page)) = results.read().clone() else {
        return rsx! {};
    };
    let items: Vec<_> = page
        .results
        .into_iter()
        .filter(|i| crate::requests::cards::keep(i, hide))
        .collect();
    if items.is_empty() {
        return rsx! {};
    }
    let (_, year) = lumara_core::requests::split_year(&query);
    let title = match year {
        Some(y) => t("search.requestable_year").replace("{y}", &y.to_string()),
        None => t("search.requestable").to_string(),
    };
    rsx! {
        Row { id: "search-requestable".to_string(), title,
            for item in items {
                crate::requests::cards::DiscoverCard { key: "{item.media_type}-{item.tmdb_id}", item: item.clone(), group: "search-requestable".to_string() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_libraries_the_server_has_are_searched() {
        assert_eq!(
            available(false, false),
            vec![Family::Titles, Family::People, Family::Collections]
        );
        assert_eq!(available(true, true).len(), 5);
    }

    #[test]
    fn chips_narrow_and_widen() {
        assert!(searched(Family::People, None));
        assert!(searched(Family::People, Some(Family::People)));
        assert!(!searched(Family::Titles, Some(Family::People)));
        assert_eq!(limit(Family::People, false), 20);
        assert_eq!(limit(Family::People, true), 100);
        assert_eq!(limit(Family::Titles, false), 60);
    }

    #[test]
    fn every_kind_has_a_row() {
        for f in Family::ALL {
            for k in f.kinds() {
                assert!(
                    f.rows().iter().any(|(_, kind, _)| *kind == k),
                    "{f:?} {k:?}"
                );
            }
        }
    }
}
