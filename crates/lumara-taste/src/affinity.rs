//! Affinities: how much the person seems to like each genre, person, studio,
//! tag and decade, from the events in their profile.
//!
//! Two steps, both pure:
//!
//! 1. [`title_weights`]: each event adds or subtracts from its title,
//!    scaled by how long ago it happened (exponential decay with a
//!    [`HALF_LIFE_DAYS`] half-life, so last month counts far more than last
//!    year). A title's total is capped, so one long-running show binged for a
//!    week doesn't drown everything else out.
//! 2. [`Affinity::from_weights`]: each title passes its weight on to its
//!    features. A title with five genres gives each `1/sqrt(5)` of its weight,
//!    not all of it, so genre-heavy metadata doesn't count five times. Each
//!    facet is then scaled to -1..1 by its strongest value, which keeps facets
//!    comparable (there are far more people than genres).
//!
//! The weights per event kind are judgement calls, picked so that finishing
//! something says more than starting it, an explicit rating says the most,
//! and giving up early pulls down without outweighing everything watched.

// Only ordered maps: std's hash works in 64 bits, which the JavaScript build for
// older TVs has to emulate.
use std::collections::BTreeMap;

use serde::Serialize;

use crate::profile::{Event, EventKind, Profile, Title};

/// After this many days an event counts half as much.
pub const HALF_LIFE_DAYS: f64 = 120.0;

/// Highest total weight one title can reach (about three finished
/// viewings). Keeps a binged series from dominating.
const TITLE_CAP: f64 = 3.0;
/// Lowest total weight one title can reach.
const TITLE_FLOOR: f64 = -2.0;

/// A kind of feature the engine learns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Facet {
    /// A genre ("Drama").
    Genre,
    /// A tag or keyword ("heist"), the server's nearest thing to a mood.
    Tag,
    /// Someone in the cast or crew.
    Person,
    /// A studio or TV network.
    Studio,
    /// The decade it came out ("1990s").
    Decade,
}

impl Facet {
    /// Every facet, in the order Settings lists them.
    pub const ALL: [Facet; 5] = [
        Facet::Genre,
        Facet::Tag,
        Facet::Person,
        Facet::Studio,
        Facet::Decade,
    ];

    /// Stable id (i18n keys, DOM ids).
    pub const fn id(self) -> &'static str {
        match self {
            Facet::Genre => "genre",
            Facet::Tag => "tag",
            Facet::Person => "person",
            Facet::Studio => "studio",
            Facet::Decade => "decade",
        }
    }
}

/// One feature of a title: which facet, a matching key and a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    /// Which facet.
    pub facet: Facet,
    /// Comparison key: lower-cased names, person ids, `"1990"` for decades.
    pub key: String,
    /// What to show ("Drama", "Jane Doe", "1990s").
    pub label: String,
}

/// Every feature of a title, grouped by facet in [`Facet::ALL`] order.
pub fn features(t: &Title) -> Vec<Feature> {
    let named = |facet, names: &[String]| {
        names
            .iter()
            .map(move |n| Feature {
                facet,
                key: n.to_lowercase(),
                label: n.clone(),
            })
            .collect::<Vec<_>>()
    };
    let mut out = named(Facet::Genre, &t.genres);
    out.extend(named(Facet::Tag, &t.tags));
    out.extend(t.people.iter().map(|p| Feature {
        facet: Facet::Person,
        key: p.id.clone(),
        label: p.name.clone(),
    }));
    out.extend(named(Facet::Studio, &t.studios));
    if let Some(y) = t.year.filter(|y| *y > 1800) {
        let d = y - y.rem_euclid(10);
        out.push(Feature {
            facet: Facet::Decade,
            key: d.to_string(),
            label: format!("{d}s"),
        });
    }
    out
}

/// How much an event of this kind says, before decay. Positive = liked.
pub fn event_weight(kind: EventKind) -> f64 {
    match kind {
        EventKind::Finished => 1.0,
        EventKind::Watched => 0.5,
        EventKind::Abandoned => -0.6,
        EventKind::Favorited => 1.2,
        // 1 → -1.5, 5.5 → 0, 10 → +1.5.
        EventKind::Rated { score } => (f64::from(score.clamp(1, 10)) - 5.5) / 4.5 * 1.5,
        EventKind::Dwelled => 0.15,
    }
}

