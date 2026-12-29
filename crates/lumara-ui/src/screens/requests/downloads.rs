//! The Downloads tab: what's downloading right now, refreshed every few
//! seconds while the tab is open. Admins see the whole queue (the *arr apps
//! and the download clients) with speeds and reasons for stuck downloads;
//! everyone else sees downloads of what they requested.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::requests::{DownloadItem, Downloads};

use super::{duration_text, size_text};
use crate::app::Route;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::requests::cards::PosterArt;
use crate::requests::{asset, gateway};
use crate::session::use_connection;

/// How often the list refreshes while it's on screen.
const REFRESH: Duration = Duration::from_secs(5);

/// The download list.
#[component]
pub fn DownloadList() -> Element {
    let conn = use_connection();
    let mut data = use_signal(|| None::<Option<Downloads>>);
    // Polls while mounted; leaving the tab drops the future and stops it.
    use_future(move || async move {
        loop {
            let next = match conn.server() {
                Some(server) => gateway(&server).downloads().await.ok(),
                None => None,
            };
            if *data.peek() != Some(next.clone()) {
                data.set(Some(next));
            }
            crate::time::sleep(REFRESH).await;
        }
    });
    match data() {
        None => rsx! { crate::fault::screens::Loading { } },
        Some(None) => {
            rsx! { p { class: "lm-form-error", role: "alert", "{t(\"requests.load_failed\")}" } }
        }
        Some(Some(d)) => {
            let speed = d
                .speed
                .filter(|s| *s > 0)
                .map(|s| t("downloads.speed_total").replace("{s}", &speed_text(s)));
            rsx! {
                if let Some(s) = speed { p { class: "lm-hint", role: "status", "{s}" } }
                if !d.everything { p { class: "lm-hint", "{t(\"downloads.only_yours\")}" } }
                if d.items.is_empty() {
                    p { class: "lm-empty", "{t(\"downloads.none\")}" }
                } else {
                    ul { class: "lm-req-list", "aria-live": "polite",
                        for item in d.items.iter() { DownloadRow { key: "{item.id}", item: item.clone() } }
                    }
                }
            }
        }
    }
}

/// "5.2 MB/s".
fn speed_text(bytes_per_second: u64) -> String {
    format!("{}/s", size_text(bytes_per_second))
}

#[component]
fn DownloadRow(item: DownloadItem) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let poster = conn
        .server()
        .as_ref()
        .and_then(|s| asset(s, item.poster.as_deref()));
    let pct = (item.progress * 100.0).round() as u32;
    let mut facts = vec![format!("{pct}%")];
    if item.size_left > 0 {
        facts.push(t("downloads.left").replace("{s}", &size_text(item.size_left)));
    }
    if let Some(s) = item.seconds_left.filter(|_| item.status == "downloading") {
        facts.push(t("downloads.eta").replace("{t}", &duration_text(s)));
    }
    if let Some(sp) = item.speed.filter(|s| *s > 0) {
        facts.push(speed_text(sp));
    }
    let status = t(&format!("downloads.status.{}", known_status(&item.status)));
    let source = t(&format!("downloads.source.{}", known_source(&item.source)));
    let target = item.item_id.clone();
    let label = format!(
        "{} {}. {status}. {}",
        item.title,
        item.detail,
        facts.join(", ")
    );
    let line = facts.join(" \u{00b7} ");
    rsx! {
        li { class: "lm-req-row",
            Focusable { id: format!("dl-{}", item.id), group: "dl-list".to_string(), class: "lm-req-main", label,
                onactivate: move |_| { if let Some(id) = &target { nav.push(Route::Details { id: id.clone() }); } },
                div { class: "lm-req-thumb", PosterArt { src: poster, title: item.title.clone() } }
                div { class: "lm-req-text",
                    div { class: "lm-req-title", "{item.title}" }
                    if !item.detail.is_empty() { div { class: "lm-req-detail", "{item.detail}" } }
                    div { class: "lm-progress lm-progress-inline", "data-status": "{item.status}",
                        div { class: "lm-progress-fill", style: "width: {item.progress * 100.0:.1}%;" }
                    }
                    div { class: "lm-req-detail lm-tabular", "{line}" }
                    if let Some(m) = item.message.clone() { div { class: "lm-req-detail lm-req-warning", "{m}" } }
                }
                div { class: "lm-req-side",
                    span { class: "lm-status-pill", "data-status": "{known_status(&item.status)}", "{status}" }
                    span { class: "lm-req-source", "{source}" }
                }
            }
        }
    }
}

fn known_status(s: &str) -> &'static str {
    match s {
        "downloading" => "downloading",
        "paused" => "paused",
        "importing" => "importing",
        "warning" => "warning",
        "failed" => "failed",
        "completed" => "completed",
        _ => "queued",
    }
}

fn known_source(s: &str) -> &'static str {
    match s {
        "sonarr" => "sonarr",
        "radarr" => "radarr",
        "lidarr" => "lidarr",
        "qbittorrent" => "qbittorrent",
        "sabnzbd" => "sabnzbd",
        _ => "other",
    }
}
