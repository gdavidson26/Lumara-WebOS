//! The stored profile: what one person did with which titles, on this device.
//!
//! A profile is two things: an **event log** (finished, watched part of,
//! gave up on, favorited, rated, lingered on the details page) and a
//! **snapshot of each title's features** (genres, people, studios, tags,
//! year, runtime) taken when the event happened. Keeping the features means
//! the engine never has to ask the server about a title again to learn from
//! it, and the person can see in Settings exactly what was recorded.
//!
//! Episodes are recorded against their **show**: watching ten episodes of
//! one series is one title watched a lot, not ten unrelated titles (see
//! `affinity::title_weights`, which also caps how much one title counts).
//!
//! Everything here is pure data; the app stores it as one JSON document per
//! account in IndexedDB (`lumara_platform::local_db`). Nothing in this crate
//! can reach the network.

use std::collections::BTreeMap;

use lumara_core::model::{ItemKind, MediaItem};
use serde::{Deserialize, Serialize};

/// Format version of the stored document. A document with a newer version
/// (written by a later Lumara) is kept as-is rather than misread.
pub const VERSION: u32 = 1;

/// Most events kept per profile. At about 60 bytes each that's ~120 KB, small
/// enough for a 2020 TV, and a year of heavy viewing fits comfortably.
pub const MAX_EVENTS: usize = 2000;

/// People kept per title. Credits are billed in order, so the first few are
/// the leads and the main crew; extras down the list say little about taste.
const MAX_PEOPLE: usize = 10;

/// Tags kept per title. TMDB keyword lists can run to 40+ entries.
const MAX_TAGS: usize = 12;

/// A second look at the same details page within this long isn't a new
/// signal (people go back and forth between pages).
const DWELL_REPEAT_SECONDS: i64 = 20 * 3600;

/// Whether a title is a film or a show (affects the "kind of evening" row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleKind {
    /// A film.
    Film,
    /// A TV show (episodes are recorded against it).
    Show,
}

/// A credited person, by server id (names can repeat).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// Server id of the person.
    pub id: String,
    /// Display name, for Settings > Privacy.
    pub name: String,
}

/// A title's features as the engine sees them. Built from a film or show
/// [`MediaItem`] with [`Title::from_item`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Title {
    /// Server id of the film or show.
    pub id: String,
    /// Title as shown to the viewer.
    pub name: String,
    /// Film or show.
    pub kind: TitleKind,
    /// Genres, as the server names them.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Leading cast and crew (first [`MAX_PEOPLE`], guest stars left out).
    #[serde(default)]
    pub people: Vec<Person>,
    /// Studios or networks.
    #[serde(default)]
    pub studios: Vec<String>,
    /// Tags / keywords (first [`MAX_TAGS`]).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Release or first-air year.
    #[serde(default)]
    pub year: Option<i32>,
    /// Running time in minutes (a show's typical episode length).
    #[serde(default)]
    pub runtime: Option<u32>,
}

impl Title {
    /// The features of a film or show. Returns `None` for anything else:
    /// callers pass an episode's **series** item, and music, channels and
    /// home videos aren't part of taste.
    pub fn from_item(item: &MediaItem) -> Option<Title> {
        let kind = match item.kind {
            ItemKind::Movie => TitleKind::Film,
            ItemKind::Series => TitleKind::Show,
            _ => return None,
        };
        Some(Title {
            id: item.id.clone(),
            name: item.title.clone(),
            kind,
            genres: dedup(item.genres.iter().cloned()),
            people: item
                .people
                .iter()
                .filter(|p| !p.guest && !p.id.is_empty())
                .take(MAX_PEOPLE)
                .map(|p| Person {
                    id: p.id.clone(),
                    name: p.name.clone(),
                })
                .collect(),
            studios: dedup(item.studios.iter().cloned()),
            tags: dedup(item.tags.iter().take(MAX_TAGS).cloned()),
            year: item.year,
            runtime: item.runtime_minutes.filter(|m| *m > 0),
        })
    }
}

/// Removes empty and case-insensitively repeated names, keeping order.
fn dedup(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        let n = n.trim().to_string();
        if !n.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
            out.push(n);
        }
    }
    out
}

/// What the person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    /// Played to the end (90 % or more, or until the video ended).
    Finished,
    /// Watched a real stretch and stopped part-way (may come back to it).
    Watched,
    /// Started from the beginning and stopped within the first quarter. A
    /// later Watched or Finished for the same title cancels it.
    Abandoned,
    /// Marked as a favorite (removed again by unfavoriting).
    Favorited,
    /// Rated in a review, 1 to 10 (the Companion plugin's scale).
    Rated {
        /// The score given.
        score: u8,
    },
    /// Stayed on the title's details page for a while without playing it.
    Dwelled,
}

