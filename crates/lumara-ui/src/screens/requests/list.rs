//! The Requests tab: the person's Seerr requests (or everyone's, for people
//! who manage them), with approve, decline and withdraw, download progress,
//! and the request quota.

use dioxus::prelude::*;
use lumara_core::requests::{RequestInfo, RequestPage, RequestStatus};
use lumara_integrations::RequestAction;

use crate::app::Route;
use crate::components::{Button, EmptyState};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::requests::cards::PosterArt;
use crate::requests::end_request::{EndRequest, cancel_label};
use crate::requests::request_dialog::quota_text;
use crate::requests::{asset, gateway, status_label, use_requests};
use crate::session::use_connection;

const FILTERS: [&str; 5] = ["all", "pending", "processing", "available", "failed"];

/// The request list with filters and paging.
#[component]
pub fn RequestList() -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let nav = navigator();
    let manage = requests.features.read().manage_requests;
    let mut everyone = use_signal(move || manage);
    let mut filter = use_signal(|| "all");
    let mut pages = use_signal(|| 1u32);
    let list = use_resource(move || {
        let (all, f, n) = (everyone(), filter(), pages());
        let _ = requests.revision.read();
        async move {
            let server = conn.server()?;
            let g = gateway(&server);
            let mut out = RequestPage::default();
            for p in 1..=n {
                let page = g.requests(all, f, p).await.ok()?;
                out.total_pages = page.total_pages;
                out.page = p;
                out.results.extend(page.results);
            }
            Some(out)
        }
    });
    let quota = use_resource(move || {
        let _ = requests.revision.read();
        async move { gateway(&conn.server()?).quota().await.ok() }
    });
    let quota_lines: Vec<String> = quota
        .read()
        .as_ref()
        .copied()
        .flatten()
        .map(|q| {
            [quota_text(q.movie, false), quota_text(q.tv, true)]
                .into_iter()
                .flatten()
                .collect()
        })
        .unwrap_or_default();
    let data = list.read().clone();
    rsx! {
        div { class: "lm-request-filters",
            if manage {
                for (key, all) in [("requests.scope.mine", false), ("requests.scope.all", true)] {
                    Focusable { key: "{key}", id: format!("req-scope-{all}"), group: "req-filters".to_string(), class: "lm-chip-toggle",
                        current: everyone() == all, onactivate: move |_| { everyone.set(all); pages.set(1); },
                        "{t(key)}"
                    }
                }
                span { class: "lm-filter-gap" }
            }
            for f in FILTERS {
                Focusable { key: "{f}", id: format!("req-filter-{f}"), group: "req-filters".to_string(), class: "lm-chip-toggle",
                    current: filter() == f, onactivate: move |_| { filter.set(f); pages.set(1); },
                    "{filter_label(f)}"
                }
            }
        }
        for q in quota_lines { p { key: "{q}", class: "lm-hint lm-req-quota", "{q}" } }
        match data {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! {
                EmptyState { icon: Icon::Info, problem: true, title: t("requests.load_failed").to_string(),
                    Button { id: "req-retry", label: t("fault.try_again").to_string(), onactivate: move |_| requests.changed() }
                }
            },
            Some(Some(page)) if page.results.is_empty() => rsx! {
                EmptyState { icon: Icon::Film, title: t("requests.none").to_string(),
                    if filter() != "all" {
                        Button { id: "req-show-all", label: t("requests.show_all").to_string(), onactivate: move |_| { filter.set("all"); pages.set(1); } }
                    } else {
                        Button { id: "req-discover", label: t("requests.find_titles").to_string(), onactivate: move |_| { nav.push(Route::Discover {}); } }
                    }
                }
            },
            Some(Some(page)) => rsx! {
                ul { class: "lm-req-list",
                    for r in page.results.iter() {
                        RequestRow { key: "{r.id}", request: r.clone() }
                    }
                }
                if page.page < page.total_pages {
                    div { class: "lm-grid-more",
                        Button { id: "req-more", label: t("admin.more").to_string(), onactivate: move |_| pages += 1 }
                    }
                }
            },
        }
    }
}

fn filter_label(f: &str) -> &'static str {
    t(&format!("requests.filter.{f}"))
}

