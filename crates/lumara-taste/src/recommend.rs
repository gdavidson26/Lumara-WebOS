//! Scoring candidate titles and building the personalised Home rows.
//!
//! Candidates come from the app as plain library items (a neutral "unwatched
//! films and shows" list, so the request itself says nothing about taste).
//! Everything below runs on the device:
//!
//! - **Recommended for you**: each candidate's features scored against the
//!   whole profile's affinities, then re-ranked so the row isn't twenty
//!   titles of one genre ([`diversify`]).
//! - **Because you watched X**: X is the most recent title the person
//!   finished, favorited or rated well; candidates are ranked by how much
//!   they share with X, nudged by overall taste.
//! - **Your kind of evening** (or morning, afternoon, late night): affinities
//!   learned only from what was watched at this time of day, plus a lean
//!   towards the films-or-shows mix and the running times usual then.
//!
//! Rows stay hidden until there is enough to go on (a cold start shows
//! nothing rather than random titles). A title must match on something that
//! says what it *is* (a genre, tag or person); sharing only a decade or a
//! studio isn't a reason to suggest it. A title near the start of one row is
//! moved down the next row (not removed, so small libraries keep their rows).

// Not HashSet: see `affinity`.
use std::collections::BTreeSet;
use std::rc::Rc;

use lumara_core::model::MediaItem;

use crate::affinity::{Affinity, Facet, Feature, features, title_weights};
use crate::profile::{EventKind, Profile, Title, TitleKind};

/// Most titles in one row.
pub const ROW_SIZE: usize = 20;
/// Liked titles needed before "Recommended for you" appears.
const MIN_LIKED: usize = 2;
/// Liked titles at this time of day needed for the time-of-day row.
const MIN_DAYPART_LIKED: usize = 3;
/// Fewer matches than this and a row isn't worth showing.
const MIN_ROW: usize = 4;
/// Below this a candidate is no better than a random pick.
const MIN_SCORE: f64 = 0.05;
/// The first this-many titles of a row (about what's on screen at once)...
const DEDUP_HEAD: usize = 10;
/// ...lose this much in later rows, which sends them towards the end.
const REPEAT_PENALTY: f64 = 0.35;
/// How much "Because you watched" candidates must share with the seed.
const MIN_SIMILARITY: f64 = 0.2;
/// Recent titles tried as the "Because you watched" seed, newest first.
const MAX_SEEDS: usize = 3;
/// How strongly [`diversify`] avoids repeating a genre mix. At 0.4 a title
/// in another genre the person likes about two-thirds as much gets in second.
const DIVERSITY: f64 = 0.4;

/// How much each facet counts when scoring. Genres say the most about what
/// someone wants to watch; who made it and when matter less.
const FACET_WEIGHTS: [(Facet, f64); 5] = [
    (Facet::Genre, 1.0),
    (Facet::Tag, 0.6),
    (Facet::Person, 0.5),
    (Facet::Studio, 0.35),
    (Facet::Decade, 0.25),
];

/// A part of the day, by local hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daypart {
    /// 05:00 to 11:59.
    Morning,
    /// 12:00 to 16:59.
    Afternoon,
    /// 17:00 to 21:59.
    Evening,
    /// 22:00 to 04:59.
    LateNight,
}

impl Daypart {
    /// The part of the day an hour (0 to 23) falls in.
    pub fn from_hour(hour: u8) -> Daypart {
        match hour {
            5..=11 => Daypart::Morning,
            12..=16 => Daypart::Afternoon,
            17..=21 => Daypart::Evening,
            _ => Daypart::LateNight,
        }
    }

    /// Stable id (i18n keys).
    pub const fn id(self) -> &'static str {
        match self {
            Daypart::Morning => "morning",
            Daypart::Afternoon => "afternoon",
            Daypart::Evening => "evening",
            Daypart::LateNight => "late_night",
        }
    }
}

/// Why a title was picked: its best-matching feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Reason {
    /// Which kind of feature.
    pub facet: Facet,
    /// Its label ("Drama", "Jane Doe").
    pub label: String,
}

/// One recommended title.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    /// Item id (a film or show).
    pub id: String,
    /// Ranking score (higher is better; only meaningful within a row).
    pub score: f64,
    /// The feature that counted most, for the card's second line.
    pub reason: Option<Reason>,
}

/// The "Because you watched" row.
#[derive(Debug, Clone, PartialEq)]
pub struct BecauseRow {
    /// The title it's based on.
    pub seed_id: String,
    /// Its name, for the row title.
    pub seed_name: String,
    /// Similar titles, best first.
    pub picks: Vec<Pick>,
}

/// The time-of-day row.
#[derive(Debug, Clone, PartialEq)]
pub struct DaypartRow {
    /// Which part of the day it's for (the row title says so).
    pub daypart: Daypart,
    /// Titles, best first.
    pub picks: Vec<Pick>,
}

