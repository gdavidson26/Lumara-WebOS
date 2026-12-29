//! The signed-in person's on-device taste profile, shared by every screen.
//!
//! - **Loaded per account** from IndexedDB (`lumara_platform::local_db`, key
//!   `taste.v1.<server id>:<user id>`) when the active account changes, and
//!   saved back after every change. It is never sent anywhere: not to the
//!   media server, not to the Companion plugin, not in settings sync
//!   (CLAUDE.md §10, privacy policy §8).
//! - **Events** come from the player (finished / watched / stopped early),
//!   favorite and review changes, and lingering on a details page. Episodes
//!   are recorded against their show. Nothing is recorded while
//!   recommendations are off or learning is paused (Settings > Privacy).
//! - **Candidates** for the rows are one neutral request per account: up to
//!   [`POOL_SIZE`] unwatched films and shows in random order, with their
//!   people, studios and tags. The request is the same whatever the person
//!   likes, so it tells the server nothing about their taste; all scoring
//!   happens here, in `lumara-taste`.
//!
//! The rows themselves are made in the background, in short steps, and stay up
//! until the profile, the candidates or the part of the day change (see
//! [`Taste::ensure_rows`]).

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use futures_util::StreamExt;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};
use lumara_taste::{Candidates, Daypart, EventKind, Profile, Rows, RowsBuilder, Title};

use crate::session::{Account, Connection, Server};
use crate::state::AppState;

/// Storage key prefix. Bump `v1` only with a migration in `lumara-taste`.
const KEY_PREFIX: &str = "taste.";

/// Candidate titles fetched per account. Enough to cover most home libraries
/// whole; a big library gets a fresh random sample each session.
const POOL_SIZE: u32 = 500;

/// Candidates fetched at a time on a TV. Reading an answer can't be
/// interrupted: all 500 at once froze Home (and its banner) for over 20 s on a
/// 2020 LG TV, and 24 still took it up to 0.16 s.
const TV_PAGE: u32 = 12;

/// Pages asked for at once. The server needs longer for one than the TV does
/// to read it, so one at a time is mostly waiting.
const PAGES_AT_ONCE: usize = 3;

/// The rest after reading each page, for drawing and the remote's buttons.
const PAGE_REST: Duration = Duration::from_millis(60);

/// The rest between two steps of making the rows, on a TV.
const STEP_REST: Duration = Duration::from_millis(40);

/// Where the pages after the first start, in the order to fetch them, for a
/// library of `total` titles. A library bigger than the pool gets a different
/// selection of pages each time (`seed`).
fn later_pages(total: u32, page: u32, seed: u64) -> Vec<u32> {
    let mut starts: Vec<u32> = (page..total).step_by(page.max(1) as usize).collect();
    let room = (POOL_SIZE.saturating_sub(page)).div_ceil(page.max(1)) as usize;
    if starts.len() > room {
        crate::queue::shuffle_in_place(&mut starts, seed);
        starts.truncate(room);
    }
    starts
}

/// The candidates: unwatched films and shows, nothing about the person. Stops
/// asking for more once `wanted` says no (the person signed out or switched).
async fn fetch_pool(server: &Server, tv: bool, wanted: impl Fn() -> bool) -> Found {
    let query = |sort, start, limit| ItemQuery {
        kinds: vec![ItemKind::Movie, ItemKind::Series],
        played: Some(false),
        sort,
        start,
        limit,
        taste_fields: true,
        ..Default::default()
    };
    let mut items = Vec::new();
    let mut candidates = Candidates::default();
    let mut keep = |page: Vec<MediaItem>| {
        candidates.add(&page);
        items.extend(page);
    };
    if tv {
        // Pages need an order that stays the same between requests.
        let first = server.items(&query(SortOrder::Title, 0, TV_PAGE)).await;
        // Jellyfin always says how many there are; without it, one page will do.
        let total = first.as_ref().ok().and_then(|p| p.total).unwrap_or(0);
        keep(first.map(|p| p.items).unwrap_or_default());
        let starts = later_pages(total, TV_PAGE, crate::queue::seed());
        let asked = starts.into_iter().map(|start| {
            let query = query(SortOrder::Title, start, TV_PAGE);
            async move { server.items(&query).await }
        });
        // Hands over one page at a time even when several have arrived, so
        // there's a rest between reading any two.
        let mut pages = futures_util::stream::iter(asked).buffer_unordered(PAGES_AT_ONCE);
        crate::time::sleep(PAGE_REST).await;
        // What's there already is still worth scoring if one fails.
        while let Some(Ok(page)) = pages.next().await {
            keep(page.items);
            crate::time::sleep(PAGE_REST).await;
            if !wanted() {
                break;
            }
        }
    } else {
        let all = server.items(&query(SortOrder::Random, 0, POOL_SIZE)).await;
        keep(all.map(|p| p.items).unwrap_or_default());
    }
    Found {
        items,
        candidates: Rc::new(candidates),
    }
}

