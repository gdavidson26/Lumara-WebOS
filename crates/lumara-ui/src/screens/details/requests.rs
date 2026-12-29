//! Requests and *arr tools on a library title's page:
//!
//! - a watchlist button (films and shows);
//! - "Request more" for shows with seasons the library doesn't have, and
//!   "Request in 4K" where Seerr allows it;
//! - "Report a problem" (films, shows, seasons, episodes);
//! - for admins, what Radarr/Sonarr and Bazarr know about the title, a search
//!   or subtitle search on demand, and links to the apps.
//!
//! Everything goes through the Companion plugin and hides itself when the
//! server doesn't offer it.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};
use lumara_core::requests::{ArrItemInfo, TitleDetails};

use crate::components::{Button, IconButton};
use crate::i18n::t;
use crate::icons::Icon;
use crate::requests::request_dialog::RequestDialog;
use crate::requests::{WatchTarget, gateway, use_requests};
use crate::session::use_connection;

/// Whether a title can go on the watchlist (films and shows).
pub fn watchable(item: &MediaItem) -> bool {
    matches!(item.kind, ItemKind::Movie | ItemKind::Series)
}

/// The watchlist toggle for the details page's button row.
#[component]
pub fn WatchButton(item: MediaItem) -> Element {
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let companion = crate::companion::use_companion();
    if !*companion.available.read() || !watchable(&item) {
        return rsx! {};
    }
    let on = requests.watching_item(&item.id);
    let id = item.id.clone();
    rsx! {
        IconButton { id: "details-watch", group: crate::focus::ACTIONS.to_string(), icon: if on { Icon::Check } else { Icon::Plus },
            label: t(if on { "requests.watchlist.remove" } else { "requests.watchlist.add" }).to_string(),
            pressed: on,
            onactivate: move |_| {
                let target = WatchTarget::Item(id.clone());
                spawn(async move {
                    let r = requests.set_watching(target, !on).await;
                    actions.flash(if r.ok {
                        t(if on { "requests.watchlist.removed" } else { "requests.watchlist.added" }).to_string()
                    } else {
                        r.message
                    });
                });
            } }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Open {
    None,
    Request,
    Request4k,
}

/// "Request more" and "Request in 4K", with a line about open requests.
/// Renders nothing without Seerr. (Reporting a problem is in the "..." menu.)
#[component]
pub fn RequestTools(item: MediaItem) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let features = requests.features.read().clone();
    let relevant = matches!(
        item.kind,
        ItemKind::Movie | ItemKind::Series | ItemKind::Season | ItemKind::Episode
    );
    let mut open = use_signal(|| Open::None);
    let item_id = item.id.clone();
    let enabled = features.can_discover() && relevant;
    let details = use_resource(move || {
        let id = item_id.clone();
        let _ = requests.revision.read();
        async move {
            if !enabled {
                return None;
            }
            gateway(&conn.server()?).title_for_item(&id).await.ok()
        }
    });
    if !enabled {
        return rsx! {};
    }
    let d: Option<TitleDetails> = details.read().clone().flatten();
    let show_page = matches!(item.kind, ItemKind::Series | ItemKind::Season);
    // "Request more" belongs on the show's page; a film in the library has nothing more to ask for.
    let more = d.as_ref().is_some_and(|d| d.can_request && show_page);
    let uhd = d.as_ref().is_some_and(|d| {
        d.can_request4k && matches!(item.kind, ItemKind::Movie | ItemKind::Series)
    });
    let note = d.as_ref().and_then(|d| {
        d.requests
            .iter()
            .find(|r| !r.seasons.is_empty() || d.item.media_type == "movie")
            .map(|r| {
                if r.seasons.is_empty() {
                    t("requests.note.requested").replace("{who}", &r.requested_by)
                } else {
                    t("requests.note.seasons_requested")
                        .replace(
                            "{list}",
                            &r.seasons
                                .iter()
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                                .join(", "),
                        )
                        .replace("{who}", &r.requested_by)
                }
            })
    });
    if !more && !uhd && note.is_none() {
        return rsx! {};
    }
    rsx! {
        if more || uhd { div { class: "lm-form-actions lm-request-tools",
            if more {
                Button { id: "details-request-more", icon: Some(Icon::Plus), label: t("requests.request_more").to_string(),
                    onactivate: move |_| open.set(Open::Request) }
            }
            if uhd {
                Button { id: "details-request-4k", label: t("requests.request_4k").to_string(), onactivate: move |_| open.set(Open::Request4k) }
            }
        } }
        if let Some(n) = note { p { class: "lm-hint", "{n}" } }
        match (open(), d) {
            (Open::Request, Some(d)) => rsx! { RequestDialog { details: d, is4k: false, onclose: move |_| open.set(Open::None) } },
            (Open::Request4k, Some(d)) => rsx! { RequestDialog { details: d, is4k: true, onclose: move |_| open.set(Open::None) } },
            _ => rsx! {},
        }
    }
}

/// What Radarr/Sonarr and Bazarr know about the title (admins only).
#[component]
pub fn ArrPanel(item: MediaItem) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let admin = *conn.admin.read() && requests.features.read().admin;
    let relevant = matches!(
        item.kind,
        ItemKind::Movie | ItemKind::Series | ItemKind::Season | ItemKind::Episode
    );
    let item_id = item.id.clone();
    let info = use_resource(move || {
        let id = item_id.clone();
        async move {
            if !(admin && relevant) {
                return None;
            }
            gateway(&conn.server()?).arr_item(&id).await.ok()
        }
    });
    let mut busy = use_signal(|| false);
    let Some(Some(info)) = info.read().clone() else {
        return rsx! {};
    };
    let pointer = crate::state::use_app().form() != crate::form::FormFactor::Tv;
    let search_id = item.id.clone();
    // Callback: two buttons share it (a Callback is Copy; a closure holding the id isn't).
    let run = Callback::new(move |subtitles: bool| {
        if *busy.peek() {
            return;
        }
        let id = search_id.clone();
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let r = gateway(&server).arr_search(&id, subtitles).await;
                actions.flash(match r {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                });
            }
            busy.set(false);
        });
    });
    let summary = arr_summary(&info);
    let app = t(if info.service == "sonarr" {
        "downloads.source.sonarr"
    } else {
        "downloads.source.radarr"
    });
    let heading = t("arr.in_app").replace("{app}", app);
    let tags = t("arr.tags").replace("{list}", &info.tags.join(", "));
    let subtitles = info.bazarr.as_ref().map(|b| {
        if b.missing.is_empty() {
            t("arr.subtitles_complete").to_string()
        } else {
            t("arr.subtitles_missing").replace("{list}", &b.missing.join(", "))
        }
    });
    rsx! {
        section { class: "lm-arr-panel", "aria-label": "{t(\"arr.title\")}",
            h2 { class: "lm-row-title", "{heading}" }
            p { class: "lm-facts", "{summary}" }
            if !info.tags.is_empty() { p { class: "lm-hint", "{tags}" } }
            if let Some(s) = subtitles { p { class: "lm-hint", "{s}" } }
            div { class: "lm-form-actions",
                Button { id: "arr-search", label: t("arr.search").to_string(), disabled: busy(), onactivate: move |_| run.call(false) }
                if info.bazarr.as_ref().is_some_and(|b| !b.missing.is_empty()) {
                    Button { id: "arr-subtitles", label: t("arr.find_subtitles").to_string(), disabled: busy(), onactivate: move |_| run.call(true) }
                }
            }
            if pointer && !info.links.is_empty() {
                div { class: "lm-links",
                    for l in info.links.iter() {
                        a { key: "{l.name}", class: "lm-link", href: "{l.url}", target: "_blank", rel: "noopener noreferrer",
                            "{open_in(&l.name)}" }
                    }
                }
            }
        }
    }
}

fn open_in(app: &str) -> String {
    t("arr.open_in").replace("{app}", app)
}

/// "Monitored · HD-1080p · 1080p Bluray · 4.2 GB".
fn arr_summary(info: &ArrItemInfo) -> String {
    let mut parts = vec![
        t(if info.monitored {
            "arr.monitored"
        } else {
            "arr.unmonitored"
        })
        .to_string(),
    ];
    if !info.profile.is_empty() {
        parts.push(t("arr.profile").replace("{p}", &info.profile));
    }
    if !info.files.is_empty() {
        parts.push(if info.files == "Missing" {
            t("arr.missing").to_string()
        } else {
            info.files.clone()
        });
    }
    if info.size_on_disk > 0 {
        parts.push(crate::screens::requests::size_text(info.size_on_disk));
    }
    parts.join(" \u{00b7} ")
}