/// Every personalised row. Empty or `None` means "don't show it".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rows {
    /// Recommended for you.
    pub for_you: Vec<Pick>,
    /// Because you watched...
    pub because: Option<BecauseRow>,
    /// Your kind of evening (or other part of the day).
    pub daypart: Option<DaypartRow>,
}

/// Facets that say what a title *is*. A candidate needs a positive match on
/// one of these; decade and studio only adjust the order.
const fn is_core(facet: Facet) -> bool {
    matches!(facet, Facet::Genre | Facet::Tag | Facet::Person)
}

/// How well one title fits a set of affinities.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// Overall score, every facet included (for ranking).
    pub total: f64,
    /// The genre, tag and people part alone (for deciding whether to suggest
    /// it at all).
    pub core: f64,
    /// The feature that counted most (never a decade: "because it's from the
    /// 2010s" isn't a reason anyone gives).
    pub reason: Option<Reason>,
}

/// How well a title fits the affinities.
///
/// Per facet, the title's features' affinities are summed and divided by
/// `sqrt(count)` (the same split used when learning), then weighted by
/// [`FACET_WEIGHTS`]. Disliked features pull the score below zero.
pub fn score(aff: &Affinity, t: &Title) -> Fit {
    score_features(aff, &features(t))
}

/// [`score`] for features that are already worked out.
fn score_features(aff: &Affinity, feats: &[Feature]) -> Fit {
    let mut fit = Fit {
        total: 0.0,
        core: 0.0,
        reason: None,
    };
    let mut best = 0.0;
    for (facet, weight) in FACET_WEIGHTS {
        let of: Vec<_> = feats.iter().filter(|f| f.facet == facet).collect();
        if of.is_empty() {
            continue;
        }
        let norm = (of.len() as f64).sqrt();
        for f in of {
            let part = weight * aff.get(facet, &f.key) / norm;
            fit.total += part;
            if is_core(facet) {
                fit.core += part;
            }
            if facet != Facet::Decade && part > best {
                best = part;
                fit.reason = Some(Reason {
                    facet,
                    label: f.label.clone(),
                });
            }
        }
    }
    fit
}

/// How alike two titles are, 0 to 1: per facet, the overlap of their
/// features (cosine of the two sets), weighted by [`FACET_WEIGHTS`] over the
/// facets `a` has at all, so missing metadata on `a` doesn't count against.
/// Titles sharing no genre, tag or person score 0, however close in decade.
pub fn similarity(a: &Title, b: &Title) -> f64 {
    similarity_of(&features(a), &features(b))
}

/// [`similarity`] for features that are already worked out.
fn similarity_of(fa: &[Feature], fb: &[Feature]) -> f64 {
    let shares_core = fa
        .iter()
        .filter(|f| is_core(f.facet))
        .any(|f| fb.iter().any(|g| g.facet == f.facet && g.key == f.key));
    if !shares_core {
        return 0.0;
    }
    let mut num = 0.0;
    let mut den = 0.0;
    for (facet, weight) in FACET_WEIGHTS {
        let ka = keys(fa, facet);
        if ka.is_empty() {
            continue;
        }
        den += weight;
        let kb = keys(fb, facet);
        if kb.is_empty() {
            continue;
        }
        let inter = ka.iter().filter(|k| kb.contains(k)).count() as f64;
        num += weight * inter / ((ka.len() * kb.len()) as f64).sqrt();
    }
    if den > 0.0 { num / den } else { 0.0 }
}

/// One facet's keys, each once (a person can be both director and actor). A
/// title has a dozen at most, so looking through them beats building a set.
fn keys(features: &[Feature], facet: Facet) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for f in features.iter().filter(|f| f.facet == facet) {
        if !out.contains(&f.key.as_str()) {
            out.push(&f.key);
        }
    }
    out
}

/// Genre overlap (Jaccard) of two titles' features, used to keep rows varied.
fn genre_overlap(a: &[Feature], b: &[Feature]) -> f64 {
    let ga = keys(a, Facet::Genre);
    let gb = keys(b, Facet::Genre);
    let both = ga.iter().filter(|g| gb.contains(g)).count();
    let union = ga.len() + gb.len() - both;
    if union == 0 {
        0.0
    } else {
        both as f64 / union as f64
    }
}

/// A candidate title with its library item's extra facts.
struct Candidate {
    title: Title,
    /// Its features, worked out once: every row compares them many times.
    features: Vec<Feature>,
    /// Community rating 0 to 10, a small tie-breaker.
    rating: Option<f32>,
}

/// The titles to choose from, with their features worked out.
///
/// It's filled as the library arrives, a few titles at a time, so a slow TV
/// never has to prepare all of them in one go.
#[derive(Default)]
pub struct Candidates {
    list: Vec<Candidate>,
    ids: BTreeSet<String>,
}