/// Seconds on a details page before it counts as interest.
pub const DWELL_SECONDS: u64 = 12;

fn storage_key(account: &Account) -> String {
    format!("{KEY_PREFIX}v1.{}:{}", account.server_id, account.user_id)
}

/// Candidate pool state.
#[derive(Clone)]
enum Pool {
    /// Not asked for yet (or reset by an account switch).
    Idle,
    /// Request in flight.
    Loading,
    /// The pool (possibly empty).
    Ready(Rc<Found>),
}

/// What a finished fetch found: the items for the cards, and the same titles
/// prepared for scoring.
#[derive(Default)]
struct Found {
    items: Vec<MediaItem>,
    candidates: Rc<Candidates>,
}

/// What a set of rows is made from. When any of it changes, so do the rows.
#[derive(Clone, Copy, PartialEq)]
struct Basis {
    revision: u64,
    pool_revision: u64,
    daypart: Daypart,
}

/// Taste state shared through context.
#[derive(Clone, Copy)]
pub struct Taste {
    /// The loaded profile (empty until loaded, or when signed out).
    pub profile: Signal<Profile>,
    /// The profile for the active account has been read from storage.
    pub loaded: Signal<bool>,
    /// Bumped on every change to the profile (cache key for the rows).
    revision: Signal<u64>,
    /// Storage key of the loaded profile.
    key: Signal<Option<String>>,
    /// Display name of the loaded profile's person (erase confirmation).
    pub person: Signal<String>,
    pool: Signal<Pool>,
    pool_revision: Signal<u64>,
    /// Bumped on every account switch so slow work for the previous account
    /// can't write into the new one's profile.
    generation: Signal<u64>,
    /// The finished rows. They stay up while newer ones are being made.
    made: Signal<Option<Rc<Rows>>>,
    /// What the newest rows (finished or not) are made from.
    basis: CopyValue<Option<Basis>>,
    /// Settings (on, paused, how long to remember) and the connection,
    /// held here so events can be recorded from anywhere, including a
    /// screen's drop handler, without looking contexts up.
    state: AppState,
    conn: Connection,
}

impl Taste {
    /// Empty state.
    pub fn init(state: AppState, conn: Connection) -> Self {
        Self {
            profile: Signal::new(Profile::default()),
            loaded: Signal::new(false),
            revision: Signal::new(0),
            key: Signal::new(None),
            person: Signal::new(String::new()),
            pool: Signal::new(Pool::Idle),
            pool_revision: Signal::new(0),
            generation: Signal::new(0),
            made: Signal::new(None),
            basis: CopyValue::new(None),
            state,
            conn,
        }
    }

    /// Loads the profile for `account` (or clears it when signed out). Called
    /// by the app whenever the active account changes; a no-op when it's the
    /// one already loaded.
    pub fn reload(mut self, account: Option<Account>) {
        let key = account.as_ref().map(storage_key);
        if *self.key.peek() == key {
            return;
        }
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        self.key.set(key.clone());
        self.person
            .set(account.map(|a| a.user_name).unwrap_or_default());
        self.loaded.set(false);
        self.pool.set(Pool::Idle);
        self.clear_rows();
        self.set_profile(Profile::default());
        let Some(key) = key else { return };
        let keep = keep_days(&self.state);
        spawn(async move {
            let stored = lumara_platform::local_db::get(&key).await;
            if *self.generation.peek() != generation {
                return;
            }
            let mut profile = stored.as_deref().map(Profile::parse).unwrap_or_default();
            let before = profile.events.len();
            profile.prune(crate::time::now_unix(), keep);
            let pruned = profile.events.len() != before;
            self.set_profile(profile);
            self.loaded.set(true);
            if pruned {
                self.save();
            }
        });
    }

    fn set_profile(&mut self, p: Profile) {
        self.profile.set(p);
        let r = *self.revision.peek() + 1;
        self.revision.set(r);
    }

    /// Writes the profile to device storage (in the background).
    fn save(self) {
        let Some(key) = self.key.peek().clone() else {
            return;
        };
        let json = self.profile.peek().to_json();
        dioxus::core::spawn_forever(async move {
            lumara_platform::local_db::put(&key, &json).await;
        });
    }

