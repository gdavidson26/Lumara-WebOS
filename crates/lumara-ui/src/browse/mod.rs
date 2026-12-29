//! Browsing a set of titles as a grid: a library, a genre, a studio, a
//! person's work. One component does the paging, sorting and filtering for
//! all of them, so every list in the app behaves the same way.
//!
//! - **Paging:** the next page loads when focus gets within two rows of the
//!   end (or, for mouse and touch scrolling, when the end of the grid comes
//!   into view), so long libraries scroll without a "load more" button and
//!   without fetching thousands of items up front (TVs have little memory).
//! - **Sort and filters:** a toolbar above the grid (see [`toolbar`]). The
//!   choice is remembered per library on this device; the letter jump is not
//!   (it's a way to get somewhere, not a preference).

mod toolbar;

use dioxus::prelude::*;
use lumara_core::model::{ItemQuery, MediaItem, SortOrder};
use serde::{Deserialize, Serialize};

use crate::companion::use_companion;
use crate::components::{Button, CardStyle};
use crate::focus::GridPlace;
use crate::i18n::t;
use crate::media::MediaCard;
use crate::session::use_connection;

/// Items per page.
const PAGE: u32 = 60;

/// Most titles asked for at once when Back returns to a grid. Further down than
/// this, focus starts at the top again.
const MOST_AT_ONCE: u32 = 600;

/// Which titles to show, by watched state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Show {
    /// Everything.
    #[default]
    All,
    /// Not watched yet (shows with episodes left).
    Unwatched,
    /// Watched.
    Watched,
    /// Started but not finished.
    InProgress,
    /// The viewer's favorites.
    Favorites,
}

impl Show {
    /// In the order the filter dialog lists them.
    pub const ALL: [Show; 5] = [
        Show::All,
        Show::Unwatched,
        Show::Watched,
        Show::InProgress,
        Show::Favorites,
    ];

    /// The label in the filter dialog.
    pub fn label(self) -> &'static str {
        t(match self {
            Show::All => "browse.show_all",
            Show::Unwatched => "browse.show_unwatched",
            Show::Watched => "browse.show_watched",
            Show::InProgress => "browse.show_in_progress",
            Show::Favorites => "browse.show_favorites",
        })
    }
}

/// The viewer's sort and filter choices for one grid.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowseOptions {
    /// `None`: the page's own default (A–Z for a library, newest first for
    /// a person's work).
    pub sort: Option<SortOrder>,
    /// Flip the sort's direction.
    pub reverse: bool,
    /// Watched-state filter.
    pub show: Show,
    /// Genre names; a title matches if it has any of them.
    pub genres: Vec<String>,
    /// Decades by first year (1990 = 1990–1999); a title matches if it was
    /// released in any of them.
    pub decades: Vec<i32>,
    /// Letter jump. Not saved: it's for getting somewhere, not a preference.
    #[serde(skip)]
    pub letter: Option<char>,
}

impl BrowseOptions {
    /// `base` narrowed by these choices.
    pub fn apply(&self, base: &ItemQuery, default_sort: SortOrder) -> ItemQuery {
        let mut q = base.clone();
        q.sort = self.sort.unwrap_or(default_sort);
        q.reverse = self.reverse && q.sort != SortOrder::Random;
        match self.show {
            Show::All => {}
            Show::Unwatched => q.played = Some(false),
            Show::Watched => q.played = Some(true),
            Show::InProgress => q.resumable = true,
            Show::Favorites => q.favorites = true,
        }
        // The page's own genre (a genre page) always applies; the viewer's
        // picks are only offered where the page doesn't fix one.
        if q.genres.is_empty() {
            q.genres = self.genres.clone();
        }
        q.years = self
            .decades
            .iter()
            .flat_map(|d| *d..*d + 10)
            .collect::<Vec<_>>();
        q.starts_with = self.letter;
        q
    }

    /// How many filters are on (the number on the Filters button). The sort
    /// order and the letter jump aren't counted: the letter bar shows its
    /// own highlight.
    pub fn filter_count(&self) -> usize {
        usize::from(self.show != Show::All) + self.genres.len() + self.decades.len()
    }

    /// Whether anything is narrowing the list (filters or a letter).
    pub fn narrowed(&self) -> bool {
        self.filter_count() > 0 || self.letter.is_some()
    }

