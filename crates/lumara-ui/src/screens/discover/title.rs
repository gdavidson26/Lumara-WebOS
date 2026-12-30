//! The page for a title from Seerr: what it is, whether the library has it,
//! who asked for it, and the buttons to request it (or some of its seasons,
//! or the 4K copy), approve or withdraw a request, add it to the watchlist or
//! report a problem. Library titles link to their library page.

use dioxus::prelude::*;
use lumara_core::requests::{
    DiscoverPage, MediaStatus, ReleaseDate, ReleaseKind, RequestInfo, RequestStatus, TitleDetails,
};
use lumara_integrations::RequestAction;

use crate::app::{FocusWhenReady, Route};
use crate::components::{Button, IconButton, Row};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::media::{Artwork, device_blurred, use_backdrop};
use crate::requests::cards::{DiscoverCard, keep};
use crate::requests::end_request::EndRequest;
use crate::requests::report::{ReportDialog, ReportTarget};
use crate::requests::request_dialog::RequestDialog;
use crate::requests::{WatchTarget, asset, gateway, status_label, use_requests};
use crate::session::use_connection;
use crate::state::use_app;

/// A Seerr title page (`/title/:media/:tmdb`). Keyed so a recommendation
/// opened from here loads fresh.
#[component]
pub fn RequestTitle(media: String, tmdb: u64) -> Element {
    rsx! {
        for key in [format!("{media}-{tmdb}")] {
            TitleScreen { key: "{key}", media: media.clone(), tmdb }
        }
    }
}

/// Which dialog is open.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    None,
    Request,
    Request4k,
    Report,
}

