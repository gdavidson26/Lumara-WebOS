//! Home screen.
//!
//! - Signed out: choosing a server (`crate::screens::entry`).
//! - Signed in: an optional spotlight banner taking turns between the newest
//!   films and shows (see `spotlight`), and the
//!   rows chosen in Settings → Home screen, in the chosen order. Each row
//!   loads on its own, shows placeholder cards while loading, and hides itself
//!   if it ends up empty (e.g. nothing in progress). The personalised rows
//!   come from the on-device taste engine (see `taste_rows`).

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemQuery, LibraryKind, MediaItem, SortOrder};

use crate::app::use_initial_focus;
use crate::companion::use_companion;
use crate::components::{CardStyle, PlaceholderCard, Row};
use crate::i18n::{row_label, t};
use crate::media::{LibraryCard, MediaCard};
use crate::screens::spotlight::Spotlight;
use crate::session::{Account, Status, use_connection};
use crate::state::use_app;

/// Cards per home row.
const ROW_LIMIT: u32 = 20;

/// Places held for cards while a row loads.
const HELD: usize = 6;

/// Pause before the rows below the fold are added at start-up, long enough for
/// the splash to fade out undisturbed.
const REST_AFTER: Duration = Duration::from_millis(400);

/// Whether this is the first Home since a TV app was opened. It's put together
/// piece by piece (see [`use_rows_shown`] and [`crate::pace`]).
fn use_first_home() -> bool {
    static OPENED: AtomicBool = AtomicBool::new(false);
    use_hook(|| !OPENED.swap(true, Ordering::Relaxed) && lumara_platform::packaged::is_packaged())
}

/// How many of `total` rows to draw. In a TV app, the first Home after opening
/// (`arriving`) has `start` rows and gets the others one by one, with a pause
/// after the `first` few, which fill the screen: building them all took a 2020
/// LG about a second longer. Later visits get every row at once: by then the
/// code is loaded. So does Lumara Web, where a tall window would show the rows
/// arriving.
fn use_rows_shown(arriving: bool, start: usize, first: usize, total: usize) -> usize {
    let mut shown = use_signal(|| if arriving { start } else { usize::MAX });
    use_future(move || async move {
        while *shown.peek() < total {
            if *shown.peek() == first {
                crate::time::sleep(REST_AFTER).await;
            }
            // A key press and the pictures get their turn in between.
            crate::pace::turn(true).await;
            let next = *shown.peek() + 1;
            shown.set(next);
        }
        // Rows switched on later in Settings appear straight away.
        if *shown.peek() != usize::MAX {
            shown.set(usize::MAX);
        }
    });
    let shown = *shown.read();
    shown.min(total)
}

/// The Home screen.
#[component]
pub fn Home() -> Element {
    let conn = use_connection();
    match *conn.status.read() {
        // Keyed by who's watching: someone else's Home starts from nothing.
        Status::Ready => {
            let who = conn.active.read().as_ref().map(Account::key);
            rsx! {
                for who in who {
                    SignedInHome { key: "{who}" }
                }
            }
        }
        Status::Restoring => {
            rsx! { crate::fault::screens::Loading { text: t("home.restoring").to_string() } }
        }
        Status::SignedOut => rsx! { crate::screens::entry::Entry {} },
    }
}

/// The card style chosen in Settings > Home screen.
pub(crate) fn card_style(state: &crate::state::AppState) -> CardStyle {
    state
        .resolve("home.card_style")
        .and_then(|r| r.value.as_str().map(CardStyle::from_id))
        .unwrap_or(CardStyle::Poster)
}

fn home_rows(state: &crate::state::AppState) -> Vec<String> {
    state
        .resolve("home.rows")
        .and_then(|r| r.value.as_list().map(<[String]>::to_vec))
        .unwrap_or_default()
}