impl Candidates {
    /// Adds the films and shows worth suggesting: not watched, not in
    /// progress (Continue watching has those), and each only once.
    pub fn add(&mut self, items: &[MediaItem]) {
        for i in items {
            if i.user.played
                || i.user.progress_percent.unwrap_or(0.0) > 0.0
                || self.ids.contains(&i.id)
            {
                continue;
            }
            let Some(title) = Title::from_item(i) else {
                continue;
            };
            self.ids.insert(i.id.clone());
            self.list.push(Candidate {
                features: features(&title),
                title,
                rating: i.community_rating,
            });
        }
    }
}

/// A small nudge (at most ±0.05) towards titles people rate well, so equal
/// taste scores don't come out in arbitrary order.
fn rating_prior(rating: Option<f32>) -> f64 {
    rating.map_or(0.0, |r| {
        ((f64::from(r) - 6.5) / 3.5).clamp(-1.0, 1.0) * 0.05
    })
}

/// Greedy re-ranking: repeatedly takes the best remaining title, after
/// subtracting [`DIVERSITY`] × its genre overlap with the closest title
/// already taken (maximal marginal relevance, simplified).
fn diversify(mut pool: Vec<(usize, Pick)>, cands: &[Candidate], n: usize) -> Vec<Pick> {
    drop_hopeless(&mut pool, n);
    take_varied(pool, cands, n)
}

/// Leaves out the titles that can't be among the `n` taken, whatever else is.
///
/// A title loses [`DIVERSITY`] at most. While fewer than `n` are taken, one of
/// the `n` best is still there, so a title further than that below the last of
/// them never wins. Comparing its genres with every pick would be wasted, and
/// that comparing is the slowest part of a row on a 2020 TV.
fn drop_hopeless(pool: &mut Vec<(usize, Pick)>, n: usize) {
    if n == 0 || pool.len() <= n {
        return;
    }
    let mut scores: Vec<f64> = pool.iter().map(|(_, p)| p.score).collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let floor = scores[n - 1] - DIVERSITY;
    pool.retain(|(_, p)| p.score >= floor);
}

/// The picking itself, over whatever is in `pool`.
fn take_varied(mut pool: Vec<(usize, Pick)>, cands: &[Candidate], n: usize) -> Vec<Pick> {
    let mut out: Vec<Pick> = Vec::new();
    // Each remaining title's overlap with the closest one taken so far. Only
    // the newest pick can raise it, so no two titles are compared twice.
    let mut closest = vec![0.0_f64; pool.len()];
    while out.len() < n && !pool.is_empty() {
        let mut best_i = 0;
        let mut best_v = f64::NEG_INFINITY;
        for (i, ((_, p), overlap)) in pool.iter().zip(&closest).enumerate() {
            let v = p.score - DIVERSITY * overlap;
            if v > best_v {
                best_v = v;
                best_i = i;
            }
        }
        let (taken, pick) = pool.remove(best_i);
        closest.remove(best_i);
        out.push(pick);
        for ((i, _), overlap) in pool.iter().zip(&mut closest) {
            *overlap = overlap.max(genre_overlap(&cands[*i].features, &cands[taken].features));
        }
    }
    out
}

/// Sorts best first, ties by id so results are stable between runs.
fn sort_picks(v: &mut [(usize, Pick)]) {
    v.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
}

/// Ids in the visible head of a row.
fn head(picks: &[Pick]) -> impl Iterator<Item = String> + '_ {
    picks.iter().take(DEDUP_HEAD).map(|p| p.id.clone())
}

/// [`REPEAT_PENALTY`] if an earlier row already shows this title up front.
fn repeat(shown: &BTreeSet<String>, id: &str) -> f64 {
    if shown.contains(id) {
        REPEAT_PENALTY
    } else {
        0.0
    }
}

/// Builds every personalised row in one go. The app uses [`RowsBuilder`], which
/// does the same in steps.
pub fn rows(profile: &Profile, items: &[MediaItem], now: i64, hour: u8) -> Rows {
    let mut candidates = Candidates::default();
    candidates.add(items);
    let mut b = RowsBuilder::new(profile.clone(), Rc::new(candidates), now, hour);
    while b.step() {}
    b.finish()
}

/// Builds the personalised rows from the profile and the candidates, at time
/// `now` (Unix seconds) and local `hour` (0 to 23), one step at a time.
///
/// Scoring a whole library kept a 2020 TV busy for two seconds, with nothing
/// drawn meanwhile. The caller rests between the steps instead.
pub struct RowsBuilder {
    profile: Profile,
    candidates: Rc<Candidates>,
    now: i64,
    hour: u8,
    /// The next step to take.
    next: Step,
    /// How many candidates have been scored.
    scored: usize,
    affinity: Affinity,
    /// Titles the person already knows, which are never suggested.
    known: BTreeSet<String>,
    /// How well each candidate fits; `None` for the ones already known.
    taste: Vec<Option<Fit>>,
    /// Titles at the front of the rows made so far.
    shown: BTreeSet<String>,
    rows: Rows,
}

/// The steps of a [`RowsBuilder`], in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Learn,
    Score,
    ForYou,
    Because,
    Daypart,
    Done,
}

/// Candidates scored in one step.
const SCORE_AT_ONCE: usize = 50;