/// How much an event `age_seconds` old still counts (1 = today).
pub fn decay(age_seconds: i64) -> f64 {
    let days = age_seconds.max(0) as f64 / 86_400.0;
    0.5_f64.powf(days / HALF_LIFE_DAYS)
}

/// Each title's total weight from the events `keep` accepts, at time `now`.
///
/// Giving up early on a title is forgotten once the person watches more of
/// it later: they came back, so it wasn't a rejection.
pub fn title_weights(
    profile: &Profile,
    now: i64,
    keep: impl Fn(&Event) -> bool,
) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for (i, e) in profile.events.iter().enumerate() {
        if !keep(e) {
            continue;
        }
        if e.kind == EventKind::Abandoned
            && profile.events[i + 1..].iter().any(|later| {
                later.title == e.title
                    && matches!(later.kind, EventKind::Watched | EventKind::Finished)
            })
        {
            continue;
        }
        *out.entry(e.title.clone()).or_default() += event_weight(e.kind) * decay(now - e.at);
    }
    for w in out.values_mut() {
        *w = w.clamp(TITLE_FLOOR, TITLE_CAP);
    }
    out
}

/// Learned affinities, each facet scaled to -1..1.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Affinity {
    values: BTreeMap<Facet, BTreeMap<String, f64>>,
    labels: BTreeMap<(Facet, String), String>,
    /// Titles that contributed, with a positive total.
    pub liked_titles: usize,
}

impl Affinity {
    /// Builds affinities from per-title weights (see [`title_weights`]).
    pub fn from_weights(profile: &Profile, weights: &BTreeMap<String, f64>) -> Affinity {
        let mut a = Affinity::default();
        for (id, w) in weights {
            let Some(t) = profile.titles.get(id) else {
                continue;
            };
            if *w > 0.0 {
                a.liked_titles += 1;
            }
            let feats = features(t);
            for facet in Facet::ALL {
                let of: Vec<&Feature> = feats.iter().filter(|f| f.facet == facet).collect();
                if of.is_empty() {
                    continue;
                }
                let share = w / (of.len() as f64).sqrt();
                for f in of {
                    *a.values
                        .entry(facet)
                        .or_default()
                        .entry(f.key.clone())
                        .or_default() += share;
                    a.labels
                        .entry((facet, f.key.clone()))
                        .or_insert_with(|| f.label.clone());
                }
            }
        }
        for map in a.values.values_mut() {
            let max = map.values().fold(0.0_f64, |m, v| m.max(v.abs()));
            if max > 0.0 {
                for v in map.values_mut() {
                    *v /= max;
                }
            }
        }
        a
    }

    /// The whole profile's affinities at time `now`.
    pub fn of(profile: &Profile, now: i64) -> Affinity {
        Affinity::from_weights(profile, &title_weights(profile, now, |_| true))
    }

    /// Affinity for one feature (0 when unknown).
    pub fn get(&self, facet: Facet, key: &str) -> f64 {
        self.values
            .get(&facet)
            .and_then(|m| m.get(key))
            .copied()
            .unwrap_or(0.0)
    }

    /// Nothing learned yet.
    pub fn is_empty(&self) -> bool {
        self.values.values().all(BTreeMap::is_empty)
    }

    /// The strongest liked features of a facet, best first: `(label, 0..1)`.
    pub fn top(&self, facet: Facet, n: usize) -> Vec<(String, f64)> {
        self.ranked(facet, n, true)
    }

    /// The most disliked features of a facet, worst first: `(label, 0..1)`.
    pub fn bottom(&self, facet: Facet, n: usize) -> Vec<(String, f64)> {
        self.ranked(facet, n, false)
    }