impl EventKind {
    /// Whether this is about watching (as opposed to browsing or rating).
    pub fn is_play(self) -> bool {
        matches!(
            self,
            EventKind::Finished | EventKind::Watched | EventKind::Abandoned
        )
    }
}

/// One recorded event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Id of the film or show (see [`Title::id`]).
    pub title: String,
    /// What happened.
    pub kind: EventKind,
    /// When, in Unix seconds (UTC).
    pub at: i64,
    /// Local hour of day, 0 to 23, for time-of-day rows.
    pub hour: u8,
}

/// Turns one play session into an event, or `None` when it says nothing
/// about taste (a few seconds of a trailer, a misclick).
///
/// - `start` and `end` are positions as fractions of the duration (0 to 1).
/// - `watched_seconds` counts actual playback, not seeking.
/// - `ended` is true when the video played through to its end.
pub fn classify_play(
    start: f64,
    end: f64,
    watched_seconds: f64,
    duration_seconds: f64,
    ended: bool,
) -> Option<EventKind> {
    if ended || end >= 0.9 {
        // Seeking straight to the end isn't finishing it.
        return (watched_seconds >= 60.0 || ended && watched_seconds >= duration_seconds * 0.5)
            .then_some(EventKind::Finished);
    }
    // Under a minute (or a quarter of something very short) is sampling.
    if watched_seconds < 60.0_f64.min(duration_seconds * 0.25) || watched_seconds < 10.0 {
        return None;
    }
    if start < 0.05 && end < 0.25 {
        Some(EventKind::Abandoned)
    } else {
        Some(EventKind::Watched)
    }
}

/// Everything recorded for one person on this device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Document format version ([`VERSION`]).
    pub version: u32,
    /// Events, oldest first.
    #[serde(default)]
    pub events: Vec<Event>,
    /// Feature snapshots of every title an event refers to.
    #[serde(default)]
    pub titles: BTreeMap<String, Title>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            version: VERSION,
            events: Vec::new(),
            titles: BTreeMap::new(),
        }
    }
}

/// One line of the history shown in Settings > Privacy.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    /// The title.
    pub title: Title,
    /// Most recent event for it, Unix seconds.
    pub last: i64,
    /// Its events, newest first.
    pub events: Vec<EventKind>,
}

