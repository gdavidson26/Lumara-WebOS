//! Genre and studio pages: every film and show in one genre (or from one
//! studio or network) across all the viewer's libraries, with the same sort
//! and filter bar as a library. Reached from the genre and studio links on a
//! title's page.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, SortOrder};

use crate::app::use_initial_focus;
use crate::browse::BrowseGrid;

/// Which kind of page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagKind {
    Genre,
    Studio,
}

/// Titles in one genre.
#[component]
pub fn Genre(name: String) -> Element {
    // A one-item keyed list remounts the page (fresh list) when a genre link
    // leads to another genre, see `Details`.
    rsx! {
        for key in [name] {
            TagPage { key: "{key}", kind: TagKind::Genre, name: key.clone() }
        }
    }
}

/// Titles from one studio or network.
#[component]
pub fn Studio(name: String) -> Element {
    rsx! {
        for key in [name] {
            TagPage { key: "{key}", kind: TagKind::Studio, name: key.clone() }
        }
    }
}

#[component]
fn TagPage(kind: TagKind, name: String) -> Element {
    // The first title (the user's choice, 2026-11-23); the toolbar is one press up.
    use_initial_focus(crate::browse::FIRST_CARD);
    let mut base = ItemQuery {
        kinds: vec![ItemKind::Movie, ItemKind::Series],
        ..Default::default()
    };
    match kind {
        TagKind::Genre => base.genres = vec![name.clone()],
        TagKind::Studio => base.studios = vec![name.clone()],
    }
    // One remembered sort and filter for all genre pages (and one for all
    // studio pages), rather than one per genre.
    let store_key = match kind {
        TagKind::Genre => "genre",
        TagKind::Studio => "studio",
    };
    rsx! {
        BrowseGrid { title: name, base, store_key: Some(store_key.to_string()),
            default_sort: SortOrder::Title, alphabet: true }
    }
}