    /// Changes the profile, then saves it.
    fn change(mut self, f: impl FnOnce(&mut Profile)) {
        let mut p = self.profile.peek().clone();
        f(&mut p);
        self.set_profile(p);
        self.save();
    }

    /// Records an event about `item` (a film, a show, or an episode, which is
    /// recorded against its show). Does nothing while recommendations are off
    /// or learning is paused, or for things that aren't films or shows.
    ///
    /// When `item` is a list copy without people and studios (a card), or an
    /// episode, the full title is fetched from the person's own server first:
    /// it asks about a title they just acted on, which the server already
    /// knows about, and reveals nothing more.
    pub fn record(self, item: MediaItem, kind: EventKind) {
        if !self.learning() {
            return;
        }
        let Some(server) = self.conn.server() else {
            return;
        };
        let generation = *self.generation.peek();
        dioxus::core::spawn_forever(async move {
            let Some(title) = resolve(&server, item).await else {
                return;
            };
            // Wait for the stored profile, so this doesn't get overwritten
            // by it arriving a moment later.
            for _ in 0..100 {
                if *self.loaded.peek() {
                    break;
                }
                crate::time::sleep(Duration::from_millis(50)).await;
            }
            if *self.generation.peek() != generation || !*self.loaded.peek() {
                return;
            }
            let (now, hour) = (crate::time::now_unix(), local_hour());
            self.change(|p| p.record(title, kind, now, hour));
        });
    }

    /// Recommendations are on and learning isn't paused. Only asked from
    /// event handlers and tasks, never while rendering.
    fn learning(&self) -> bool {
        enabled(&self.state) && !self.state.flag("privacy.taste_paused", false)
    }

    /// A favorite was added or removed.
    pub fn favorite_changed(self, item: MediaItem, now_favorite: bool) {
        if now_favorite {
            self.record(item, EventKind::Favorited);
        } else if self.learning() {
            let id = item.id.clone();
            self.change(|p| p.unfavorite(&id));
        }
    }

    /// The person saved (`Some(score)`) or deleted (`None`) their review.
    pub fn review_changed(self, item: MediaItem, score: Option<u8>) {
        match score {
            Some(score) => self.record(item, EventKind::Rated { score }),
            None if self.learning() => {
                let id = item.id.clone();
                self.change(|p| p.unrate(&id));
            }
            None => {}
        }
    }

    /// Forgets one title (Settings > Privacy).
    pub fn forget(self, title_id: &str) {
        let id = title_id.to_string();
        self.change(|p| p.forget(&id));
    }

    /// Erases this profile's data on this device.
    pub fn erase_profile(mut self) {
        self.clear_rows();
        self.set_profile(Profile::default());
        if let Some(key) = self.key.peek().clone() {
            dioxus::core::spawn_forever(async move {
                lumara_platform::local_db::delete(&key).await;
            });
        }
    }

    /// Erases taste data for every account on this device, including ones
    /// signed out of (whose documents would otherwise linger).
    pub fn erase_device(mut self) {
        self.clear_rows();
        self.set_profile(Profile::default());
        dioxus::core::spawn_forever(async move {
            lumara_platform::local_db::delete_prefix(KEY_PREFIX).await;
        });
    }

    /// Applies a changed "Remember for" setting at once.
    pub fn apply_keep(self) {
        if !*self.loaded.peek() {
            return;
        }
        let keep = keep_days(&self.state);
        let now = crate::time::now_unix();
        let before = self.profile.peek().events.len();
        let mut after = self.profile.peek().clone();
        after.prune(now, keep);
        if after.events.len() != before {
            self.change(|p| p.prune(now, keep));
        }
    }

    /// The personalised rows for Home, or `None` while loading. Reading this
    /// subscribes the caller, so rows update when they change.
    pub fn rows(self) -> Option<Rc<Rows>> {
        // Nothing known (any more) means nothing to show: forgetting the last
        // title must take the suggestions made from it away at once.
        if !*self.loaded.read() || self.profile.read().is_empty() {
            return None;
        }
        self.made.read().clone()
    }

    /// Whether the rows are there already, without subscribing the caller.
    pub fn rows_ready(self) -> bool {
        self.made.peek().is_some()
    }

    /// Takes the rows away at once (another account, or everything erased).
    fn clear_rows(&mut self) {
        self.basis.set(None);
        self.made.set(None);
    }

