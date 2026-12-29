//! Bookmarks while watching: B (or the bookmark button) saves the current
//! moment, and saved moments show as small marks on the scrub bar. They're
//! stored by the Companion plugin, so the button and marks only appear when
//! the server has it. The list itself is on the title's page.

use dioxus::prelude::*;
use lumara_core::companion::Bookmark;
use lumara_core::model::{ItemKind, MediaItem};

use crate::companion::{Companion, use_companion};
use crate::i18n::t;
use crate::screens::player::session::format_time;

/// Saves a bookmark at `t` seconds and returns the toast to show.
pub fn add_here(item: &MediaItem, t: f64) -> String {
    let companion = consume_context::<Companion>();
    if !*companion.available.peek() {
        return crate::i18n::t("player.bookmark_unavailable").to_string();
    }
    let at = format_time(t);
    let added = companion.add_bookmark(Bookmark {
        item: item.id.clone(),
        name: bookmark_name(item),
        t,
        label: String::new(),
    });
    let key = if added {
        "player.bookmark_added"
    } else {
        "player.bookmark_exists"
    };
    crate::i18n::t(key).replace("{t}", &at)
}

/// "Severance S1:E3" for episodes, the title otherwise.
fn bookmark_name(item: &MediaItem) -> String {
    match (&item.kind, &item.episode) {
        (ItemKind::Episode, Some(ep)) => match (ep.season, ep.episode) {
            (Some(s), Some(e)) => format!("{} S{s}:E{e}", ep.series_name),
            _ => format!("{} {}", ep.series_name, item.title),
        },
        _ => item.title.clone(),
    }
}

/// Marks on the scrub track at each bookmark in `item_id`.
#[component]
pub fn BookmarkMarks(item_id: String, duration: f64) -> Element {
    let companion = use_companion();
    if duration <= 0.0 || !*companion.available.read() {
        return rsx! {};
    }
    let marks = companion.bookmarks.read().for_item(&item_id);
    rsx! {
        for b in marks {
            div {
                key: "{(b.t * 100.0).round()}",
                class: "lm-scrub-mark",
                style: "left: {(b.t / duration * 100.0).clamp(0.0, 100.0)}%",
                title: "{t(\"player.bookmark\")} {format_time(b.t)}",
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::model::EpisodeInfo;

    fn item(kind: ItemKind, title: &str) -> MediaItem {
        let mut i: MediaItem = serde_json::from_value(serde_json::json!({
            "id": "x", "kind": "Movie", "title": title, "year": null, "overview": null,
            "tagline": null, "official_rating": null, "community_rating": null,
            "critic_rating": null, "runtime_minutes": null, "genres": [],
            "primary": null, "backdrop": null, "logo": null, "thumb": null,
            "series_primary": null, "episode": null,
            "user": {"played": false, "favorite": false, "progress_percent": null,
                     "resume_seconds": null, "unplayed_count": null},
            "people": [], "child_count": null
        }))
        .unwrap();
        i.kind = kind;
        i
    }

    #[test]
    fn names() {
        assert_eq!(bookmark_name(&item(ItemKind::Movie, "Alien")), "Alien");
        let mut ep = item(ItemKind::Episode, "Half Loop");
        ep.episode = Some(EpisodeInfo {
            series_id: "s".into(),
            series_name: "Severance".into(),
            season: Some(1),
            episode: Some(3),
            season_id: None,
        });
        assert_eq!(bookmark_name(&ep), "Severance S1:E3");
    }
}
