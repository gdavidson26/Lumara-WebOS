//! The "Bookmarks" row on Home: the viewer's saved moments, newest first,
//! each a card that plays from that moment. Bookmarks are kept by the
//! Companion plugin; the titles behind them are fetched in one request. The
//! row disappears when there are none (or no plugin), like other empty rows.

use dioxus::prelude::*;
use lumara_core::model::ItemQuery;

use crate::companion::use_companion;
use crate::components::{CardStyle, Row};
use crate::i18n::{row_label, t};
use crate::media::MediaCard;
use crate::screens::player::session::format_time;
use crate::session::use_connection;

/// Most bookmarks shown in the row.
const SHOWN: usize = 20;

/// The Bookmarks row.
#[component]
pub fn BookmarksRow() -> Element {
    let companion = use_companion();
    let conn = use_connection();
    // Newest first (the list is kept oldest first).
    let marks: Vec<_> = companion
        .bookmarks
        .read()
        .items
        .iter()
        .rev()
        .take(SHOWN)
        .cloned()
        .collect();
    let mut ids: Vec<String> = marks.iter().map(|b| b.item.clone()).collect();
    ids.sort();
    ids.dedup();
    let key = ids.join(",");
    let items = use_resource(use_reactive!(|key| async move {
        if key.is_empty() {
            return Some(Vec::new());
        }
        let ids: Vec<String> = key.split(',').map(str::to_string).collect();
        let q = ItemQuery {
            limit: ids.len() as u32,
            ids,
            ..Default::default()
        };
        Some(conn.server()?.items(&q).await.ok()?.items)
    }));
    if marks.is_empty() || !*companion.available.read() {
        return rsx! {};
    }
    let Some(Some(found)) = items.read().clone() else {
        return rsx! {};
    };
    // Bookmarks whose title is gone (deleted, or hidden from this user) are skipped.
    let cards: Vec<_> = marks
        .iter()
        .filter_map(|b| {
            let item = found.iter().find(|i| i.id == b.item)?;
            if !companion.visible(item) {
                return None;
            }
            let mut sub = t("home.bookmark_at").replace("{t}", &format_time(b.t));
            if !b.label.is_empty() {
                sub = format!("{sub} \u{00b7} {}", b.label);
            }
            Some((item.clone(), b.t, sub))
        })
        .collect();
    if cards.is_empty() {
        return rsx! {};
    }
    rsx! {
        Row { id: "bookmarks".to_string(), title: row_label("bookmarks").to_string(),
            for (item, at, sub) in cards {
                MediaCard { key: "{item.id}-{(at * 100.0).round()}", item: item.clone(), style: CardStyle::Landscape,
                    group: "bookmarks".to_string(), focus_id: format!("bookmarks-{}-{}", item.id, (at * 100.0).round()),
                    sub_text: sub, play_from: at.floor() as u64 }
            }
        }
    }
}
