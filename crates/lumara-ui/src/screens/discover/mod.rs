//! Discover: what's trending, popular and coming soon, from Seerr (through the
//! Companion plugin), with genres to browse. Anything not in the library can
//! be requested from its title page ([`title::RequestTitle`]).
//!
//! The rows hide titles already in the library when "Hide titles you
//! already have" is on (Settings, Requests), so discovery is about what's new.

pub mod title;

use dioxus::prelude::*;
use lumara_core::requests::{BrowseOption, DiscoverItem};
use lumara_integrations::DiscoverRow;

use crate::app::{Route, use_initial_focus};
use crate::components::Row;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::Artwork;
use crate::requests::cards::{DiscoverCard, DiscoverRowView, keep};
use crate::requests::{asset, gateway, use_requests};
use crate::session::use_connection;
use crate::state::use_app;

/// The Discover screen.
#[component]
pub fn Discover() -> Element {
    let requests = use_requests();
    use_initial_focus("");
    let features = requests.features.read().clone();
    if !*requests.loaded.read() {
        return rsx! { crate::fault::screens::Loading { } };
    }
    if !features.can_discover() {
        return rsx! { NotAvailable {} };
    }
    rsx! {
        section { class: "lm-discover",
            header { class: "lm-page-head", h1 { "{t(\"discover.title\")}" } }
            if features.parental_limit { p { class: "lm-hint", "{t(\"discover.limited\")}" } }
            DiscoverRowView { row: DiscoverRow::Trending, title: t("discover.trending").to_string(), focus_first: true }
            DiscoverRowView { row: DiscoverRow::PopularMovies, title: t("discover.popular_movies").to_string() }
            DiscoverRowView { row: DiscoverRow::PopularTv, title: t("discover.popular_tv").to_string() }
            DiscoverRowView { row: DiscoverRow::UpcomingMovies, title: t("discover.upcoming_movies").to_string() }
            DiscoverRowView { row: DiscoverRow::UpcomingTv, title: t("discover.upcoming_tv").to_string() }
            Genres { media_type: "movie".to_string() }
            Genres { media_type: "tv".to_string() }
            Companies { kind: "network".to_string() }
            Companies { kind: "studio".to_string() }
        }
    }
}

/// Shown when the server has no Seerr, or this person has no Seerr account.
#[component]
fn NotAvailable() -> Element {
    let requests = use_requests();
    let f = requests.features.read().clone();
    let key = if f.seerr {
        "discover.no_account"
    } else {
        "discover.no_seerr"
    };
    rsx! {
        section { class: "lm-discover",
            header { class: "lm-page-head", h1 { "{t(\"discover.title\")}" } }
            p { class: "lm-empty", "{t(key)}" }
        }
    }
}