/// One request: poster, title, who and when, status, progress and actions.
#[component]
fn RequestRow(request: RequestInfo) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let nav = navigator();
    let mut busy = use_signal(|| false);
    // Declining or removing it, while that is being asked about.
    let mut ending = use_signal(|| None::<RequestAction>);
    let server = conn.server();
    let poster = server
        .as_ref()
        .and_then(|s| asset(s, request.poster.as_deref()));
    let r = request.clone();
    let id = r.id;
    let mut act = move |action: RequestAction| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let res = gateway(&server).request_action(id, action).await;
                actions.flash(match res {
                    Ok(x) => x.message,
                    Err(_) => t("requests.failed").to_string(),
                });
                requests.changed();
            }
            busy.set(false);
        });
    };
    let what = describe(&r);
    let status = request_status(&r);
    let releases: Vec<String> = r
        .releases
        .iter()
        .filter_map(crate::requests::release_text)
        .collect();
    let spoken = [&r.title, &what, &status]
        .into_iter()
        .chain(&releases)
        .cloned()
        .collect::<Vec<_>>()
        .join(". ");
    let when = crate::time::local_when(&r.created);
    let who = if r.mine {
        t("requests.by_you").to_string()
    } else {
        t("requests.by").replace("{who}", &r.requested_by)
    };
    let (media, tmdb, item) = (r.media_type.clone(), r.tmdb_id, r.item_id.clone());
    rsx! {
        li { class: "lm-req-row",
            Focusable { id: format!("req-{id}"), group: "req-list".to_string(), class: "lm-req-main",
                label: spoken,
                onactivate: move |_| {
                    match &item {
                        Some(i) => { nav.push(Route::Details { id: i.clone() }); }
                        None => { nav.push(Route::RequestTitle { media: media.clone(), tmdb }); }
                    }
                },
                div { class: "lm-req-thumb", PosterArt { src: poster, title: r.title.clone() } }
                div { class: "lm-req-text",
                    div { class: "lm-req-title", "{r.title}" if let Some(y) = r.year { span { class: "lm-req-year", " ({y})" } } }
                    div { class: "lm-req-detail", "{what}" }
                    div { class: "lm-req-detail", "{who} \u{00b7} {when}" }
                    if let Some(p) = r.progress {
                        div { class: "lm-progress lm-progress-inline", div { class: "lm-progress-fill", style: "width: {p * 100.0:.1}%;" } }
                    }
                }
                div { class: "lm-req-side",
                    span { class: "lm-status-pill", "data-status": "{status_key(&r)}", "{status}" }
                    for text in releases { span { class: "lm-req-release", "{text}" } }
                }
            }
            if r.can_approve || r.can_cancel {
                div { class: "lm-req-actions",
                    if r.can_approve {
                        Button { id: format!("req-{id}-approve"), group: Some("req-list".to_string()), label: t("requests.approve").to_string(),
                            disabled: busy(), onactivate: move |_| act(RequestAction::Approve) }
                        Button { id: format!("req-{id}-decline"), group: Some("req-list".to_string()), label: t("requests.decline").to_string(),
                            disabled: busy(), onactivate: move |_| ending.set(Some(RequestAction::Decline)) }
                    } else if r.can_cancel {
                        Button { id: format!("req-{id}-cancel"), group: Some("req-list".to_string()),
                            label: cancel_label(&r).to_string(),
                            disabled: busy(), onactivate: move |_| ending.set(Some(RequestAction::Cancel)) }
                    }
                }
            }
            if let Some(action) = ending() {
                EndRequest { scope: "req-end", request: r.clone(), action, onconfirm: move |_| act(action), onclose: move |_| ending.set(None) }
            }
        }
    }
}

/// "Film · 4K" or "Show · Seasons 1, 2".
fn describe(r: &RequestInfo) -> String {
    let mut parts = vec![
        t(if r.media_type == "tv" {
            "requests.kind.tv"
        } else {
            "requests.kind.movie"
        })
        .to_string(),
    ];
    if !r.seasons.is_empty() {
        let list = r
            .seasons
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(if r.seasons.len() == 1 {
            t("requests.dialog.season").replace("{n}", &list)
        } else {
            t("requests.seasons_list").replace("{list}", &list)
        });
    }
    if r.is4k {
        parts.push("4K".into());
    }
    parts.join(" \u{00b7} ")
}

fn status_key(r: &RequestInfo) -> &'static str {
    match r.status {
        RequestStatus::Pending => "pending",
        RequestStatus::Declined => "declined",
        RequestStatus::Failed => "failed",
        RequestStatus::Completed => "available",
        RequestStatus::Approved => match r.media_status {
            lumara_core::requests::MediaStatus::Available => "available",
            _ => "processing",
        },
    }
}

/// The request's state in plain words.
fn request_status(r: &RequestInfo) -> String {
    match r.status {
        RequestStatus::Pending => t("requests.status.waiting").to_string(),
        RequestStatus::Declined => t("requests.status.declined").to_string(),
        RequestStatus::Failed => t("requests.status.failed").to_string(),
        RequestStatus::Completed => t("requests.status.available").to_string(),
        RequestStatus::Approved => match r.progress {
            Some(p) => t("requests.downloading").replace("{p}", &format!("{:.0}", p * 100.0)),
            None => status_label(r.media_status)
                .filter(|_| r.media_status != lumara_core::requests::MediaStatus::Unknown)
                .unwrap_or(t("requests.status.approved"))
                .to_string(),
        },
    }
}