#[component]
fn TitleScreen(media: String, tmdb: u64) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let mut backdrop = use_backdrop();
    let nav = navigator();
    let mt = media.clone();
    let mut shown = use_signal(|| None::<TitleDetails>);
    let details = use_resource(move || {
        let mt = mt.clone();
        // Reload after a request, approval or watchlist change.
        let _ = requests.revision.read();
        async move {
            let fresh = gateway(&conn.server()?).title(&mt, tmdb).await.ok();
            // One reload that fails doesn't take away a page that's there.
            fresh.or_else(|| shown.peek().clone())
        }
    });
    use_effect(move || shown.set(details.read().clone().flatten()));
    let entrance = crate::scene::use_entrance(move || details.read().is_some());
    let mut open = use_signal(|| Open::None);
    let mut busy = use_signal(|| false);
    // The request being declined or withdrawn, while that is asked about.
    let mut ending = use_signal(|| None::<(RequestInfo, RequestAction)>);

    let Some(loaded) = details.read().clone() else {
        return rsx! {
            div { class: if entrance.is_some() { "lm-step-wait" }, crate::fault::screens::Loading { } }
        };
    };
    let Some(d) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"requests.title.unavailable\")}" } };
    };
    let server = conn.server();
    let back = server
        .as_ref()
        .and_then(|s| asset(s, d.item.backdrop.as_deref()));
    // Set or cleared: a title without art doesn't keep the previous picture.
    let tint = device_blurred(back.clone());
    if *backdrop.url.peek() != tint {
        backdrop.url.set(tint);
    }
    let features = requests.features.read().clone();
    let meta = meta_line(&d);
    let status = status_text(&d);
    let releases = release_lines(&d);
    let in_library = d.item.item_id.clone();
    let watching = requests.watching(&d.item.media_type, d.item.tmdb_id);
    let watch_target = WatchTarget::Title {
        media_type: d.item.media_type.clone(),
        tmdb_id: d.item.tmdb_id,
        title: d.item.title.clone(),
    };
    let toggle_watch = move |_| {
        let target = watch_target.clone();
        spawn(async move {
            let r = requests.set_watching(target, !watching).await;
            actions.flash(if r.ok {
                t(if watching {
                    "requests.watchlist.removed"
                } else {
                    "requests.watchlist.added"
                })
                .to_string()
            } else {
                r.message
            });
        });
    };
    // The viewer's own pending request (to withdraw) and one they may decide on.
    let mine = d
        .requests
        .iter()
        .find(|r| r.mine && r.can_cancel && r.status == RequestStatus::Pending)
        .cloned();
    let decide = d.requests.iter().find(|r| r.can_approve).cloned();
    let mut act = move |id: u64, action: RequestAction| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let r = gateway(&server).request_action(id, action).await;
                actions.flash(match r {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                });
                requests.changed();
            }
            busy.set(false);
        });
    };
    let primary_request = d.can_request && in_library.is_none();
    // The watchlist button when there's nothing to open or ask for.
    let first = if in_library.is_some() || d.can_request {
        "title-primary"
    } else {
        "title-watch"
    };
    let report_target = ReportTarget::Title {
        media_type: d.item.media_type.clone(),
        tmdb_id: d.item.tmdb_id,
        name: d.item.title.clone(),
    };
    // Problems are about files people can watch: only once it's (partly) in the library.
    let can_report = features.create_issues
        && d.media_id.is_some()
        && matches!(
            d.item.status,
            lumara_core::requests::MediaStatus::Available
                | lumara_core::requests::MediaStatus::Partial
        );
    let tv = d.item.is_tv();
    // Companies with an id become links (below); the rest stay plain facts.
    let facts = d
        .companies
        .iter()
        .filter(|c| !d.company_links.iter().any(|l| &l.name == *c))
        .cloned()
        .chain(d.collection_name.clone())
        .collect::<Vec<_>>()
        .join(" \u{00b7} ");
    let label_request = t(
        if tv && d.item.status == lumara_core::requests::MediaStatus::Partial {
            "requests.request_more"
        } else {
            "requests.request"
        },
    );

    rsx! {
        FocusWhenReady { id: first.to_string() }
        section { class: "lm-details", "data-step": entrance.map(crate::scene::Entrance::attr),
            div { class: "lm-details-banner",
                Artwork { src: back, blurhash: None, aspect: 16.0 / 9.0, alt: String::new(), class: "lm-spotlight-art".to_string() }
                div { class: "lm-spotlight-shade" }
            }
            div { class: "lm-details-body",
                h1 { class: "lm-spotlight-title", "{d.item.title}" }
                p { class: "lm-meta", "{meta}" }
                if let Some(s) = status.clone() { p { class: "lm-request-status", role: "status", "{s}" } }
                for s in releases { p { class: "lm-request-release", "{s}" } }
                if let Some(p) = d.progress {
                    div { class: "lm-progress lm-progress-inline", div { class: "lm-progress-fill", style: "width: {p * 100.0:.1}%;" } }
                }
                if !d.tagline.is_empty() { p { class: "lm-tagline", "{d.tagline}" } }
                if !d.item.overview.is_empty() { p { class: "lm-overview", "{d.item.overview}" } }
                if !facts.is_empty() { p { class: "lm-facts", "{facts}" } }
                CompanyLinks { links: d.company_links.clone(), tv }
                div { class: "lm-form-actions",
                    if let Some(id) = in_library.clone() {
                        Button { id: "title-primary", group: crate::focus::ACTIONS.to_string(), primary: true, label: t("requests.open_library").to_string(),
                            onactivate: move |_| { nav.push(Route::Details { id: id.clone() }); } }
                    }
                    if d.can_request {
                        Button { id: if primary_request { "title-primary".to_string() } else { "title-request".to_string() }, group: crate::focus::ACTIONS.to_string(),
                            primary: primary_request, label: label_request.to_string(),
                            onactivate: move |_| open.set(Open::Request) }
                    }
                    if d.can_request4k {
                        Button { id: "title-request-4k", group: crate::focus::ACTIONS.to_string(), label: t("requests.request_4k").to_string(), onactivate: move |_| open.set(Open::Request4k) }
                    }
                    if let Some(r) = decide.clone() {
                        Button { id: "title-approve", group: crate::focus::ACTIONS.to_string(), label: t("requests.approve").to_string(), disabled: busy(),
                            onactivate: move |_| act(r.id, RequestAction::Approve) }
                    }
                    if let Some(r) = decide.clone() {
                        Button { id: "title-decline", group: crate::focus::ACTIONS.to_string(), label: t("requests.decline").to_string(), disabled: busy(),
                            onactivate: move |_| ending.set(Some((r.clone(), RequestAction::Decline))) }
                    }
                    if let Some(r) = mine.clone().filter(|_| decide.is_none()) {
                        Button { id: "title-withdraw", group: crate::focus::ACTIONS.to_string(), label: t("requests.withdraw").to_string(), disabled: busy(),
                            onactivate: move |_| ending.set(Some((r.clone(), RequestAction::Cancel))) }
                    }
                    IconButton { id: "title-watch", group: crate::focus::ACTIONS.to_string(),
                        icon: if watching { Icon::Check } else { Icon::Plus },
                        label: t(if watching { "requests.watchlist.remove" } else { "requests.watchlist.add" }).to_string(),
                        pressed: watching, onactivate: toggle_watch }
                    if can_report {
                        IconButton { id: "title-report", group: crate::focus::ACTIONS.to_string(), icon: Icon::Flag, label: t("requests.issue.report").to_string(),
                            onactivate: move |_| open.set(Open::Report) }
                    }
                }
                if !features.linked { p { class: "lm-hint", "{t(\"discover.no_account\")}" } }
            }
        }
        if tv && !d.seasons.is_empty() { Seasons { details: d.clone() } }
        if !d.cast.is_empty() { Cast { details: d.clone() } }
        Related { media: d.item.media_type.clone(), tmdb: d.item.tmdb_id, similar: false }
        Related { media: d.item.media_type.clone(), tmdb: d.item.tmdb_id, similar: true }
        match open() {
            Open::Request => rsx! { RequestDialog { details: d.clone(), is4k: false, onclose: move |_| open.set(Open::None) } },
            Open::Request4k => rsx! { RequestDialog { details: d.clone(), is4k: true, onclose: move |_| open.set(Open::None) } },
            Open::Report => rsx! { ReportDialog { target: report_target.clone(), onclose: move |_| open.set(Open::None) } },
            Open::None => rsx! {},
        }
        if let Some((r, action)) = ending() {
            EndRequest { scope: "title-end", request: r.clone(), action, onconfirm: move |_| act(r.id, action), onclose: move |_| ending.set(None) }
        }
    }
}