    /// The saved choices for `key`, or the defaults.
    fn load(key: &str) -> Self {
        lumara_platform::storage::default_store()
            .get(&storage_key(key))
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    /// Remembers the choices for `key` on this device.
    fn save(&self, key: &str) {
        let store = lumara_platform::storage::default_store();
        if *self == Self::default() {
            store.remove(&storage_key(key));
        } else if let Ok(json) = serde_json::to_string(self) {
            let _ = store.set(&storage_key(key), &json);
        }
    }
}

fn storage_key(key: &str) -> String {
    format!("lumara.browse.{key}")
}

/// Turns a release year into its decade's first year.
pub fn decade_of(year: i32) -> i32 {
    year.div_euclid(10) * 10
}

/// Focus id of the grid's first card, for screens that open on it.
pub const FIRST_CARD: &str = "browse-first";

/// A grid of titles with a sort and filter toolbar, loaded a page at a time.
///
/// - `base`: what to list (a library, a genre across all libraries, a
///   person's work). The viewer's choices narrow it further.
/// - `store_key`: where to remember the viewer's choices; `None` keeps them
///   for this visit only.
/// - `alphabet`: show the letter-jump bar (libraries, not short lists).
#[component]
pub fn BrowseGrid(
    title: String,
    base: ItemQuery,
    #[props(default)] store_key: Option<String>,
    #[props(default)] default_sort: SortOrder,
    #[props(default)] alphabet: bool,
    /// Under a page's own header (a person's bio): an `h2` instead of `h1`.
    #[props(default)]
    subheading: bool,
    #[props(default = "library".to_string())] group: String,
    /// Shown under the heading, above the sort bar (a music library's tabs).
    #[props(default)]
    children: Element,
) -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let key_for_load = store_key.clone();
    // Back from a title: load as far as before, so its card is there again.
    let focus = crate::focus::use_focus();
    let left_at = use_hook(|| focus.take_grid());
    let mut options = use_signal(move || {
        let mut saved = key_for_load
            .as_deref()
            .map(BrowseOptions::load)
            .unwrap_or_default();
        saved.letter = left_at.and_then(|g| g.letter);
        saved
    });
    let mut items = use_signal(Vec::<MediaItem>::new);
    let mut total = use_signal(|| None::<u32>);
    let mut loading = use_signal(|| false);
    // Bumped whenever the choices change: a page that was already on its
    // way for the old choices is dropped when it arrives.
    let mut generation = use_signal(|| 0u32);

    let base_q = base.clone();
    let load_more = use_callback(move |_: ()| {
        // peek(): these reads must not subscribe whoever calls this (an effect
        // that re-ran on every new page would load the whole library).
        if *loading.peek() || total.peek().is_some_and(|t| items.peek().len() as u32 >= t) {
            return;
        }
        loading.set(true);
        let gen_at_start = *generation.peek();
        let mut q = options.peek().apply(&base_q, default_sort);
        q.start = items.peek().len() as u32;
        q.limit = match left_at {
            // Only the first load: sorting or filtering starts from the top.
            Some(g) if q.start == 0 && gen_at_start == 0 => g.loaded.clamp(PAGE, MOST_AT_ONCE),
            _ => PAGE,
        };
        let focus = focus.clone();
        spawn(async move {
            let page = match conn.server() {
                Some(server) => server.items(&q).await.ok(),
                None => None,
            };
            if *generation.peek() != gen_at_start {
                return;
            }
            if let Some(page) = page {
                total.set(page.total);
                items.write().extend(page.items);
                focus.grid_loaded(GridPlace {
                    loaded: items.peek().len() as u32,
                    letter: options.peek().letter,
                });
            }
            loading.set(false);
        });
    });

    // A new choice from the toolbar: remember it, start the list again.
    let key_for_save = store_key.clone();
    let change = use_callback(move |next: BrowseOptions| {
        if *options.peek() == next {
            return;
        }
        if let Some(k) = key_for_save.as_deref() {
            next.save(k);
        }
        options.set(next);
        generation += 1;
        items.write().clear();
        total.set(None);
        loading.set(false);
        load_more.call(());
    });

    // Mouse and touch users scroll without moving focus, so a marker near
    // the end of the grid also asks for the next page when it scrolls into
    // view (and again after each page while it's still showing).
    let mut end_visible = use_signal(|| false);
    use_effect(move || {
        if end_visible() && !loading() {
            load_more.call(());
        }
    });
    use_hook(move || load_more.call(()));

