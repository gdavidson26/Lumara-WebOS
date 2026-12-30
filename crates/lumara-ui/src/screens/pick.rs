//! "Pick something": one title at random, for when nobody can decide.
//!
//! From a library it picks among what the toolbar shows right now (its
//! filters, genres, decades, watched state and letter), so "an unwatched
//! comedy from the 90s" works. From Home and from Random in the top bar it
//! picks among unwatched films and shows in every library. The server does the
//! picking (`SortOrder::Random`), so it's fair across the whole library, not
//! just the titles already loaded in the grid.
//!
//! The dialog shows the pick with Play (from where the viewer left off; a show
//! goes on with its next episode), Open (its page) and Pick again. The old pick
//! stays, with its buttons, until the next one and its poster are there; then
//! the new poster pushes the old one out.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};

use crate::app::Route;
use crate::components::{Button, Dialog};
use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::{Artwork, card_image, sized_url};
use crate::session::use_connection;

/// How long the old pick takes to leave: a little longer than the `lm-pick-*`
/// animations in the style sheet.
const CHANGE_FOR: Duration = Duration::from_millis(320);
/// How often the next pick's poster is asked about.
const POSTER_STEP: Duration = Duration::from_millis(40);
/// How many of those steps a slow poster gets (3 seconds). After that the
/// change goes ahead and the poster follows.
const POSTER_STEPS: u32 = 75;