#[component]
fn SignedInHome() -> Element {
    let state = use_app();
    let hero_on = state
        .resolve("home.hero")
        .and_then(|r| r.value.as_str().map(|s| s == "spotlight"))
        .unwrap_or(true);
    let mut rows = home_rows(&state);
    // Kid profiles don't get the request rows (Discover is behind the PIN).
    if crate::kids::use_kids().locked() {
        rows.retain(|r| r != "watchlist" && r != "discover_trending");
    }
    // Next up joins Continue watching (a choice on TVs), which has to be there.
    let joined = state.form() == crate::form::FormFactor::Tv
        && state.flag("home.combine_resume", false)
        && rows.iter().any(|r| r == "continue_watching");
    if joined {
        rows.retain(|r| r != "next_up");
    }
    use_initial_focus(if hero_on { "hero-play" } else { "" });
    // Load the library list once; the spotlight and rows read it from the
    // connection instead of each asking the server.
    let mut conn = use_connection();
    use_future(move || async move { conn.ensure_libraries().await });
    let arriving = use_first_home();
    // Without the spotlight, the first card has to be there for the remote.
    let (start, first) = if hero_on { (0, 2) } else { (4, 4) };
    let shown = use_rows_shown(arriving, start, first, rows.len());
    let hero_count = state
        .resolve("home.hero_count")
        .and_then(|r| r.value.as_int())
        .unwrap_or(5)
        .clamp(2, 10) as usize;
    let hero_mix = state.choice("home.hero_mix", "mixed");
    let hero_interval = state
        .choice("home.hero_interval", "8")
        .parse::<u64>()
        .unwrap_or(8);
    rsx! {
        if hero_on {
            // Keyed list (a key on a lone child is ignored): a new count or
            // mix setting remounts the spotlight so it fetches again.
            for k in [hero_count] {
                Spotlight { key: "{k}-{hero_mix}", count: k, interval: hero_interval, mix: hero_mix.clone() }
            }
        }
        for row in rows.into_iter().take(shown) {
            if row == "bookmarks" {
                crate::screens::bookmarks_row::BookmarksRow { key: "{row}" }
            } else if row == "server_lists" {
                crate::screens::list_rows::ServerListRows { key: "{row}" }
            } else if row == "watching_now" {
                crate::screens::household::WatchingNowRow { key: "{row}" }
            } else if row == "watchlist" {
                crate::requests::cards::WatchlistRow { key: "{row}" }
            } else if let Some(kind) = crate::screens::taste_rows::TasteRowKind::from_id(&row) {
                crate::screens::taste_rows::TasteRow { key: "{row}", kind }
            } else if row == "discover_trending" {
                crate::requests::cards::DiscoverRowView { key: "{row}", row: lumara_integrations::DiscoverRow::Trending,
                    title: crate::i18n::row_label("discover_trending").to_string() }
            } else {
                HomeRow { key: "{row}", row: row.clone(), joined, arriving, plain: arriving && hero_on }
            }
        }
    }
}

/// "2012 · 12 min · PG · ★ 6.2" style line.
pub fn meta_line(item: &MediaItem) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(e) = &item.episode {
        if let (Some(s), Some(n)) = (e.season, e.episode) {
            parts.push(format!("{} · S{s} E{n}", e.series_name));
        }
    } else if let Some(y) = item.year {
        parts.push(y.to_string());
    }
    if let Some(m) = item.runtime_minutes {
        parts.push(crate::time::runtime(m));
    }
    if let Some(r) = &item.official_rating {
        parts.push(r.clone());
    }
    if let Some(c) = item.community_rating {
        parts.push(format!("★ {}", crate::i18n::decimal(c.into(), 1, 1)));
    }
    parts.join(" · ")
}

/// Continue watching with what's up next behind it. A show that's already
/// there, in the middle of an episode, isn't offered a second time.
fn resume_and_next(resume: Vec<MediaItem>, next: Vec<MediaItem>) -> Vec<MediaItem> {
    let show = |i: &MediaItem| i.episode.as_ref().map(|e| e.series_id.clone());
    let started: Vec<_> = resume.iter().filter_map(show).collect();
    let fresh = next
        .into_iter()
        .filter(|i| show(i).is_none_or(|s| !started.contains(&s)));
    let mut all: Vec<MediaItem> = Vec::with_capacity(resume.len());
    for item in resume.iter().cloned().chain(fresh) {
        if !all.iter().any(|a| a.id == item.id) {
            all.push(item);
        }
    }
    all
}