/// Genre tiles for films or shows; each opens that genre's full list.
#[component]
fn Genres(media_type: String) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let mt = media_type.clone();
    let genres = use_resource(move || {
        let mt = mt.clone();
        async move { gateway(&conn.server()?).genres(&mt).await.ok() }
    });
    let list: Vec<BrowseOption> = genres.read().clone().flatten().unwrap_or_default();
    if list.is_empty() {
        return rsx! {};
    }
    let tv = media_type == "tv";
    let group = format!("genres-{media_type}");
    let title = t(if tv {
        "discover.genres_tv"
    } else {
        "discover.genres_movies"
    });
    let server = conn.server();
    rsx! {
        Row { id: group.clone(), title: title.to_string(),
            for g in list {
                {
                    let row = if tv { DiscoverRow::TvGenre(g.id) } else { DiscoverRow::MovieGenre(g.id) };
                    let src = server.as_ref().and_then(|s| asset(s, g.backdrop.as_deref()));
                    rsx! {
                        Focusable { key: "{g.id}", id: format!("{group}-{}", g.id), group: group.clone(), class: "lm-card lm-card-landscape lm-genre-tile",
                            role: "listitem", label: g.name.clone(),
                            onactivate: move |_| { nav.push(Route::DiscoverAll { row: row.key() }); },
                            div { class: "lm-card-frame",
                                Artwork { src, blurhash: None, aspect: 16.0 / 9.0, alt: String::new(), class: "lm-card-art".to_string() }
                                div { class: "lm-genre-name", "{g.name}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// TV networks or film studios as logo tiles; each opens everything from it.
/// Logos are drawn without their colors (CSS filter) so dark and light logos both
/// read on every theme. A Companion plugin from 1.3 on asks TMDB for them in two
/// light shades, which keeps the letters inside a filled shape like the Warner
/// Bros. shield; an older plugin's logos are flattened to one tone.
#[component]
fn Companies(kind: String) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let k = kind.clone();
    let list = use_resource(move || {
        let k = k.clone();
        async move { gateway(&conn.server()?).companies(&k, None).await.ok() }
    });
    let list: Vec<BrowseOption> = list.read().clone().flatten().unwrap_or_default();
    if list.is_empty() {
        return rsx! {};
    }
    let network = kind == "network";
    let group = format!("companies-{kind}");
    let title = t(if network {
        "discover.networks"
    } else {
        "discover.studios"
    });
    let server = conn.server();
    rsx! {
        Row { id: group.clone(), title: title.to_string(),
            for c in list {
                {
                    let row = if network { DiscoverRow::Network(c.id) } else { DiscoverRow::Studio(c.id) };
                    let src = server.as_ref().and_then(|s| asset(s, c.backdrop.as_deref()));
                    rsx! {
                        Focusable { key: "{c.id}", id: format!("{group}-{}", c.id), group: group.clone(), class: "lm-card lm-card-landscape lm-company-tile",
                            role: "listitem", label: c.name.clone(),
                            onactivate: move |_| { nav.push(Route::DiscoverAll { row: row.key() }); },
                            div { class: "lm-card-frame",
                                if let Some(src) = src {
                                    img { class: "lm-company-logo", "data-shaded": if two_shades(&src) { "true" }, src, alt: "", draggable: "false" }
                                } else {
                                    div { class: "lm-genre-name", "{c.name}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Whether a logo's address asks TMDB for the two-shade version (the plugin's
/// `ImageSigner.LogoSize`), so its shading is worth keeping.
fn two_shades(src: &str) -> bool {
    src.contains("duotone")
}

/// A whole discovery list as a grid ("See all", or a genre), loading more
/// pages as the last cards come into focus.
#[component]
pub fn DiscoverAll(row: String) -> Element {
    rsx! {
        for key in [row] {
            DiscoverAllScreen { key: "{key}", row: key.clone() }
        }
    }
}

#[component]
fn DiscoverAllScreen(row: String) -> Element {
    let conn = use_connection();
    let app = use_app();
    let hide = app.flag("requests.hide_available", true);
    let parsed = DiscoverRow::from_key(&row);
    let mut items = use_signal(Vec::<DiscoverItem>::new);
    let mut page = use_signal(|| 0u32);
    let mut total = use_signal(|| 1u32);
    let mut loading = use_signal(|| false);
    // Genre, network or studio name for the heading.
    let mut genre_name = use_signal(|| None::<String>);
    use_initial_focus("");
    let mut load_more = move || {
        let Some(row) = parsed else { return };
        if *loading.peek() || *page.peek() >= *total.peek() {
            return;
        }
        let next = *page.peek() + 1;
        loading.set(true);
        spawn(async move {
            if let Some(server) = conn.server()
                && let Ok(p) = gateway(&server).discover(row, next).await
            {
                total.set(p.total_pages.max(1));
                page.set(next);
                let mut list = items.peek().clone();
                for i in p.results {
                    if !list
                        .iter()
                        .any(|x| x.media_type == i.media_type && x.tmdb_id == i.tmdb_id)
                    {
                        list.push(i);
                    }
                }
                items.set(list);
            } else {
                total.set(0);
            }
            loading.set(false);
        });
    };
    use_hook(load_more);
    // Genre names come from the genre list (the row key only has the id).
    use_hook(move || {
        if let Some((kind, id)) = parsed.and_then(DiscoverRow::company) {
            spawn(async move {
                if let Some(server) = conn.server()
                    && let Ok(list) = gateway(&server).companies(kind, Some(id)).await
                {
                    genre_name.set(list.into_iter().next().map(|c| c.name));
                }
            });
        }
        if let Some(DiscoverRow::MovieGenre(id) | DiscoverRow::TvGenre(id)) = parsed {
            let media = if matches!(parsed, Some(DiscoverRow::TvGenre(_))) {
                "tv"
            } else {
                "movie"
            };
            spawn(async move {
                if let Some(server) = conn.server()
                    && let Ok(list) = gateway(&server).genres(media).await
                {
                    genre_name.set(list.into_iter().find(|g| g.id == id).map(|g| g.name));
                }
            });
        }
    });
    let Some(parsed) = parsed else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"details.not_found\")}" } };
    };
    let heading = match parsed {
        DiscoverRow::Trending => t("discover.trending").to_string(),
        DiscoverRow::PopularMovies => t("discover.popular_movies").to_string(),
        DiscoverRow::PopularTv => t("discover.popular_tv").to_string(),
        DiscoverRow::UpcomingMovies => t("discover.upcoming_movies").to_string(),
        DiscoverRow::UpcomingTv => t("discover.upcoming_tv").to_string(),
        DiscoverRow::MovieGenre(_)
        | DiscoverRow::TvGenre(_)
        | DiscoverRow::Network(_)
        | DiscoverRow::Studio(_) => genre_name().unwrap_or_else(|| t("discover.title").to_string()),
    };
    let shown: Vec<DiscoverItem> = items
        .read()
        .iter()
        .filter(|i| keep(i, hide))
        .cloned()
        .collect();
    let count = shown.len();
    rsx! {
        section { class: "lm-discover",
            header { class: "lm-page-head", h1 { "{heading}" } }
            div { class: "lm-grid", role: "list",
                for (i, item) in shown.into_iter().enumerate() {
                    div { key: "{item.media_type}-{item.tmdb_id}", class: "lm-grid-cell",
                        onfocusin: move |_| { if i + 8 >= count { load_more(); } },
                        DiscoverCard { item: item.clone(), group: "discover-grid".to_string() }
                    }
                }
            }
            if loading() { crate::fault::screens::Loading { } }
            if !loading() && count == 0 { p { class: "lm-empty", "{t(\"discover.empty\")}" } }
            if !loading() && page() < total() && count > 0 {
                div { class: "lm-grid-more",
                    crate::components::Button { id: "discover-more", label: t("admin.more").to_string(), onactivate: move |_| load_more() }
                }
            }
        }
    }
}
