//! A library as a grid of cards, with sort, filters and a letter jump
//! (see [`crate::browse`]). The viewer's choices are remembered per library.
//!
//! Music libraries get two tabs, Albums and Artists, each with its own grid
//! (and its own remembered sort).

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, LibraryKind, SortOrder};

use crate::app::use_initial_focus;
use crate::browse::BrowseGrid;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::session::use_connection;

/// The library screen.
#[component]
pub fn Library(id: String) -> Element {
    // A one-item keyed list remounts the screen when the route moves straight
    // to another library, so its name, kind and grid aren't the old library's
    // (the loads below run once per mount), see `Details`.
    rsx! {
        for key in [id] {
            LibraryScreen { key: "{key}", id: key.clone() }
        }
    }
}

#[component]
fn LibraryScreen(id: String) -> Element {
    let conn = use_connection();
    let mut name = use_signal(String::new);
    let mut kind = use_signal(|| None::<LibraryKind>);
    // The first title (the user's choice, 2026-11-23); the toolbar is one press up.
    use_initial_focus(crate::browse::FIRST_CARD);

    // The library's name and kind, from the shared once-per-session list.
    let lib_id = id.clone();
    use_hook(move || {
        let mut conn = conn;
        spawn(async move {
            conn.ensure_libraries().await;
            let found = conn.libraries.peek().as_ref().and_then(|libs| {
                libs.iter()
                    .find(|l| l.id == lib_id)
                    .map(|l| (l.name.clone(), l.kind))
            });
            if let Some((n, k)) = found {
                name.set(n);
                kind.set(Some(k));
            } else {
                kind.set(Some(LibraryKind::Other));
            }
        });
    });

    match kind() {
        // Wait for the kind so a music library doesn't first load as films.
        None => rsx! { crate::fault::screens::Loading { } },
        Some(LibraryKind::Music) => rsx! { MusicLibrary { id: id.clone(), name: name() } },
        Some(LibraryKind::LiveTv) => rsx! { crate::screens::livetv::LiveTv { name: name() } },
        Some(_) => {
            let base = ItemQuery {
                parent_id: Some(id.clone()),
                kinds: vec![
                    ItemKind::Movie,
                    ItemKind::Series,
                    ItemKind::Album,
                    ItemKind::Collection,
                    ItemKind::Playlist,
                ],
                ..Default::default()
            };
            rsx! {
                BrowseGrid { title: name(), base, store_key: Some(format!("library.{id}")),
                    default_sort: SortOrder::Title, alphabet: true }
            }
        }
    }
}

/// Which grid a music library shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MusicTab {
    Albums,
    Artists,
}

#[component]
fn MusicLibrary(id: String, name: String) -> Element {
    let mut tab = use_signal(|| MusicTab::Albums);
    let (kind, key) = match tab() {
        MusicTab::Albums => (ItemKind::Album, "albums"),
        MusicTab::Artists => (ItemKind::Artist, "artists"),
    };
    let base = ItemQuery {
        parent_id: Some(id.clone()),
        kinds: vec![kind],
        ..Default::default()
    };
    rsx! {
        // Keyed by tab so switching starts a fresh grid with that tab's
        // remembered sort and filters.
        for k in [key] {
            BrowseGrid { key: "{k}", title: name.clone(), base: base.clone(), store_key: Some(format!("library.{id}.{k}")),
                default_sort: SortOrder::Title, alphabet: true,
                div { class: "lm-seasons", role: "tablist",
                    for (t_id, label) in [(MusicTab::Albums, t("music.albums")), (MusicTab::Artists, t("music.artists"))] {
                        Focusable { key: "{label}", id: format!("music-tab-{label}"), group: "music-tabs".to_string(),
                            class: "lm-nav-item", current: tab() == t_id, role: "tab",
                            onactivate: move |_| tab.set(t_id),
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}