/// One home row, loaded independently.
#[component]
fn HomeRow(
    row: String,
    /// Continue watching also holds what's up next.
    joined: bool,
    /// Its cards come one by one.
    arriving: bool,
    /// The remote skips the places held for them (it starts on the spotlight).
    plain: bool,
) -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let state = use_app();
    let style = card_style(&state);
    let row_for_load = row.clone();
    let actions = crate::item_actions::use_item_actions();
    let data = use_resource(use_reactive!(|joined| {
        let row = row_for_load.clone();
        // Reload after a change from the actions menu (watched, favorite...).
        let _ = actions.revision.read();
        async move {
            let server = conn.server()?;
            // Only rows that need the shared library list subscribe to it
            // (read before any await, so they re-run when it arrives). Other
            // rows must not, or they'd fetch twice.
            let needs_libs = matches!(
                row.as_str(),
                "recently_added_movies"
                    | "recently_added_shows"
                    | "recently_added_music"
                    | "libraries"
            );
            let libs = if needs_libs {
                conn.libraries.read().clone()
            } else {
                None
            };
            if needs_libs && libs.is_none() {
                return Some(RowData::Loading);
            }
            let libs = libs.unwrap_or_default();
            let lib_of = |kind: LibraryKind| libs.iter().find(|l| l.kind == kind).cloned();
            let items = match row.as_str() {
                "continue_watching" if joined => {
                    let (resume, next) = futures_util::future::join(
                        server.continue_watching(ROW_LIMIT),
                        server.next_up(ROW_LIMIT),
                    )
                    .await;
                    // What's up next is an extra: without it, the row stays.
                    resume_and_next(resume.ok()?, next.unwrap_or_default())
                }
                "continue_watching" => server.continue_watching(ROW_LIMIT).await.ok()?,
                "next_up" => server.next_up(ROW_LIMIT).await.ok()?,
                "recently_added_movies" | "recently_added_shows" | "recently_added_music" => {
                    let kind = match row.as_str() {
                        "recently_added_movies" => LibraryKind::Movies,
                        "recently_added_shows" => LibraryKind::Shows,
                        _ => LibraryKind::Music,
                    };
                    // Hidden when the person has no library of that kind.
                    let first = lib_of(kind)?;
                    // Across all of that kind's libraries; one library on
                    // servers that can't do that.
                    match server.latest_of_kind(kind, ROW_LIMIT).await {
                        Err(lumara_core::CoreError::Unsupported { .. }) => {
                            server.latest(&first.id, ROW_LIMIT).await.ok()?
                        }
                        other => other.ok()?,
                    }
                }
                "favorites" => {
                    let q = ItemQuery {
                        favorites: true,
                        sort: SortOrder::Title,
                        limit: ROW_LIMIT,
                        ..Default::default()
                    };
                    server.items(&q).await.ok()?.items
                }
                "libraries" => return Some(RowData::Libraries(libs.clone())),
                _ => return None,
            };
            Some(RowData::Items(items.into()))
        }
    }));
    let title = row_label(&row).to_string();
    // Continue watching and Next up also leave out titles the viewer removed
    // from those rows (Companion plugin); other rows only skip hidden ones.
    let resume_row = row == "continue_watching" || row == "next_up";
    let shows = move |i: &MediaItem| {
        if resume_row {
            companion.visible(i) && companion.visible_in_resume(i)
        } else {
            companion.visible(i)
        }
    };
    let data = data.read().clone();
    let total = match &data {
        Some(Some(RowData::Items(items))) => items.iter().filter(|i| shows(i)).count(),
        _ => 0,
    };
    let loading = matches!(data, None | Some(Some(RowData::Loading)));
    match data {
        Some(None) => rsx! {},
        Some(Some(RowData::Items(_))) if total == 0 => rsx! {},
        None | Some(Some(RowData::Loading | RowData::Items(_))) => {
            let items = match data {
                Some(Some(RowData::Items(items))) => items,
                _ => Rc::from([]),
            };
            let watching = row == "continue_watching" || row == "next_up";
            // Rows of episodes read better as landscape stills.
            let row_style = if watching {
                CardStyle::Landscape
            } else {
                style
            };
            // A choice on TVs: OK plays these instead of opening their page.
            let at_once = watching
                && state.form() == crate::form::FormFactor::Tv
                && state.flag("home.play_at_once", false);
            let from = move |i: &MediaItem| {
                at_once.then(|| {
                    crate::viewing::resume_from(&state, i.user.resume_point().unwrap_or(0))
                })
            };
            rsx! {
                Row { id: row.clone(), title,
                    for (i, item) in items.iter().filter(|i| shows(i)).enumerate() {
                        // Without the spotlight the remote is on the first card's
                        // place, so that card takes over from it at once.
                        crate::pace::Arriving { key: "{item.id}", now: !arriving || (i == 0 && !plain), held: (i < HELD).then_some(row_style),
                            MediaCard { item: item.clone(), style: row_style, group: row.clone(), play_from: from(item) }
                        }
                    }
                    for i in 0..if loading { HELD } else { 0 } {
                        PlaceholderCard { key: "ph-{i}", id: format!("{row}-ph-{i}"), group: row.clone(), style: row_style, plain }
                    }
                }
            }
        }
        Some(Some(RowData::Libraries(libs))) => rsx! {
            Row { id: row.clone(), title,
                for lib in libs { LibraryCard { key: "{lib.id}", library: lib.clone(), group: row.clone() } }
                crate::screens::pick::PickTile { group: row.clone() }
            }
        },
    }
}

#[derive(Clone, PartialEq)]
enum RowData {
    /// Waiting for shared data (the library list).
    Loading,
    /// Shared: the row is drawn several times while Home settles.
    Items(Rc<[MediaItem]>),
    Libraries(Vec<lumara_core::model::Library>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::test_item;
    use lumara_core::model::{EpisodeInfo, ItemKind};

    fn episode(id: &str, show: &str) -> MediaItem {
        let mut item = test_item(id, ItemKind::Episode);
        item.episode = Some(EpisodeInfo {
            series_id: show.into(),
            series_name: show.into(),
            season: Some(1),
            episode: Some(1),
            season_id: None,
        });
        item
    }

    #[test]
    fn next_episodes_follow_what_was_started() {
        let resume = vec![episode("a1", "a"), test_item("film", ItemKind::Movie)];
        let next = vec![episode("a2", "a"), episode("b1", "b"), episode("a1", "a")];
        let ids: Vec<_> = resume_and_next(resume, next)
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(ids, ["a1", "film", "b1"]);
    }
}