impl RowsBuilder {
    /// Starts on a set of rows. Nothing is worked out until [`Self::step`].
    pub fn new(profile: Profile, candidates: Rc<Candidates>, now: i64, hour: u8) -> Self {
        Self {
            profile,
            now,
            hour,
            next: if candidates.list.is_empty() {
                Step::Done
            } else {
                Step::Learn
            },
            candidates,
            scored: 0,
            affinity: Affinity::default(),
            known: BTreeSet::new(),
            taste: Vec::new(),
            shown: BTreeSet::new(),
            rows: Rows::default(),
        }
    }

    /// Does the next piece of work. `false` when everything is done.
    pub fn step(&mut self) -> bool {
        let candidates = self.candidates.clone();
        let cands = &candidates.list;
        self.next = match self.next {
            Step::Learn => {
                self.affinity = Affinity::of(&self.profile, self.now);
                self.known = self.profile.known();
                Step::Score
            }
            Step::Score => {
                let to = (self.scored + SCORE_AT_ONCE).min(cands.len());
                for c in &cands[self.scored..to] {
                    let fit = (!self.known.contains(&c.title.id))
                        .then(|| score_features(&self.affinity, &c.features));
                    self.taste.push(fit);
                }
                self.scored = to;
                if to < cands.len() {
                    Step::Score
                } else {
                    Step::ForYou
                }
            }
            Step::ForYou => {
                self.for_you(cands);
                Step::Because
            }
            Step::Because => {
                let whole = title_weights(&self.profile, self.now, |_| true);
                self.rows.because =
                    because_row(&self.profile, cands, &self.taste, &whole, &self.shown);
                if let Some(b) = &self.rows.because {
                    self.shown.extend(head(&b.picks));
                }
                Step::Daypart
            }
            Step::Daypart => {
                let whole = title_weights(&self.profile, self.now, |_| true);
                self.rows.daypart = daypart_row(
                    &self.profile,
                    cands,
                    &self.known,
                    &whole,
                    &self.shown,
                    self.now,
                    self.hour,
                );
                Step::Done
            }
            Step::Done => Step::Done,
        };
        self.next != Step::Done
    }

    /// The rows made so far: all of them once [`Self::step`] says `false`.
    pub fn finish(self) -> Rows {
        self.rows
    }

    /// Recommended for you.
    fn for_you(&mut self, cands: &[Candidate]) {
        if self.affinity.liked_titles < MIN_LIKED {
            return;
        }
        let mut pool: Vec<(usize, Pick)> = cands
            .iter()
            .zip(&self.taste)
            .enumerate()
            .filter_map(|(i, (c, fit))| {
                let fit = fit.as_ref().filter(|f| f.core > MIN_SCORE)?;
                Some((
                    i,
                    Pick {
                        id: c.title.id.clone(),
                        score: fit.total + rating_prior(c.rating),
                        reason: fit.reason.clone(),
                    },
                ))
            })
            .collect();
        sort_picks(&mut pool);
        self.rows.for_you = diversify(pool, cands, ROW_SIZE);
        self.shown = head(&self.rows.for_you).collect();
    }
}

/// The "Because you watched" row. The seed is the most recent title the
/// person finished, favorited or rated 7 or more (and still likes overall);
/// when the library has too little like it, the next most recent is tried,
/// up to [`MAX_SEEDS`].
fn because_row(
    profile: &Profile,
    cands: &[Candidate],
    taste: &[Option<Fit>],
    whole: &std::collections::BTreeMap<String, f64>,
    shown: &BTreeSet<String>,
) -> Option<BecauseRow> {
    let mut seeds: Vec<&Title> = Vec::new();
    for e in profile.events.iter().rev() {
        let good = match e.kind {
            EventKind::Finished | EventKind::Favorited => true,
            EventKind::Rated { score } => score >= 7,
            _ => false,
        };
        if !good
            || !whole.get(&e.title).is_some_and(|w| *w > 0.0)
            || seeds.iter().any(|s| s.id == e.title)
        {
            continue;
        }
        if let Some(t) = profile.titles.get(&e.title) {
            seeds.push(t);
        }
        if seeds.len() == MAX_SEEDS {
            break;
        }
    }
    seeds.into_iter().find_map(|seed| {
        let seed_features = features(seed);
        let mut pool: Vec<(usize, Pick)> = cands
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let fit = taste[i].as_ref()?;
                let sim = similarity_of(&seed_features, &c.features);
                (sim >= MIN_SIMILARITY).then(|| {
                    (
                        i,
                        Pick {
                            id: c.title.id.clone(),
                            score: sim + 0.25 * fit.total + rating_prior(c.rating)
                                - repeat(shown, &c.title.id),
                            reason: None,
                        },
                    )
                })
            })
            .collect();
        sort_picks(&mut pool);
        pool.truncate(ROW_SIZE);
        (pool.len() >= MIN_ROW).then(|| BecauseRow {
            seed_id: seed.id.clone(),
            seed_name: seed.name.clone(),
            picks: pool.into_iter().map(|(_, p)| p).collect(),
        })
    })
}

