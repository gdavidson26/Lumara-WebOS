//! Cards and rows for titles that come from Seerr (discovery, search,
//! recommendations, the watchlist). They look like library cards (same
//! `lm-card` shell and sizes) with a small status tag ("In library",
//! "Requested"), and open the library page when the title is already there,
//! otherwise the Seerr title page.

use dioxus::prelude::*;
use lumara_core::model::{ImageKind, ImageRef};
use lumara_core::requests::{DiscoverItem, MediaStatus, WatchlistItem};
use lumara_integrations::DiscoverRow;
use lumara_platform::scene::Wide;

use super::{asset, gateway, status_label, use_requests};
use crate::app::Route;
use crate::components::{PlaceholderCard, Row};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::{Artwork, use_backdrop};
use crate::session::use_connection;
use crate::state::use_app;

/// Cards per discovery row (Seerr pages hold 20).
pub const ROW_SIZE: usize = 20;

/// A poster card for a Seerr title.
#[component]
pub fn DiscoverCard(item: DiscoverItem, group: String) -> Element {
    let conn = use_connection();
    let mut backdrop = use_backdrop();
    let server = conn.server();
    let poster = server
        .as_ref()
        .and_then(|s| asset(s, item.poster.as_deref()));
    let bd = crate::media::device_blurred(
        server
            .as_ref()
            .and_then(|s| asset(s, item.backdrop.as_deref())),
    );
    let wide = turns_into(
        item.item_id.as_deref(),
        server
            .as_ref()
            .and_then(|s| asset(s, item.backdrop.as_deref())),
    );
    let ahead = wide.clone();
    let year = item.year.map(|y| y.to_string()).unwrap_or_default();
    let kind = t(if item.is_tv() {
        "requests.kind.tv"
    } else {
        "requests.kind.movie"
    });
    let sub = if year.is_empty() {
        kind.to_string()
    } else {
        format!("{year} \u{00b7} {kind}")
    };
    let tag = status_label(
        if item.item_id.is_some() && item.status == MediaStatus::Unknown {
            MediaStatus::Available
        } else {
            item.status
        },
    );
    let title = item.title.clone();
    let nav = navigator();
    let id = format!("{group}-{}-{}", item.media_type, item.tmdb_id);
    let target = item.clone();
    let card = id.clone();
    rsx! {
        Focusable {
            id: "{id}",
            group: group,
            class: "lm-card",
            role: "listitem",
            label: format!("{title}. {sub}{}", tag.map(|t| format!(". {t}")).unwrap_or_default()),
            onfocus: move |_| {
                if bd.is_some() {
                    backdrop.url.set(bd.clone());
                }
                crate::scene::expect(ahead.as_ref());
            },
            onactivate: move |_| {
                let route = title_route(&target);
                crate::scene::open_from_card(&card, wide.as_ref(), move || { nav.push(route); });
            },
            div { class: "lm-card-frame",
                PosterArt { src: poster, title: title.clone() }
                if let Some(tag) = tag {
                    div { class: "lm-card-tags", "data-pos": "top", "aria-hidden": "true",
                        span { class: "lm-card-tag lm-card-tag-status", "{tag}" }
                    }
                }
            }
            div { class: "lm-card-title", "{title}" }
            div { class: "lm-card-sub", "{sub}" }
        }
    }
}

/// Poster artwork, or the title on a plain panel when there's no poster (a
/// blank card reads as "still loading").
#[component]
pub fn PosterArt(src: Option<String>, title: String) -> Element {
    match src {
        Some(src) => rsx! {
            Artwork { src: Some(src), blurhash: None, aspect: 2.0 / 3.0, alt: title, class: "lm-card-art".to_string() }
        },
        None => rsx! {
            div { class: "lm-art lm-card-art lm-art-missing", "aria-hidden": "true",
                span { "{title}" }
            }
        },
    }
}

/// The page of a Seerr title: its library page when it's in the library,
/// otherwise the Seerr title page.
/// What a card turns into while its page opens: the library's own picture for a
/// title that's in it (tag-less, see [`WatchlistCard`]), else the one that came
/// with the card.
fn turns_into(item_id: Option<&str>, listed: Option<String>) -> Option<Wide> {
    let url = match item_id {
        Some(id) => crate::media::full_width_url(&ImageRef {
            item_id: id.to_string(),
            kind: ImageKind::Backdrop,
            tag: String::new(),
            blurhash: None,
        }),
        None => listed,
    };
    url.map(|url| Wide { url, blur: None })
}

fn title_route(item: &DiscoverItem) -> Route {
    match &item.item_id {
        Some(id) => Route::Details { id: id.clone() },
        None => Route::RequestTitle {
            media: item.media_type.clone(),
            tmdb: item.tmdb_id,
        },
    }
}

/// Whether a card should show, given "hide titles already in the library".
pub fn keep(item: &DiscoverItem, hide_available: bool) -> bool {
    !(hide_available && item.in_library())
}