    /// Makes the rows, unless they are already up to date or on their way.
    /// Call it from an effect: reading the profile's revision and the pool
    /// here runs it again when either changes.
    pub fn ensure_rows(mut self) {
        if !*self.loaded.read() {
            return;
        }
        let revision = *self.revision.read();
        let pool = match &*self.pool.read() {
            Pool::Ready(p) => p.clone(),
            _ => return,
        };
        let hour = local_hour();
        let basis = Basis {
            revision,
            pool_revision: *self.pool_revision.peek(),
            daypart: Daypart::from_hour(hour),
        };
        if *self.basis.peek() == Some(basis) {
            return;
        }
        self.basis.set(Some(basis));
        let mut work = RowsBuilder::new(
            self.profile.peek().clone(),
            pool.candidates.clone(),
            crate::time::now_unix(),
            hour,
        );
        let tv = self.state.platform().is_tv();
        // Outlives Home, like the pool.
        dioxus::core::spawn_forever(async move {
            while work.step() {
                if tv {
                    crate::time::sleep(STEP_REST).await;
                }
                // Something newer is being made: leave it to that.
                if *self.basis.peek() != Some(basis) {
                    return;
                }
            }
            if *self.basis.peek() == Some(basis) {
                self.made.set(Some(Rc::new(work.finish())));
            }
        });
    }

    /// Looks a candidate up by id (for the row cards).
    pub fn candidate(self, id: &str) -> Option<MediaItem> {
        match &*self.pool.peek() {
            Pool::Ready(p) => p.items.iter().find(|i| i.id == id).cloned(),
            _ => None,
        }
    }

    /// Starts fetching the candidate pool if nobody has yet (once per
    /// account; call from an effect, not during render).
    pub fn ensure_pool(mut self) {
        if !matches!(*self.pool.peek(), Pool::Idle) {
            return;
        }
        let Some(server) = self.conn.server() else {
            return;
        };
        self.pool.set(Pool::Loading);
        let tv = self.state.platform().is_tv();
        let generation = *self.generation.peek();
        // Outlives the Home screen: leaving Home mid-request must not leave
        // the pool stuck at Loading.
        dioxus::core::spawn_forever(async move {
            let wanted = || *self.generation.peek() == generation;
            if tv {
                // Home comes first: reading the pages took a 2020 LG over a
                // second, right while the cards were arriving.
                crate::pace::quiet().await;
            }
            let found = fetch_pool(&server, tv, wanted).await;
            if !wanted() {
                return;
            }
            let r = *self.pool_revision.peek() + 1;
            self.pool_revision.set(r);
            self.pool.set(Pool::Ready(Rc::new(found)));
        });
    }
}

/// The title an item's events belong to, with full features.
async fn resolve(server: &Server, item: MediaItem) -> Option<Title> {
    let full = match item.kind {
        ItemKind::Episode => {
            let series = item.episode.as_ref()?.series_id.clone();
            server.item(&series).await.ok()?
        }
        ItemKind::Movie | ItemKind::Series if item.people.is_empty() && item.studios.is_empty() => {
            server.item(&item.id).await.unwrap_or(item)
        }
        ItemKind::Movie | ItemKind::Series => item,
        _ => return None,
    };
    Title::from_item(&full)
}

/// Recommendations are on (rows shown, and learning unless paused).
pub fn enabled(state: &AppState) -> bool {
    state.flag("privacy.taste", true)
}

/// The "Remember for" setting in days (`None` = until erased).
fn keep_days(state: &AppState) -> Option<u32> {
    state.choice("privacy.taste_keep", "365").parse().ok()
}

/// Local hour of day (UTC where the time zone isn't known yet).
pub fn local_hour() -> u8 {
    crate::time::local_hm()
        .map(|(h, _)| h as u8)
        .unwrap_or_else(|| (crate::time::now_unix().rem_euclid(86_400) / 3600) as u8)
}

/// Deletes an account's taste profile from this device (signing out
/// forgets the account here, and its viewing with it).
pub async fn forget_account(account: &Account) {
    lumara_platform::local_db::delete(&storage_key(account)).await;
}

/// The shared taste state.
pub fn use_taste() -> Taste {
    use_context::<Taste>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_libraries_are_fetched_whole_and_in_order() {
        assert_eq!(later_pages(60, 24, 1), [24, 48]);
        assert_eq!(later_pages(48, 24, 1), [24]);
        assert!(later_pages(10, 24, 1).is_empty());
        assert!(later_pages(0, 24, 1).is_empty());
    }

    #[test]
    fn big_libraries_give_a_changing_selection_of_pages() {
        let a = later_pages(5000, 24, 1);
        assert_eq!(a.len(), 20, "500 titles with the first page");
        assert!(a.iter().all(|s| s % 24 == 0 && *s >= 24 && *s < 5000));
        let mut unique = a.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), a.len(), "no page twice");
        assert_ne!(a, later_pages(5000, 24, 2));
    }
}