/// "2024 · 2h 46m · PG-13 · Science Fiction, Adventure".
fn meta_line(d: &TitleDetails) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(y) = d.item.year {
        parts.push(y.to_string());
    }
    if let Some(m) = d.runtime {
        parts.push(if m >= 60 {
            format!("{}h {}m", m / 60, m % 60)
        } else {
            format!("{m} min")
        });
    }
    if let Some(c) = d.certification.as_ref().filter(|c| !c.is_empty()) {
        parts.push(c.clone());
    }
    if !d.genres.is_empty() {
        parts.push(
            d.genres
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    parts.join(" \u{00b7} ")
}

/// When a title someone asked for comes out.
fn release_lines(d: &TitleDetails) -> Vec<String> {
    let Some(request) = d
        .requests
        .iter()
        .find(|r| matches!(r.status, RequestStatus::Pending | RequestStatus::Approved))
        .filter(|_| d.item.status != MediaStatus::Available)
    else {
        return Vec::new();
    };
    // An older plugin says nothing with the request; the title has its own date.
    let own = d.date.clone().map(|date| ReleaseDate {
        date,
        kind: ReleaseKind::Release,
    });
    let known = match request.releases.as_slice() {
        [] => own.as_slice(),
        some => some,
    };
    known
        .iter()
        .filter_map(crate::requests::release_text)
        .collect()
}

/// Where the title stands for this household, in one line.
fn status_text(d: &TitleDetails) -> Option<String> {
    if let Some(p) = d.progress {
        return Some(t("requests.downloading").replace("{p}", &format!("{:.0}", p * 100.0)));
    }
    if let Some(r) = d
        .requests
        .iter()
        .find(|r| r.status == RequestStatus::Pending)
    {
        return Some(t("requests.requested_by").replace("{who}", &r.requested_by));
    }
    if let Some(r) = d
        .requests
        .iter()
        .find(|r| r.status == RequestStatus::Approved)
    {
        return Some(t("requests.approved_for").replace("{who}", &r.requested_by));
    }
    status_label(d.item.status).map(str::to_string)
}

/// Each season with its status.
#[component]
fn Seasons(details: TitleDetails) -> Element {
    rsx! {
        section { class: "lm-request-seasons", "aria-label": "{t(\"requests.dialog.seasons\")}",
            h2 { class: "lm-row-title", "{t(\"requests.dialog.seasons\")}" }
            ul { class: "lm-plain-list",
                for s in details.seasons.iter() {
                    {
                        let status = if s.requested { Some(t("requests.status.pending")) } else { status_label(s.status) };
                        let episodes = crate::i18n::count(s.episodes as usize, "requests.episodes_one", "requests.episodes_count");
                        rsx! {
                            li { key: "{s.number}", class: "lm-plain-row",
                                span { class: "lm-plain-main", "{s.name}" }
                                span { class: "lm-plain-detail", "{episodes}" }
                                if let Some(st) = status { span { class: "lm-status-pill", "{st}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The cast from TMDB (photos through the server). Focusable so the remote
/// can scroll the row; there's no person page for people outside the library.
#[component]
fn Cast(details: TitleDetails) -> Element {
    let conn = use_connection();
    let server = conn.server();
    rsx! {
        Row { id: "title-cast".to_string(), title: t("details.cast").to_string(),
            for (i, p) in details.cast.iter().enumerate() {
                {
                    let src = server.as_ref().and_then(|s| asset(s, p.photo.as_deref()));
                    rsx! {
                        Focusable { key: "{i}", id: format!("title-cast-{i}"), group: "title-cast".to_string(), class: "lm-person", role: "listitem",
                            label: format!("{} {}", p.name, p.role),
                            Artwork { src, blurhash: None, aspect: 1.0, alt: p.name.clone(), fallback: crate::media::initials(&p.name), class: "lm-person-photo".to_string() }
                            div { class: "lm-card-title", "{p.name}" }
                            if !p.role.is_empty() { div { class: "lm-card-sub", "{p.role}" } }
                        }
                    }
                }
            }
        }
    }
}

/// Recommendations or similar titles.
#[component]
fn Related(media: String, tmdb: u64, similar: bool) -> Element {
    let conn = use_connection();
    let app = use_app();
    let hide = app.flag("requests.hide_available", true);
    let mt = media.clone();
    let data = use_resource(move || {
        let mt = mt.clone();
        async move {
            gateway(&conn.server()?)
                .related(&mt, tmdb, similar, 1)
                .await
                .ok()
        }
    });
    let page: DiscoverPage = data.read().clone().flatten().unwrap_or_default();
    let items: Vec<_> = page
        .results
        .into_iter()
        .filter(|i| keep(i, hide))
        .take(20)
        .collect();
    if items.is_empty() {
        return rsx! {};
    }
    let group = if similar {
        "title-similar"
    } else {
        "title-recommended"
    };
    let title = t(if similar {
        "requests.similar"
    } else {
        "requests.recommended"
    });
    rsx! {
        Row { id: group.to_string(), title: title.to_string(),
            for item in items {
                DiscoverCard { key: "{item.media_type}-{item.tmdb_id}", item: item.clone(), group: group.to_string() }
            }
        }
    }
}

/// A title's networks (shows) or studios (films) as links to everything else
/// from them on Discover.
#[component]
fn CompanyLinks(links: Vec<lumara_core::requests::BrowseOption>, tv: bool) -> Element {
    let nav = navigator();
    if links.is_empty() {
        return rsx! {};
    }
    let last = links.len() - 1;
    rsx! {
        p { class: "lm-genres",
            for (i, c) in links.into_iter().enumerate() {
                {
                    let row = if tv {
                        lumara_integrations::DiscoverRow::Network(c.id)
                    } else {
                        lumara_integrations::DiscoverRow::Studio(c.id)
                    };
                    let label = t("discover.company_link").replace("{name}", &c.name);
                    rsx! {
                        Focusable { key: "{c.id}", id: format!("company-{}", c.id), group: "title-companies".to_string(), class: "lm-tag-link",
                            role: "link", label,
                            onactivate: move |_| { nav.push(Route::DiscoverAll { row: row.key() }); },
                            "{c.name}"
                        }
                        if i < last { span { class: "lm-tag-sep", "aria-hidden": "true", "\u{00b7}" } }
                    }
                }
            }
        }
    }
}