    // Titles the viewer hid (Companion plugin) are left out of the grid.
    let list: Vec<_> = items
        .read()
        .iter()
        .filter(|i| companion.visible(i))
        .cloned()
        .collect();
    let len = list.len();
    let current = options();
    let empty_filtered = !loading() && total() == Some(0) && current.narrowed();
    rsx! {
        header { class: "lm-page-head",
            if subheading { h2 { "{title}" } } else { h1 { "{title}" } }
            if let Some(n) = total() { span { class: "lm-count", "{crate::i18n::count(n as usize, \"actions.titles_one\", \"actions.titles_count\")}" } }
        }
        {children}
        toolbar::Toolbar { options: current.clone(), base: base.clone(), default_sort, alphabet,
            onchange: move |o| change.call(o) }
        if empty_filtered {
            div { class: "lm-empty",
                p { class: "lm-hint", "{t(\"browse.nothing_matches\")}" }
                Button { id: "browse-clear-empty", label: t("browse.clear").to_string(),
                    onactivate: move |_| change.call(BrowseOptions { sort: options.peek().sort, reverse: options.peek().reverse, ..Default::default() }) }
            }
        }
        div { class: "lm-grid", role: "list",
            for (i, item) in list.into_iter().enumerate() {
                div { key: "{item.id}", class: "lm-grid-cell",
                    // The first card has a fixed id so screens can open on it
                    // (`FIRST_CARD`): on a TV the first title, not the sort button.
                    MediaCard { item: item.clone(), style: CardStyle::Poster, group: group.clone(),
                        focus_id: (i == 0).then(|| FIRST_CARD.to_string()),
                        onfocused: move |_| {
                            // Prefetch when within ~2 rows of the end.
                            if i + 16 >= len {
                                load_more.call(());
                            }
                        },
                    }
                }
            }
        }
        div {
            class: "lm-grid-end",
            "aria-hidden": "true",
            onvisible: move |e: VisibleEvent| end_visible.set(e.is_intersecting().unwrap_or(false)),
        }
        div { class: "lm-grid-more", role: "status",
            if loading() {
                span { class: "lm-spinner lm-spinner-small", "aria-hidden": "true" }
                span { if len == 0 { "{t(\"common.loading\")}" } else { "{t(\"library.loading_more\")}" } }
            } else if let Some(n) = total().filter(|n| (len as u32) < *n) {
                span { {t("library.showing").replace("{shown}", &len.to_string()).replace("{total}", &n.to_string())} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decades_expand_to_years() {
        let o = BrowseOptions {
            decades: vec![1990],
            ..Default::default()
        };
        let q = o.apply(&ItemQuery::default(), SortOrder::Title);
        assert_eq!(q.years.first(), Some(&1990));
        assert_eq!(q.years.last(), Some(&1999));
        assert_eq!(q.years.len(), 10);
        assert_eq!(decade_of(1987), 1980);
    }

    #[test]
    fn page_genre_wins_over_viewer_genres() {
        let base = ItemQuery {
            genres: vec!["Drama".into()],
            ..Default::default()
        };
        let o = BrowseOptions {
            genres: vec!["Comedy".into()],
            ..Default::default()
        };
        assert_eq!(o.apply(&base, SortOrder::Title).genres, vec!["Drama"]);
    }

    #[test]
    fn random_is_never_reversed_and_default_sort_applies() {
        let o = BrowseOptions {
            sort: Some(SortOrder::Random),
            reverse: true,
            ..Default::default()
        };
        assert!(!o.apply(&ItemQuery::default(), SortOrder::Title).reverse);
        let q = BrowseOptions::default().apply(&ItemQuery::default(), SortOrder::ReleaseDate);
        assert_eq!(q.sort, SortOrder::ReleaseDate);
    }

    #[test]
    fn show_maps_to_query_flags() {
        let q = |show| {
            BrowseOptions {
                show,
                ..Default::default()
            }
            .apply(&ItemQuery::default(), SortOrder::Title)
        };
        assert_eq!(q(Show::Unwatched).played, Some(false));
        assert_eq!(q(Show::Watched).played, Some(true));
        assert!(q(Show::InProgress).resumable);
        assert!(q(Show::Favorites).favorites);
    }

    #[test]
    fn letter_is_not_saved() {
        let o = BrowseOptions {
            letter: Some('M'),
            show: Show::Watched,
            ..Default::default()
        };
        let json = serde_json::to_string(&o).unwrap_or_default();
        let back: BrowseOptions = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(back.letter, None);
        assert_eq!(back.show, Show::Watched);
        assert_eq!(o.filter_count(), 1);
    }
}