/// One discovery row from Seerr, with a "See all" card at the end. Hides
/// itself when Seerr isn't available or the row is empty.
#[component]
pub fn DiscoverRowView(
    row: DiscoverRow,
    title: String,
    /// Take focus to the first card once loaded (the first row of a screen).
    #[props(default)]
    focus_first: bool,
) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let app = use_app();
    let hide = app.flag("requests.hide_available", true);
    let data = use_resource(move || async move {
        let server = conn.server()?;
        gateway(&server).discover(row, 1).await.ok()
    });
    let key = row.key();
    if !requests.features.read().can_discover() {
        return rsx! {};
    }
    match data.read().clone() {
        None => rsx! {
            Row { id: key.clone(), title,
                for i in 0..6 { PlaceholderCard { key: "{i}", id: format!("{key}-ph-{i}"), group: key.clone(), style: crate::components::CardStyle::Poster } }
            }
        },
        Some(None) => rsx! {},
        Some(Some(page)) => {
            let items: Vec<DiscoverItem> = page
                .results
                .into_iter()
                .filter(|i| keep(i, hide))
                .take(ROW_SIZE)
                .collect();
            if items.is_empty() {
                return rsx! {};
            }
            let first = items
                .first()
                .map(|i| format!("{key}-{}-{}", i.media_type, i.tmdb_id));
            rsx! {
                if let Some(id) = first.filter(|_| focus_first) { crate::app::FocusWhenReady { id } }
                Row { id: key.clone(), title: title.clone(),
                    for item in items {
                        DiscoverCard { key: "{item.media_type}-{item.tmdb_id}", item: item.clone(), group: key.clone() }
                    }
                    SeeAllCard { row, group: key.clone(), title: title.clone() }
                }
            }
        }
    }
}

/// The last card of a discovery row: opens the whole list.
#[component]
fn SeeAllCard(row: DiscoverRow, group: String, title: String) -> Element {
    let nav = navigator();
    let label = t("requests.see_all").to_string();
    rsx! {
        Focusable { id: format!("{group}-all"), group, class: "lm-card lm-card-more", role: "listitem",
            label: format!("{label}: {title}"),
            onactivate: move |_| { nav.push(Route::DiscoverAll { row: row.key() }); },
            div { class: "lm-card-frame",
                div { class: "lm-art lm-card-art lm-card-more-art",
                    crate::icons::IconView { icon: crate::icons::Icon::ChevronRight }
                }
            }
            div { class: "lm-card-title", "{label}" }
        }
    }
}

/// A watchlist card: the library card's look, opening the library page when
/// the title is in, otherwise the Seerr title page.
#[component]
pub fn WatchlistCard(item: WatchlistItem, group: String) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let server = conn.server();
    // Library titles use the library's poster (tag-less: Jellyfin serves the
    // current one); others the plugin's.
    let poster = match (&item.item_id, &server) {
        (Some(id), Some(_)) => crate::media::sized_url(
            &lumara_core::model::ImageRef {
                item_id: id.clone(),
                kind: lumara_core::model::ImageKind::Primary,
                tag: String::new(),
                blurhash: None,
            },
            9.0,
        ),
        (None, Some(s)) => asset(s, item.poster.as_deref()),
        _ => None,
    };
    let year = item.year.map(|y| y.to_string()).unwrap_or_default();
    let tag = if item.item_id.is_some() {
        None
    } else {
        status_label(item.status)
    };
    let title = item.title.clone();
    let id = format!("{group}-{}-{}", item.media_type, item.tmdb_id);
    let card = id.clone();
    let wide = turns_into(item.item_id.as_deref(), None);
    let ahead = wide.clone();
    let (media, tmdb, item_id) = (item.media_type.clone(), item.tmdb_id, item.item_id.clone());
    rsx! {
        Focusable { id: "{id}", group, class: "lm-card", role: "listitem",
            label: format!("{title} {year}"),
            onfocus: move |_| crate::scene::expect(ahead.as_ref()),
            onactivate: move |_| {
                let route = match &item_id {
                    Some(id) => Route::Details { id: id.clone() },
                    None => Route::RequestTitle { media: media.clone(), tmdb },
                };
                crate::scene::open_from_card(&card, wide.as_ref(), move || { nav.push(route); });
            },
            div { class: "lm-card-frame",
                PosterArt { src: poster, title: title.clone() }
                if let Some(tag) = tag {
                    div { class: "lm-card-tags", "data-pos": "top", "aria-hidden": "true",
                        span { class: "lm-card-tag lm-card-tag-status", "{tag}" }
                    }
                }
            }
            div { class: "lm-card-title", "{title}" }
            if !year.is_empty() { div { class: "lm-card-sub", "{year}" } }
        }
    }
}

/// The watchlist as a Home row (hidden when empty).
#[component]
pub fn WatchlistRow() -> Element {
    let requests = use_requests();
    // Home is where people come back to: refresh so titles added in Seerr's
    // own pages show up.
    use_hook(move || requests.refresh_watchlist());
    let list = requests.watchlist.read().clone();
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        Row { id: "watchlist".to_string(), title: crate::i18n::row_label("watchlist").to_string(),
            for item in list {
                WatchlistCard { key: "{item.media_type}-{item.tmdb_id}", item: item.clone(), group: "watchlist".to_string() }
            }
        }
    }
}