/// The time-of-day row, or `None` without enough viewing at this time of day
/// (or when all viewing happens now, which would just repeat the first row).
fn daypart_row(
    profile: &Profile,
    cands: &[Candidate],
    known: &BTreeSet<String>,
    whole: &std::collections::BTreeMap<String, f64>,
    shown: &BTreeSet<String>,
    now: i64,
    hour: u8,
) -> Option<DaypartRow> {
    let part = Daypart::from_hour(hour);
    let weights = title_weights(profile, now, |e| Daypart::from_hour(e.hour) == part);
    let aff = Affinity::from_weights(profile, &weights);
    let liked_now: Vec<&Title> = weights
        .iter()
        .filter(|(_, w)| **w > 0.0)
        .filter_map(|(id, _)| profile.titles.get(id))
        .collect();
    let liked_any = whole.values().filter(|w| **w > 0.0).count();
    if liked_now.len() < MIN_DAYPART_LIKED || liked_any < liked_now.len() + 2 {
        return None;
    }
    let films = liked_now
        .iter()
        .filter(|t| t.kind == TitleKind::Film)
        .count() as f64;
    let film_share = films / liked_now.len() as f64;
    let mut runtimes: Vec<u32> = liked_now
        .iter()
        .filter(|t| t.kind == TitleKind::Film)
        .filter_map(|t| t.runtime)
        .collect();
    runtimes.sort_unstable();
    let typical = runtimes.get(runtimes.len() / 2).copied();

    let mut pool: Vec<(usize, Pick)> = cands
        .iter()
        .enumerate()
        .filter(|(_, c)| !known.contains(&c.title.id))
        .filter_map(|(i, c)| {
            let fit = score_features(&aff, &c.features);
            if fit.core <= MIN_SCORE {
                return None;
            }
            // Lean towards what's usually watched now: films or shows...
            let share = if c.title.kind == TitleKind::Film {
                film_share
            } else {
                1.0 - film_share
            };
            let mut s = fit.total + 0.2 * (share - 0.5) - repeat(shown, &c.title.id);
            // ...and, for films, a running time close to the usual one.
            if let (TitleKind::Film, Some(rt), Some(typ)) = (c.title.kind, c.title.runtime, typical)
            {
                let off = (f64::from(rt) - f64::from(typ)).abs() / f64::from(typ.max(1));
                s += 0.15 * (0.5 - off.min(1.0));
            }
            Some((
                i,
                Pick {
                    id: c.title.id.clone(),
                    score: s + rating_prior(c.rating),
                    reason: fit.reason,
                },
            ))
        })
        .collect();
    sort_picks(&mut pool);
    let picks = diversify(pool, cands, ROW_SIZE);
    (picks.len() >= MIN_ROW).then_some(DaypartRow {
        daypart: part,
        picks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Person;
    use lumara_core::model::{ItemKind, UserState};

    #[test]
    fn score_reasons_skip_decades() {
        let mut p = Profile::default();
        watch(&mut p, &film("w", &["Drama"]), EventKind::Finished, 0, 20);
        let aff = Affinity::of(&p, 0);
        let only_decade = Title::from_item(&film("x", &["Comedy"]));
        let fit = only_decade.map(|t| score(&aff, &t));
        assert!(fit.as_ref().is_some_and(|f| f.total > 0.0 && f.core == 0.0));
        assert_eq!(fit.and_then(|f| f.reason), None);
    }

    /// A library item with genres.
    fn item(id: &str, kind: ItemKind, genres: &[&str]) -> MediaItem {
        MediaItem {
            id: id.into(),
            kind,
            title: id.to_uppercase(),
            year: Some(2015),
            overview: None,
            tagline: None,
            official_rating: None,
            community_rating: None,
            critic_rating: None,
            runtime_minutes: Some(100),
            genres: genres.iter().map(|g| g.to_string()).collect(),
            primary: None,
            backdrop: None,
            logo: None,
            thumb: None,
            series_primary: None,
            episode: None,
            user: UserState::default(),
            people: Vec::new(),
            child_count: None,
            streams: Vec::new(),
            width: None,
            height: None,
            external: Default::default(),
            premiere: None,
            studios: Vec::new(),
            tags: Vec::new(),
            file_size: None,
            can_delete: false,
            end_date: None,
            places: Vec::new(),
            music: None,
            chapters: Vec::new(),
            versions: Vec::new(),
        }
    }

    fn film(id: &str, genres: &[&str]) -> MediaItem {
        item(id, ItemKind::Movie, genres)
    }

    fn watch(p: &mut Profile, it: &MediaItem, kind: EventKind, at: i64, hour: u8) {
        if let Some(t) = Title::from_item(it) {
            p.record(t, kind, at, hour);
        }
    }

    /// A drama lover who gave up on a horror film.
    fn drama_profile() -> Profile {
        let mut p = Profile::default();
        watch(
            &mut p,
            &film("w1", &["Drama"]),
            EventKind::Finished,
            100,
            20,
        );
        watch(
            &mut p,
            &film("w2", &["Drama", "Romance"]),
            EventKind::Finished,
            200,
            20,
        );
        watch(
            &mut p,
            &film("w3", &["Horror"]),
            EventKind::Abandoned,
            300,
            20,
        );
        p
    }

    fn ids(picks: &[Pick]) -> Vec<&str> {
        picks.iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn cold_start_shows_nothing() {
        let pool = vec![film("a", &["Drama"]), film("b", &["Comedy"])];
        let r = rows(&Profile::default(), &pool, 0, 20);
        assert_eq!(r, Rows::default());
        // One liked title isn't enough for "Recommended for you".
        let mut p = Profile::default();
        watch(&mut p, &film("w", &["Drama"]), EventKind::Finished, 0, 20);
        assert!(rows(&p, &pool, 0, 20).for_you.is_empty());
    }

    #[test]
    fn for_you_prefers_liked_genres_and_drops_disliked() {
        let pool = vec![
            film("comedy", &["Comedy"]),
            film("horror", &["Horror"]),
            film("drama", &["Drama"]),
            film("romdrama", &["Drama", "Romance"]),
        ];
        let r = rows(&drama_profile(), &pool, 400, 20);
        let got = ids(&r.for_you);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.contains(&"drama") && got.contains(&"romdrama"));
        assert!(!got.contains(&"horror"), "disliked genre");
        assert!(!got.contains(&"comedy"), "only the decade matches");
        assert_eq!(
            r.for_you[0].reason.as_ref().map(|x| x.facet),
            Some(Facet::Genre)
        );
    }

    #[test]
    fn known_watched_and_in_progress_titles_are_left_out() {
        let mut watched = film("watched", &["Drama"]);
        watched.user.played = true;
        let mut started = film("started", &["Drama"]);
        started.user.progress_percent = Some(30.0);
        let pool = vec![
            film("w1", &["Drama"]), // already in the profile
            watched,
            started,
            film("fresh", &["Drama"]),
            item("ep", ItemKind::Episode, &["Drama"]),
            film("fresh", &["Drama"]), // duplicate id
        ];
        let r = rows(&drama_profile(), &pool, 400, 20);
        assert_eq!(ids(&r.for_you), vec!["fresh"]);
    }

    #[test]
    fn candidates_can_arrive_in_parts() {
        let p = drama_profile();
        let films: Vec<MediaItem> = (0..40)
            .map(|i| film(&format!("f{i}"), &[["Drama", "Horror"][i % 2]]))
            .collect();
        let mut c = Candidates::default();
        // The second page repeats part of the first, as paging can.
        c.add(&films[..25]);
        c.add(&films[20..]);
        let mut b = RowsBuilder::new(p.clone(), Rc::new(c), 1000, 20);
        while b.step() {}
        assert_eq!(b.finish(), rows(&p, &films, 1000, 20));
    }

    #[test]
    fn titles_watched_after_the_candidates_arrived_are_left_out() {
        let mut p = drama_profile();
        let films = [film("a", &["Drama"]), film("b", &["Drama"])];
        let mut c = Candidates::default();
        c.add(&films);
        watch(&mut p, &films[0], EventKind::Finished, 500, 20);
        let mut b = RowsBuilder::new(p, Rc::new(c), 1000, 20);
        while b.step() {}
        let ids: Vec<_> = b.finish().for_you.into_iter().map(|x| x.id).collect();
        assert_eq!(ids, ["b"]);
    }

    /// The simple form of [`diversify`], which compares everything each round.
    fn diversify_simply(mut pool: Vec<(usize, Pick)>, cands: &[Candidate], n: usize) -> Vec<Pick> {
        let mut out: Vec<(usize, Pick)> = Vec::new();
        while out.len() < n && !pool.is_empty() {
            let mut best = (0, f64::NEG_INFINITY);
            for (i, (c, p)) in pool.iter().enumerate() {
                let overlap = out
                    .iter()
                    .map(|(o, _)| genre_overlap(&cands[*c].features, &cands[*o].features))
                    .fold(0.0, f64::max);
                let v = p.score - DIVERSITY * overlap;
                if v > best.1 {
                    best = (i, v);
                }
            }
            out.push(pool.remove(best.0));
        }
        out.into_iter().map(|(_, p)| p).collect()
    }

    #[test]
    fn the_quick_reordering_gives_the_same_row() {
        const GENRES: [&str; 6] = ["Drama", "Crime", "Comedy", "Horror", "Family", "Western"];
        let cands: Vec<Candidate> = (0..90usize)
            .map(|i| {
                let genres = [GENRES[i % 6], GENRES[(i / 6) % 6], GENRES[(i * 7 / 5) % 6]];
                let title = crate::profile::tests::title(
                    &format!("t{i}"),
                    TitleKind::Film,
                    &genres[..1 + i % 3],
                );
                Candidate {
                    features: features(&title),
                    title,
                    rating: None,
                }
            })
            .collect();
        // Close scores leave nothing out; far apart ones drop most titles early.
        let pool = |spread: f64| -> Vec<(usize, Pick)> {
            (0..cands.len())
                .map(|i| {
                    let pick = Pick {
                        id: cands[i].title.id.clone(),
                        score: spread * ((i * 37) % 23) as f64 / 23.0,
                        reason: None,
                    };
                    (i, pick)
                })
                .collect()
        };
        for spread in [0.0, 0.3, 1.0, 2.5, 8.0] {
            for n in [0, 1, 5, ROW_SIZE, 89, 200] {
                assert_eq!(
                    diversify(pool(spread), &cands, n),
                    diversify_simply(pool(spread), &cands, n),
                    "spread {spread}, {n} titles"
                );
            }
        }
        let mut far = pool(8.0);
        drop_hopeless(&mut far, 5);
        assert!(far.len() < 20, "{} left", far.len());
    }

    #[test]
    fn people_and_tags_count() {
        let mut p = Profile::default();
        let mut liked = film("w1", &["Thriller"]);
        liked.people = vec![lumara_core::model::Credit {
            id: "dir".into(),
            name: "A Director".into(),
            role: None,
            image: None,
            guest: false,
        }];
        liked.tags = vec!["heist".into()];
        watch(&mut p, &liked, EventKind::Finished, 0, 20);
        watch(
            &mut p,
            &film("w2", &["Thriller"]),
            EventKind::Finished,
            0,
            20,
        );
        let mut same_director = film("a", &["Thriller"]);
        same_director.people = liked.people.clone();
        let mut heist = film("b", &["Thriller"]);
        heist.tags = vec!["Heist".into()];
        let plain = film("c", &["Thriller"]);
        let r = rows(&p, &[plain, heist, same_director], 0, 20);
        let got = ids(&r.for_you);
        assert_eq!(got.last(), Some(&"c"), "{got:?}");
        assert!(got[..2].contains(&"a") && got[..2].contains(&"b"));
    }

    #[test]
    fn diversify_mixes_genres() {
        let mut p = Profile::default();
        for i in 0..3 {
            watch(
                &mut p,
                &film(&format!("d{i}"), &["Drama"]),
                EventKind::Finished,
                0,
                20,
            );
        }
        for i in 0..2 {
            watch(
                &mut p,
                &film(&format!("c{i}"), &["Comedy"]),
                EventKind::Finished,
                0,
                20,
            );
        }
        let mut pool: Vec<MediaItem> = (0..5)
            .map(|i| film(&format!("drama{i}"), &["Drama"]))
            .collect();
        pool.push(film("comedy", &["Comedy"]));
        let r = rows(&p, &pool, 0, 20);
        let got = ids(&r.for_you);
        // Pure ranking would put the comedy last; diversity lifts it.
        let pos = got.iter().position(|x| *x == "comedy");
        assert_eq!(pos, Some(1), "{got:?}");
    }

    #[test]
    fn because_you_watched_uses_the_latest_good_title() {
        let mut p = drama_profile();
        let mut space = film("space", &["Sci-Fi", "Adventure"]);
        space.studios = vec!["Big Studio".into()];
        watch(&mut p, &space, EventKind::Finished, 500, 20);
        // A later poor rating doesn't make a seed.
        watch(
            &mut p,
            &film("meh", &["Western"]),
            EventKind::Rated { score: 3 },
            600,
            20,
        );
        let mut pool: Vec<MediaItem> = (0..5)
            .map(|i| {
                let mut f = film(&format!("scifi{i}"), &["Sci-Fi"]);
                f.studios = vec!["Big Studio".into()];
                f
            })
            .collect();
        pool.push(film("western", &["Western"]));
        let r = rows(&p, &pool, 700, 20);
        let b = r.because.as_ref();
        assert_eq!(b.map(|b| b.seed_id.as_str()), Some("space"));
        assert_eq!(b.map(|b| b.seed_name.as_str()), Some("SPACE"));
        let got = b.map(|b| ids(&b.picks)).unwrap_or_default();
        assert_eq!(got.len(), 5);
        assert!(!got.contains(&"western"));
    }

    #[test]
    fn because_row_needs_enough_matches() {
        let mut p = drama_profile();
        watch(
            &mut p,
            &film("space", &["Sci-Fi"]),
            EventKind::Finished,
            500,
            20,
        );
        let pool = vec![film("scifi", &["Sci-Fi"]), film("drama", &["Drama"])];
        assert!(rows(&p, &pool, 600, 20).because.is_none());
    }

    #[test]
    fn because_row_falls_back_to_an_earlier_title() {
        // The newest seed (sci-fi) has one match; the drama before it has five.
        let mut p = drama_profile();
        watch(
            &mut p,
            &film("space", &["Sci-Fi"]),
            EventKind::Favorited,
            500,
            20,
        );
        let mut pool: Vec<MediaItem> = (0..5)
            .map(|i| film(&format!("drama{i}"), &["Drama", "Romance"]))
            .collect();
        pool.push(film("scifi", &["Sci-Fi"]));
        let b = rows(&p, &pool, 600, 20).because;
        assert_eq!(b.as_ref().map(|b| b.seed_id.as_str()), Some("w2"));
        assert_eq!(b.map(|b| b.picks.len()), Some(5));
    }

    #[test]
    fn rows_dont_repeat_the_first_row_head() {
        let p = {
            let mut p = drama_profile();
            watch(
                &mut p,
                &film("seed", &["Drama"]),
                EventKind::Finished,
                500,
                20,
            );
            p
        };
        let pool: Vec<MediaItem> = (0..30)
            .map(|i| film(&format!("d{i:02}"), &["Drama"]))
            .collect();
        let r = rows(&p, &pool, 600, 20);
        let head: BTreeSet<&str> = ids(&r.for_you).into_iter().take(DEDUP_HEAD).collect();
        let because = r
            .because
            .as_ref()
            .map(|b| ids(&b.picks))
            .unwrap_or_default();
        assert!(!because.is_empty());
        assert!(because.iter().all(|id| !head.contains(id)));
    }

    #[test]
    fn daypart_row_reflects_the_time_of_day() {
        let mut p = Profile::default();
        // Mornings: cartoons. Evenings: thrillers.
        for i in 0..3 {
            let mut a = item(&format!("am{i}"), ItemKind::Series, &["Animation"]);
            a.runtime_minutes = Some(22);
            watch(&mut p, &a, EventKind::Finished, 0, 8);
            watch(
                &mut p,
                &film(&format!("pm{i}"), &["Thriller"]),
                EventKind::Finished,
                0,
                20,
            );
        }
        let mut pool: Vec<MediaItem> = (0..5)
            .map(|i| item(&format!("cartoon{i}"), ItemKind::Series, &["Animation"]))
            .collect();
        pool.extend((0..5).map(|i| film(&format!("thriller{i}"), &["Thriller"])));
        let morning = rows(&p, &pool, 0, 9).daypart;
        assert_eq!(morning.as_ref().map(|d| d.daypart), Some(Daypart::Morning));
        let got = morning.map(|d| {
            ids(&d.picks)
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        });
        let got = got.unwrap_or_default();
        assert!(
            !got.is_empty() && got.iter().all(|id| id.starts_with("cartoon")),
            "{got:?}"
        );
        // Evenings: thrillers only.
        let evening = rows(&p, &pool, 0, 19).daypart;
        let got = evening.map(|d| {
            ids(&d.picks)
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        });
        let got = got.unwrap_or_default();
        assert!(
            !got.is_empty() && got.iter().all(|id| id.starts_with("thriller")),
            "{got:?}"
        );
    }

    #[test]
    fn daypart_row_hidden_when_all_viewing_is_now() {
        let mut p = Profile::default();
        for i in 0..5 {
            watch(
                &mut p,
                &film(&format!("pm{i}"), &["Thriller"]),
                EventKind::Finished,
                0,
                20,
            );
        }
        let pool: Vec<MediaItem> = (0..30)
            .map(|i| film(&format!("t{i}"), &["Thriller"]))
            .collect();
        assert!(rows(&p, &pool, 0, 20).daypart.is_none());
    }

    #[test]
    fn dayparts_cover_every_hour() {
        assert_eq!(Daypart::from_hour(4), Daypart::LateNight);
        assert_eq!(Daypart::from_hour(5), Daypart::Morning);
        assert_eq!(Daypart::from_hour(12), Daypart::Afternoon);
        assert_eq!(Daypart::from_hour(17), Daypart::Evening);
        assert_eq!(Daypart::from_hour(22), Daypart::LateNight);
        assert_eq!(Daypart::from_hour(23).id(), "late_night");
    }

    #[test]
    fn similarity_bounds() {
        let a = Title::from_item(&film("a", &["Drama", "War"]));
        let b = Title::from_item(&film("b", &["Drama", "War"]));
        let c = Title::from_item(&film("c", &["Comedy"]));
        if let (Some(a), Some(b), Some(c)) = (a, b, c) {
            let same = similarity(&a, &b);
            assert!(same > 0.9 && same <= 1.0 + 1e-9, "{same}");
            assert_eq!(similarity(&a, &c), 0.0, "only the decade in common");
            let mut bare = a.clone();
            bare.genres.clear();
            bare.year = None;
            bare.people = vec![Person {
                id: "x".into(),
                name: "X".into(),
            }];
            assert_eq!(similarity(&bare, &b), 0.0);
        }
    }

    #[test]
    fn rating_prior_is_small_and_ordered() {
        assert!(rating_prior(Some(9.0)) > rating_prior(Some(6.0)));
        assert!(rating_prior(Some(10.0)) <= 0.05);
        assert!(rating_prior(Some(0.0)) >= -0.05);
        assert_eq!(rating_prior(None), 0.0);
    }
}
