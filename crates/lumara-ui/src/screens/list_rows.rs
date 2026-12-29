//! Home rows from MDBList and TMDB lists that the server's admin set up
//! ("Oscar winners", "Trending this week"). The Companion plugin fetches the
//! lists with the server's own keys and answers with the titles from the
//! viewer's libraries, in the list's order; this device never contacts MDBList
//! or TMDB. All of them sit in one Home slot ("Lists from your server"), which
//! people can move or hide in Settings > Home screen like any other row.
//!
//! A list with nothing the viewer has hides itself, like other empty rows.

use dioxus::prelude::*;
use lumara_core::companion::ListRow;
use lumara_core::http::Method;
use lumara_core::model::{ItemQuery, MediaItem};

use crate::companion::use_companion;
use crate::components::{CardStyle, Row};
use crate::media::MediaCard;
use crate::session::use_connection;

/// Every list row the admin added, in their order.
#[component]
pub fn ServerListRows() -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let rows = use_resource(move || {
        let available = *companion.available.read();
        async move {
            if !available {
                return None;
            }
            let body = conn
                .server()?
                .companion_call(Method::Get, "ListRows", None)
                .await
                .ok()?;
            serde_json::from_str::<Vec<ListRow>>(&body).ok()
        }
    });
    let list = rows.read().clone().flatten().unwrap_or_default();
    rsx! {
        for row in list {
            ListRowView { key: "{row.id}", id: row.id.clone(), title: row.title.clone() }
        }
    }
}

/// One list row: the titles the viewer has, as posters.
#[component]
fn ListRowView(id: String, title: String) -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let row_id = id.clone();
    let items = use_resource(move || {
        let row_id = row_id.clone();
        async move {
            let server = conn.server()?;
            let body = server
                .companion_call(Method::Get, &format!("ListRows/{row_id}"), None)
                .await
                .ok()?;
            let ids: Vec<String> = serde_json::from_str(&body).ok()?;
            if ids.is_empty() {
                return Some(Vec::new());
            }
            let q = ItemQuery {
                limit: ids.len() as u32,
                ids: ids.clone(),
                ..Default::default()
            };
            let found = server.items(&q).await.ok()?.items;
            Some(in_list_order(&ids, found, |i| &i.id))
        }
    });
    let cards: Vec<MediaItem> = items
        .read()
        .clone()
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| companion.visible(i))
        .collect();
    if cards.is_empty() {
        return rsx! {};
    }
    let group = format!("list-{id}");
    rsx! {
        Row { id: group.clone(), title,
            for item in cards {
                MediaCard { key: "{item.id}", item: item.clone(), style: CardStyle::Poster, group: group.clone() }
            }
        }
    }
}

/// The server answers `/Items?ids=` in its own order; put them back in the
/// list's.
fn in_list_order<T>(ids: &[String], mut found: Vec<T>, id_of: impl Fn(&T) -> &String) -> Vec<T> {
    found.sort_by_key(|i| {
        ids.iter()
            .position(|id| id == id_of(i))
            .unwrap_or(usize::MAX)
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_keep_the_list_order() {
        let ids = vec!["c".to_string(), "a".to_string(), "b".to_string()];
        let found = vec![
            "a".to_string(),
            "x".to_string(),
            "b".to_string(),
            "c".to_string(),
        ];
        let out = in_list_order(&ids, found, |s| s);
        // Anything the list doesn't name goes last.
        assert_eq!(out, ["c", "a", "b", "x"]);
    }
}