/// `base` turned into "one at random". Paging, the letter jump's sort and
/// any reverse order don't matter for that. It asks for two, so there's another
/// one when the first is what's on screen already.
pub fn random_query(base: &ItemQuery) -> ItemQuery {
    let mut q = base.clone();
    q.sort = SortOrder::Random;
    q.reverse = false;
    q.start = 0;
    q.limit = 2;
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

/// The first of `found` that isn't the pick already on screen. `None` when
/// that's the only title there is.
fn another(found: Vec<MediaItem>, shown: Option<&str>) -> Option<MediaItem> {
    found.into_iter().find(|i| Some(i.id.as_str()) != shown)
}

/// A pick with its number. Titles can come back, numbers don't, so the page
/// never takes a new pick for one that's leaving.
type Numbered = (u32, MediaItem);

/// The picks on the page.
#[derive(Clone, Default, PartialEq)]
struct Picks {
    /// On its way out.
    out: Option<Numbered>,
    now: Option<Numbered>,
    /// Out of sight while its poster loads.
    next: Option<Numbered>,
}

impl Picks {
    /// Takes in a new pick. The first one shows at once.
    fn add(&mut self, item: MediaItem) {
        match &self.now {
            None => self.now = Some((0, item)),
            Some((n, _)) => self.next = Some((n.wrapping_add(1), item)),
        }
    }

    /// The next pick takes over and the old one leaves.
    fn change(&mut self) {
        if let Some(next) = self.next.take() {
            self.out = self.now.replace(next);
        }
    }

    /// Every pick on the page, oldest first, with its state for the style sheet.
    fn on_page(self) -> impl Iterator<Item = (Numbered, &'static str)> {
        let arriving = if self.out.is_some() { "in" } else { "active" };
        [(self.out, "out"), (self.now, arriving), (self.next, "next")]
            .into_iter()
            .filter_map(|(pick, state)| pick.map(|p| (p, state)))
    }
}

/// The dialog. `query` says what to pick from; `onclose` closes it.
#[component]
pub fn PickDialog(query: ItemQuery, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let mut picks = use_signal(Picks::default);
    // The number of the last pick whose poster is in, or has failed.
    let mut ready = use_signal(|| None::<u32>);
    // From the press until the new pick is in its place. Presses in between
    // do nothing.
    let mut picking = use_signal(|| false);
    // Why there's no new pick: a text's key.
    let mut trouble = use_signal(|| None::<&'static str>);
    let q = random_query(&query);
    let again = use_callback(move |()| {
        if *picking.peek() {
            return;
        }
        let Some(server) = conn.server() else { return };
        picking.set(true);
        let q = q.clone();
        spawn(async move {
            let shown = picks.peek().now.as_ref().map(|(_, i)| i.id.clone());
            match server.items(&q).await {
                Err(_) => trouble.set(Some("pick.failed")),
                Ok(page) if page.items.is_empty() => {
                    picks.set(Picks::default());
                    trouble.set(Some("pick.none"));
                }
                Ok(page) => {
                    trouble.set(None);
                    if let Some(item) = another(page.items, shown.as_deref()) {
                        picks.write().add(item);
                    }
                }
            }
            let next = picks.peek().next.as_ref().map(|(n, _)| *n);
            if next.is_some() {
                for _ in 0..POSTER_STEPS {
                    if *ready.peek() == next {
                        break;
                    }
                    crate::time::sleep(POSTER_STEP).await;
                }
                picks.write().change();
                crate::time::sleep(CHANGE_FOR).await;
                picks.write().out = None;
            }
            picking.set(false);
        });
    });
    use_hook(move || again.call(()));
    let scope = "pick".to_string();
    let g = Some(scope.clone());
    let current = picks.read().now.as_ref().map(|(_, item)| item.clone());
    let playable = current.as_ref().is_some_and(|i| {
        matches!(
            i.kind,
            ItemKind::Movie | ItemKind::Episode | ItemKind::Series
        )
    });
    let start = current
        .as_ref()
        .and_then(|i| i.user.resume_point())
        .unwrap_or(0);
    let open_id = current.as_ref().map(|i| i.id.clone()).unwrap_or_default();
    let play_item = current.clone();
    let queue = crate::queue::use_play_queue();
    // Another screen opens and picks its own first selection, so it doesn't go
    // back to the button that opened this: the top bar's is still there.
    let focus = use_focus();
    let open_page = use_callback(move |id: String| {
        let focus = focus.clone();
        let wide = picks
            .peek()
            .now
            .as_ref()
            .and_then(|(_, item)| crate::media::turns_into(item));
        crate::scene::open_from_picture(
            ".lm-pick-poster:not([data-state=\"next\"]):not([data-state=\"out\"])",
            wide.as_ref(),
            move || {
                focus.leave_modal("pick");
                onclose.call(());
                nav.push(Route::Details { id });
            },
        );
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
            if current.is_some() {
                Picked { picks: picks(), waiting: picking(), onready: move |n| ready.set(Some(n)) }
            }
            if let Some(key) = trouble() {
                p { class: if key == "pick.failed" { "lm-form-error" } else { "lm-hint" }, role: "alert", "{t(key)}" }
            } else if current.is_none() {
                crate::fault::screens::Loading { text: t("pick.picking").to_string(), retry: false }
            }
            // One row: what to do with the pick, then another pick or close.
            div { class: "lm-form-actions lm-pick-actions",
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
                    onactivate: move |_| again.call(()) }
                Button { id: "pick-close", group: g.clone(), label: t("pick.close").to_string(),
                    onactivate: move |_| onclose.call(()) }
            }
        }
    }
}

/// The picked title: poster, name, year and length, overview. While it changes
/// there are two, on top of each other.
#[component]
fn Picked(picks: Picks, waiting: bool, onready: EventHandler<u32>) -> Element {
    let layers: Vec<(Numbered, &str)> = picks.on_page().collect();
    rsx! {
        div { class: "lm-pick", "aria-busy": "{waiting}",
            div { class: "lm-pick-art",
                for ((n, item), state) in layers.iter().cloned() {
                    div { key: "{n}", class: "lm-pick-poster", "data-state": state,
                        "aria-hidden": if matches!(state, "out" | "next") { "true" },
                        PickPoster { item, onready: move |()| onready.call(n) }
                    }
                }
            }
            div { class: "lm-pick-body", role: "status", "aria-live": "polite",
                for ((n, item), state) in layers.into_iter().filter(|(_, state)| *state != "next") {
                    div { key: "{n}", class: "lm-pick-text", "data-state": state,
                        "aria-hidden": if state == "out" { "true" },
                        PickText { item }
                    }
                }
            }
        }
    }
}

/// The poster of a pick. `onready` also comes when there is none to wait for.
#[component]
fn PickPoster(item: MediaItem, onready: EventHandler<()>) -> Element {
    let (image, aspect) = card_image(&item, crate::components::CardStyle::Poster, false);
    let src = image.and_then(|i| sized_url(i, 10.0));
    let blurhash = image.and_then(|i| i.blurhash.clone());
    let missing = src.is_none();
    use_hook(move || {
        if missing {
            onready.call(());
        }
    });
    rsx! {
        Artwork { src, blurhash, aspect, alt: item.title.clone(), fallback: item.title.clone(),
            class: "lm-card-art".to_string(), onready }
    }
}

/// The words beside the poster.
#[component]
fn PickText(item: MediaItem) -> Element {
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
        h3 { class: "lm-pick-title", "{item.title}" }
        if !facts.is_empty() { p { class: "lm-pick-facts", "{facts}" } }
        if let Some(o) = item.overview.as_ref() { p { class: "lm-pick-overview", "{o}" } }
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
    fn random_keeps_filters_and_asks_for_two() {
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
        assert_eq!((q.start, q.limit), (0, 2));
        assert_eq!(q.genres, base.genres);
        assert_eq!(q.played, Some(false));
        assert_eq!(q.years, base.years);
        assert_eq!(home_query().kinds, vec![ItemKind::Movie, ItemKind::Series]);
    }

    fn title(id: &str) -> MediaItem {
        crate::media::test_item(id, ItemKind::Movie)
    }

    #[test]
    fn never_the_same_title_twice_in_a_row() {
        let pair = || vec![title("a"), title("b")];
        assert_eq!(another(pair(), Some("a")).unwrap().id, "b");
        assert_eq!(another(pair(), Some("c")).unwrap().id, "a");
        assert_eq!(another(pair(), None).unwrap().id, "a");
        assert!(another(vec![title("a")], Some("a")).is_none());
    }

    #[test]
    fn the_old_pick_stays_until_the_change() {
        let states = |p: &Picks| -> Vec<(String, &'static str)> {
            let on_page = p.clone().on_page();
            on_page.map(|((_, i), s)| (i.id, s)).collect()
        };
        let mut p = Picks::default();
        p.add(title("a"));
        assert_eq!(states(&p), [("a".into(), "active")]);
        p.add(title("b"));
        assert_eq!(states(&p), [("a".into(), "active"), ("b".into(), "next")]);
        p.change();
        assert_eq!(states(&p), [("a".into(), "out"), ("b".into(), "in")]);
        p.out = None;
        assert_eq!(states(&p), [("b".into(), "active")]);
        // Nothing waiting: nothing changes.
        p.change();
        assert_eq!(states(&p), [("b".into(), "active")]);
    }
}
