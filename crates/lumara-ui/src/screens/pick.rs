//! "Pick something": one title at random, for when nobody can decide.
//!
//! From a library it picks among what the toolbar shows right now (its
//! filters, genres, decades, watched state and letter), so "an unwatched
//! comedy from the 90s" works. From Home and from Random in the top bar it
//! picks among unwatched films and shows in every library. The server does the picking (`SortOrder::Random`,
//! one result), so it's fair across the whole library, not just the titles
//! already loaded in the grid.
//!
//! The dialog shows the pick with Play (from where the viewer left off; a show
//! goes on with its next episode), Open (its page) and Pick again.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};

use crate::app::Route;
use crate::components::{Button, Dialog};
use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::{Artwork, card_image, sized_url};
use crate::session::use_connection;

/// `base` turned into "one at random". Paging, the letter jump's sort and
/// any reverse order don't matter for a single random title.
pub fn random_query(base: &ItemQuery) -> ItemQuery {
    let mut q = base.clone();
    q.sort = SortOrder::Random;
    q.reverse = false;
    q.start = 0;
    q.limit = 1;
    q
}

/// What Home and the top bar pick from: unwatched films and shows in every library.
pub fn home_query() -> ItemQuery {
    ItemQuery {
        kinds: vec![ItemKind::Movie, ItemKind::Series],
        played: Some(false),
        ..Default::default()
    }
}

/// The dialog. `query` says what to pick from; `onclose` closes it.
#[component]
pub fn PickDialog(query: ItemQuery, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let mut rev = use_signal(|| 0u32);
    // `None` while picking; `Some(None)` when nothing matches.
    let mut pick = use_signal(|| None::<Result<Option<MediaItem>, ()>>);
    let q = random_query(&query);
    use_effect(move || {
        let _ = rev();
        pick.set(None);
        let q = q.clone();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let result = server
                .items(&q)
                .await
                .map(|page| page.items.into_iter().next())
                .map_err(|_| ());
            pick.set(Some(result));
        });
    });
    let scope = "pick".to_string();
    let g = Some(scope.clone());
    let current = match pick() {
        Some(Ok(Some(item))) => Some(item),
        _ => None,
    };
    let playable = current.as_ref().is_some_and(|i| {
        matches!(
            i.kind,
            ItemKind::Movie | ItemKind::Episode | ItemKind::Series
        )
    });
    let start = current
        .as_ref()
        .and_then(|i| i.user.resume_seconds)
        .unwrap_or(0);
    let open_id = current.as_ref().map(|i| i.id.clone()).unwrap_or_default();
    let play_item = current.clone();
    let queue = crate::queue::use_play_queue();
    // Another screen opens and picks its own first selection, so it doesn't go
    // back to the button that opened this: the top bar's is still there.
    let focus = use_focus();
    let open_page = use_callback(move |id: String| {
        focus.leave_modal("pick");
        onclose.call(());
        nav.push(Route::Details { id });
    });
    let leaving = use_focus();
    // The dialog stays until a show's next episode is known; its page opens if
    // there is none.
    let play = use_callback(move |item: MediaItem| {
        let leaving = leaving.clone();
        spawn(async move {
            let id = item.id.clone();
            let played = match conn.server() {
                Some(server) => queue.play_title(&*server, item).await,
                None => false,
            };
            if played {
                leaving.leave_modal("pick");
                onclose.call(());
            } else {
                open_page.call(id);
            }
        });
    });
    rsx! {
        Dialog { scope: scope.clone(), title: t("pick.title").to_string(), wide: true,
            initial: "pick-again".to_string(), onclose: move |_| onclose.call(()),
            match pick() {
                None => rsx! { crate::fault::screens::Loading { text: t("pick.picking").to_string(), retry: false } },
                Some(Err(())) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"pick.failed\")}" } },
                Some(Ok(None)) => rsx! { p { class: "lm-hint", role: "status", "{t(\"pick.none\")}" } },
                Some(Ok(Some(item))) => rsx! { Picked { item } },
            }
            // One row: what to do with the pick, then another pick or close.
            div { class: "lm-form-actions",
                if current.is_some() {
                    if playable {
                        Button { id: "pick-play", group: g.clone(), primary: true, icon: Some(Icon::Play),
                            label: t(if start > 0 { "pick.resume" } else { "pick.play" }).to_string(),
                            onactivate: move |_| if let Some(item) = play_item.clone() { play.call(item) } }
                    }
                    Button { id: "pick-open", group: g.clone(), primary: !playable, label: t("pick.open").to_string(),
                        onactivate: move |_| open_page.call(open_id.clone()) }
                }
                Button { id: "pick-again", group: g.clone(), icon: Some(Icon::Shuffle), label: t("pick.again").to_string(),
                    onactivate: move |_| rev += 1 }
                Button { id: "pick-close", group: g.clone(), label: t("pick.close").to_string(),
                    onactivate: move |_| onclose.call(()) }
            }
        }
    }
}

/// The picked title: poster, name, year and length, overview.
#[component]
fn Picked(item: MediaItem) -> Element {
    let (image, aspect) = card_image(&item, crate::components::CardStyle::Poster, false);
    let src = image.and_then(|i| sized_url(i, 10.0));
    let blurhash = image.and_then(|i| i.blurhash.clone());
    let facts = [
        item.year.map(|y| y.to_string()),
        item.runtime_minutes
            .map(|m| t("pick.minutes").replace("{n}", &m.to_string())),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" \u{00b7} ");
    rsx! {
        div { class: "lm-pick", role: "status", "aria-live": "polite",
            div { class: "lm-pick-art",
                Artwork { src, blurhash, aspect, alt: item.title.clone(), fallback: item.title.clone(), class: "lm-card-art".to_string() }
            }
            div { class: "lm-pick-body",
                h3 { class: "lm-pick-title", "{item.title}" }
                if !facts.is_empty() { p { class: "lm-pick-facts", "{facts}" } }
                if let Some(o) = item.overview.as_ref() { p { class: "lm-pick-overview", "{o}" } }
            }
        }
    }
}

/// The "Pick something" tile at the end of Home's "Your libraries" row.
#[component]
pub fn PickTile(group: String) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        Focusable {
            id: "{group}-pick",
            group: group,
            class: "lm-card lm-card-landscape lm-card-library lm-card-pick",
            role: "listitem",
            label: t("pick.home").to_string(),
            onactivate: move |_| open.set(true),
            div { class: "lm-card-frame lm-pick-tile",
                span { class: "lm-pick-icon", "aria-hidden": "true", IconView { icon: Icon::Shuffle } }
            }
            div { class: "lm-card-title", "{t(\"pick.home\")}" }
        }
        if open() {
            PickDialog { query: home_query(), onclose: move |_| open.set(false) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_keeps_filters_and_asks_for_one() {
        let base = ItemQuery {
            kinds: vec![ItemKind::Movie],
            genres: vec!["Comedy".into()],
            played: Some(false),
            years: vec![1990, 1991],
            sort: SortOrder::Title,
            reverse: true,
            start: 120,
            limit: 60,
            ..Default::default()
        };
        let q = random_query(&base);
        assert_eq!(q.sort, SortOrder::Random);
        assert!(!q.reverse);
        assert_eq!((q.start, q.limit), (0, 1));
        assert_eq!(q.genres, base.genres);
        assert_eq!(q.played, Some(false));
        assert_eq!(q.years, base.years);
        assert_eq!(home_query().kinds, vec![ItemKind::Movie, ItemKind::Series]);
    }
}