    fn ranked(&self, facet: Facet, n: usize, liked: bool) -> Vec<(String, f64)> {
        let Some(map) = self.values.get(&facet) else {
            return Vec::new();
        };
        let mut v: Vec<(&String, f64)> = map
            .iter()
            .map(|(k, v)| (k, if liked { *v } else { -*v }))
            // Tiny values are rounding noise from decay, not a preference.
            .filter(|(_, v)| *v > 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        v.into_iter()
            .take(n)
            .map(|(k, v)| {
                let label = self
                    .labels
                    .get(&(facet, k.clone()))
                    .cloned()
                    .unwrap_or_else(|| k.clone());
                (label, v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::TitleKind;
    use crate::profile::tests::title;

    const DAY: i64 = 86_400;

    #[test]
    fn decay_halves_each_half_life() {
        assert!((decay(0) - 1.0).abs() < 1e-9);
        assert!((decay(-50) - 1.0).abs() < 1e-9, "future events count fully");
        let half = decay((HALF_LIFE_DAYS as i64) * DAY);
        assert!((half - 0.5).abs() < 1e-6);
        assert!(decay(365 * DAY) < 0.15);
    }

    #[test]
    fn rating_weights_are_symmetric() {
        assert!((event_weight(EventKind::Rated { score: 10 }) - 1.5).abs() < 1e-9);
        assert!((event_weight(EventKind::Rated { score: 1 }) + 1.5).abs() < 1e-9);
        assert!(
            event_weight(EventKind::Rated { score: 0 }) < -1.4,
            "clamped"
        );
        assert!(event_weight(EventKind::Finished) > event_weight(EventKind::Watched));
        assert!(event_weight(EventKind::Abandoned) < 0.0);
    }

    #[test]
    fn titles_are_capped_and_returning_cancels_abandon() {
        let mut p = Profile::default();
        let show = title("show", TitleKind::Show, &["Drama"]);
        for i in 0..10 {
            p.record(show.clone(), EventKind::Finished, i, 20);
        }
        let film = title("film", TitleKind::Film, &["Horror"]);
        p.record(film.clone(), EventKind::Abandoned, 20, 20);
        let w = title_weights(&p, 30, |_| true);
        assert!((w["show"] - TITLE_CAP).abs() < 1e-9);
        assert!(w["film"] < 0.0);
        p.record(film, EventKind::Watched, 40, 20);
        let w = title_weights(&p, 50, |_| true);
        assert!(w["film"] > 0.0, "came back to it: not a rejection");
    }

    #[test]
    fn features_and_decades() {
        let mut t = title("a", TitleKind::Film, &["Drama", "Crime"]);
        t.year = Some(1994);
        t.tags = vec!["Heist".into()];
        t.studios = vec!["Studio".into()];
        let f = features(&t);
        assert_eq!(f.len(), 5);
        assert_eq!(f[0].key, "drama");
        assert_eq!(f[0].label, "Drama");
        let d = f.iter().find(|x| x.facet == Facet::Decade);
        assert_eq!(d.map(|d| d.label.as_str()), Some("1990s"));
        t.year = None;
        assert!(!features(&t).iter().any(|x| x.facet == Facet::Decade));
    }

    #[test]
    fn affinity_splits_and_normalises() {
        let mut p = Profile::default();
        // One single-genre drama and one film with five genres, both finished.
        p.record(
            title("a", TitleKind::Film, &["Drama"]),
            EventKind::Finished,
            0,
            20,
        );
        p.record(
            title(
                "b",
                TitleKind::Film,
                &["Action", "Comedy", "Drama", "Family", "War"],
            ),
            EventKind::Finished,
            0,
            20,
        );
        p.record(
            title("c", TitleKind::Film, &["Horror"]),
            EventKind::Abandoned,
            0,
            20,
        );
        let a = Affinity::of(&p, 0);
        assert_eq!(a.liked_titles, 2);
        assert!(
            (a.get(Facet::Genre, "drama") - 1.0).abs() < 1e-9,
            "the strongest is 1"
        );
        let action = a.get(Facet::Genre, "action");
        assert!(
            action > 0.2 && action < 0.5,
            "a fifth-of-a-film share: {action}"
        );
        assert!(a.get(Facet::Genre, "horror") < 0.0);
        assert_eq!(a.get(Facet::Genre, "western"), 0.0);
        let top = a.top(Facet::Genre, 2);
        assert_eq!(top[0].0, "Drama");
        assert_eq!(a.bottom(Facet::Genre, 5)[0].0, "Horror");
        assert!(a.top(Facet::Studio, 3).is_empty());
    }

    #[test]
    fn older_events_count_less() {
        let mut p = Profile::default();
        p.record(
            title("old", TitleKind::Film, &["Western"]),
            EventKind::Finished,
            0,
            20,
        );
        p.record(
            title("new", TitleKind::Film, &["Sci-Fi"]),
            EventKind::Finished,
            365 * DAY,
            20,
        );
        let a = Affinity::of(&p, 365 * DAY);
        assert!(a.get(Facet::Genre, "sci-fi") > a.get(Facet::Genre, "western") * 3.0);
    }
}