impl Profile {
    /// Reads a stored document. Anything unreadable gives an empty profile
    /// (losing recommendations is better than failing to start).
    pub fn parse(json: &str) -> Profile {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// The document to store.
    pub fn to_json(&self) -> String {
        // Serialising plain structs and maps can't fail; an empty document
        // is the safe fallback all the same.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Nothing recorded.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// The titles the person has watched, rated or favorited (not just looked
    /// at the page of). They aren't recommended back to them.
    pub fn known(&self) -> std::collections::BTreeSet<String> {
        self.events
            .iter()
            .filter(|e| e.kind != EventKind::Dwelled)
            .map(|e| e.title.clone())
            .collect()
    }

    /// Records an event and refreshes the title's feature snapshot.
    ///
    /// Repeats that would only add noise are dropped: a second look at a
    /// details page within a day, or any look at the page of a title already
    /// watched. A new favorite or rating replaces the previous one.
    pub fn record(&mut self, title: Title, kind: EventKind, at: i64, hour: u8) {
        let id = title.id.clone();
        match kind {
            EventKind::Dwelled => {
                let repeat = self.events.iter().any(|e| {
                    e.title == id
                        && (e.kind.is_play()
                            || e.kind == EventKind::Dwelled && at - e.at < DWELL_REPEAT_SECONDS)
                });
                if repeat {
                    return;
                }
            }
            EventKind::Favorited => self
                .events
                .retain(|e| !(e.title == id && e.kind == EventKind::Favorited)),
            EventKind::Rated { .. } => self
                .events
                .retain(|e| !(e.title == id && matches!(e.kind, EventKind::Rated { .. }))),
            _ => {}
        }
        self.titles.insert(id.clone(), title);
        self.events.push(Event {
            title: id,
            kind,
            at,
            hour: hour.min(23),
        });
        if self.events.len() > MAX_EVENTS {
            let extra = self.events.len() - MAX_EVENTS;
            self.events.drain(..extra);
        }
        self.drop_orphans();
    }

    /// Takes back a favorite (the person unmarked it).
    pub fn unfavorite(&mut self, title_id: &str) {
        self.events
            .retain(|e| !(e.title == title_id && e.kind == EventKind::Favorited));
        self.drop_orphans();
    }

    /// Takes back a rating (the person deleted their review).
    pub fn unrate(&mut self, title_id: &str) {
        self.events
            .retain(|e| !(e.title == title_id && matches!(e.kind, EventKind::Rated { .. })));
        self.drop_orphans();
    }

    /// Forgets a title completely: every event and its features.
    pub fn forget(&mut self, title_id: &str) {
        self.events.retain(|e| e.title != title_id);
        self.titles.remove(title_id);
    }

    /// Drops events older than `keep_days` (none when `None`: keep forever).
    pub fn prune(&mut self, now: i64, keep_days: Option<u32>) {
        if let Some(days) = keep_days {
            let cutoff = now - i64::from(days) * 86_400;
            self.events.retain(|e| e.at >= cutoff);
            self.drop_orphans();
        }
    }

    /// Removes feature snapshots no event refers to any more.
    fn drop_orphans(&mut self) {
        // A set keeps this linear: it runs on every recorded event, on TVs.
        let used: std::collections::HashSet<&str> =
            self.events.iter().map(|e| e.title.as_str()).collect();
        self.titles.retain(|id, _| used.contains(id.as_str()));
    }

    /// When the oldest kept event happened.
    pub fn since(&self) -> Option<i64> {
        self.events.iter().map(|e| e.at).min()
    }

    /// Per-title history, most recent first.
    pub fn history(&self) -> Vec<HistoryEntry> {
        let mut out: Vec<HistoryEntry> = Vec::new();
        for e in self.events.iter().rev() {
            if let Some(h) = out.iter_mut().find(|h| h.title.id == e.title) {
                h.events.push(e.kind);
                continue;
            }
            if let Some(t) = self.titles.get(&e.title) {
                out.push(HistoryEntry {
                    title: t.clone(),
                    last: e.at,
                    events: vec![e.kind],
                });
            }
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lumara_core::model::Credit;

    /// A test title with the given genres.
    pub(crate) fn title(id: &str, kind: TitleKind, genres: &[&str]) -> Title {
        Title {
            id: id.into(),
            name: id.to_uppercase(),
            kind,
            genres: genres.iter().map(|g| g.to_string()).collect(),
            people: Vec::new(),
            studios: Vec::new(),
            tags: Vec::new(),
            year: Some(2010),
            runtime: Some(100),
        }
    }

    #[test]
    fn classify_play_cases() {
        // Played through.
        assert_eq!(
            classify_play(0.0, 0.95, 5400.0, 6000.0, false),
            Some(EventKind::Finished)
        );
        assert_eq!(
            classify_play(0.5, 1.0, 1500.0, 3000.0, true),
            Some(EventKind::Finished)
        );
        // Jumped to the end without watching.
        assert_eq!(classify_play(0.0, 0.95, 20.0, 6000.0, false), None);
        // A misclick.
        assert_eq!(classify_play(0.0, 0.01, 30.0, 6000.0, false), None);
        // Gave up early.
        assert_eq!(
            classify_play(0.0, 0.1, 600.0, 6000.0, false),
            Some(EventKind::Abandoned)
        );
        // Resumed and stopped again: still watching it.
        assert_eq!(
            classify_play(0.3, 0.5, 1200.0, 6000.0, false),
            Some(EventKind::Watched)
        );
        // A 90 s clip watched for 30 s counts (a quarter of it).
        assert_eq!(
            classify_play(0.0, 0.4, 30.0, 90.0, false),
            Some(EventKind::Watched)
        );
    }

    #[test]
    fn from_item_keeps_films_and_shows_only() {
        let mut item = MediaItem {
            id: "m1".into(),
            kind: ItemKind::Movie,
            title: "Film".into(),
            year: Some(1994),
            overview: None,
            tagline: None,
            official_rating: None,
            community_rating: None,
            critic_rating: None,
            runtime_minutes: Some(0),
            genres: vec!["Drama".into(), "drama".into(), " ".into()],
            primary: None,
            backdrop: None,
            logo: None,
            thumb: None,
            series_primary: None,
            episode: None,
            user: Default::default(),
            people: (0..15)
                .map(|i| Credit {
                    id: format!("p{i}"),
                    name: format!("P{i}"),
                    role: None,
                    image: None,
                    guest: i == 0,
                })
                .collect(),
            child_count: None,
            streams: Vec::new(),
            width: None,
            height: None,
            external: Default::default(),
            premiere: None,
            studios: vec!["A24".into()],
            tags: (0..20).map(|i| format!("t{i}")).collect(),
            file_size: None,
            can_delete: false,
            end_date: None,
            places: Vec::new(),
            music: None,
            chapters: Vec::new(),
            versions: Vec::new(),
        };
        let t = Title::from_item(&item);
        assert!(t.is_some());
        if let Some(t) = t {
            assert_eq!(t.kind, TitleKind::Film);
            assert_eq!(t.genres, vec!["Drama".to_string()]);
            assert_eq!(t.people.len(), MAX_PEOPLE);
            assert_eq!(t.people[0].id, "p1", "guest stars are left out");
            assert_eq!(t.tags.len(), MAX_TAGS);
            assert_eq!(t.runtime, None, "zero runtime means unknown");
        }
        item.kind = ItemKind::Episode;
        assert!(Title::from_item(&item).is_none());
        item.kind = ItemKind::Series;
        assert_eq!(
            Title::from_item(&item).map(|t| t.kind),
            Some(TitleKind::Show)
        );
    }

    #[test]
    fn record_drops_noise_and_replaces_ratings() {
        let mut p = Profile::default();
        let a = title("a", TitleKind::Film, &["Drama"]);
        p.record(a.clone(), EventKind::Dwelled, 1000, 20);
        p.record(a.clone(), EventKind::Dwelled, 2000, 20); // same day
        assert_eq!(p.events.len(), 1);
        assert!(
            !p.known().contains("a"),
            "a look at the page isn't knowing it"
        );
        p.record(a.clone(), EventKind::Finished, 3000, 21);
        p.record(a.clone(), EventKind::Dwelled, 3000 + 2 * 86_400, 20); // already watched
        assert_eq!(p.events.len(), 2);
        assert!(p.known().contains("a"));
        p.record(a.clone(), EventKind::Rated { score: 4 }, 4000, 21);
        p.record(a.clone(), EventKind::Rated { score: 9 }, 5000, 21);
        let ratings: Vec<_> = p
            .events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::Rated { .. }))
            .collect();
        assert_eq!(ratings.len(), 1);
        assert_eq!(ratings[0].kind, EventKind::Rated { score: 9 });
        p.record(a.clone(), EventKind::Favorited, 6000, 21);
        p.record(a, EventKind::Favorited, 7000, 21);
        p.unfavorite("a");
        assert!(!p.events.iter().any(|e| e.kind == EventKind::Favorited));
        p.unrate("a");
        assert_eq!(p.events.len(), 2);
    }

    #[test]
    fn record_caps_the_log_and_drops_orphans() {
        let mut p = Profile::default();
        for i in 0..(MAX_EVENTS + 5) {
            let t = title(&format!("t{i}"), TitleKind::Film, &["Drama"]);
            p.record(t, EventKind::Watched, i as i64, 12);
        }
        assert_eq!(p.events.len(), MAX_EVENTS);
        assert_eq!(p.titles.len(), MAX_EVENTS);
        assert!(!p.titles.contains_key("t0"));
        assert_eq!(p.since(), Some(5));
    }

    #[test]
    fn prune_and_forget() {
        let mut p = Profile::default();
        let day = 86_400;
        p.record(
            title("old", TitleKind::Film, &[]),
            EventKind::Finished,
            0,
            1,
        );
        p.record(
            title("new", TitleKind::Show, &[]),
            EventKind::Watched,
            100 * day,
            1,
        );
        p.prune(100 * day, None);
        assert_eq!(p.events.len(), 2);
        p.prune(100 * day, Some(90));
        assert_eq!(p.events.len(), 1);
        assert!(!p.titles.contains_key("old"));
        p.forget("new");
        assert!(p.is_empty());
        assert!(p.titles.is_empty());
    }

    #[test]
    fn history_groups_by_title_newest_first() {
        let mut p = Profile::default();
        let a = title("a", TitleKind::Film, &[]);
        let b = title("b", TitleKind::Show, &[]);
        p.record(a.clone(), EventKind::Watched, 10, 1);
        p.record(b, EventKind::Finished, 20, 1);
        p.record(a, EventKind::Finished, 30, 1);
        let h = p.history();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].title.id, "a");
        assert_eq!(h[0].last, 30);
        assert_eq!(h[0].events, vec![EventKind::Finished, EventKind::Watched]);
        assert_eq!(h[1].title.id, "b");
    }

    #[test]
    fn json_round_trip_and_bad_input() {
        let mut p = Profile::default();
        p.record(
            title("a", TitleKind::Film, &["Drama"]),
            EventKind::Rated { score: 8 },
            10,
            22,
        );
        let back = Profile::parse(&p.to_json());
        assert_eq!(back, p);
        assert!(Profile::parse("not json").is_empty());
        assert!(Profile::parse("{}").is_empty());
        // A document from an older build without optional fields still reads.
        let lean = r#"{"version":1,"events":[{"title":"x","kind":{"type":"finished"},"at":5,"hour":3}],
            "titles":{"x":{"id":"x","name":"X","kind":"film"}}}"#;
        let p = Profile::parse(lean);
        assert_eq!(p.events.len(), 1);
        assert!(p.titles["x"].genres.is_empty());
    }
}
