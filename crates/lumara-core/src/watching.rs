//! What Jellystat knows, as the Companion plugin passes it on (admins only):
//! numbers next to each session on the Server page
//! (`GET /Lumara/Jellystat/NowPlaying`) and the watch history overview under
//! them (`GET /Lumara/Jellystat/Overview?days=`).
//!
//! The plugin talks to Jellystat with its key; nothing here holds an address,
//! a key or anyone's IP address. `linked` is false on a server where nobody
//! set Jellystat up, and then the UI shows nothing about it.

use serde::Deserialize;

/// Plays and the time spent on them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WatchTotals {
    /// How many plays.
    pub plays: u64,
    /// Seconds watched.
    pub seconds: u64,
}

/// One earlier play.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RecentPlay {
    /// Film or episode title.
    pub name: String,
    /// The show, for episodes.
    pub series_name: Option<String>,
    /// Season number.
    pub season: Option<u32>,
    /// Episode number.
    pub episode: Option<u32>,
    /// Who watched.
    pub user_name: String,
    /// When, ISO 8601 UTC.
    pub date: String,
    /// Seconds watched.
    pub seconds: u64,
}

/// How much the person in a session has watched lately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PersonStats {
    /// The last 24 hours.
    pub day: WatchTotals,
    /// The last 7 days.
    pub week: WatchTotals,
    /// The last 30 days.
    pub month: WatchTotals,
    /// What they watched before this.
    pub last: Option<RecentPlay>,
}

/// How often the film or show in a session was played on this server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TitleStats {
    /// Every play Jellystat has recorded.
    pub all: WatchTotals,
    /// Who has watched it lately, most recent first.
    pub viewers: Vec<String>,
    /// The play before this one.
    pub last: Option<RecentPlay>,
}

/// The numbers for one session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SessionStats {
    /// The session they belong to ([`crate::admin::LiveSession::id`]).
    pub session_id: String,
    /// About the person.
    pub person: Option<PersonStats>,
    /// About the title.
    pub title: Option<TitleStats>,
}

/// Numbers for everything playing right now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NowWatching {
    /// An admin linked Jellystat.
    pub linked: bool,
    /// It answered.
    pub reachable: bool,
    /// One entry per playing session.
    pub sessions: Vec<SessionStats>,
}

/// An entry in a ranking: a title, a person or an app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Ranked {
    /// Item id (empty for people, apps and titles no longer on the server).
    pub id: String,
    /// What it's called.
    pub name: String,
    /// Plays in the period.
    pub plays: u64,
    /// Seconds watched in the period (0 when Jellystat doesn't say).
    pub seconds: u64,
}

/// One day's plays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DayTotal {
    /// `yyyy-mm-dd`.
    pub date: String,
    /// Plays.
    pub plays: u64,
    /// Minutes watched.
    pub minutes: u64,
}

/// How plays reached people's devices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MethodTotals {
    /// Played as is.
    pub direct: u64,
    /// Repackaged, not converted.
    pub remuxed: u64,
    /// Converted by the server.
    pub converted: u64,
}

impl MethodTotals {
    /// Whole percentages (direct, remuxed, converted) that add up to 100, or
    /// `None` without any plays. Rounding leftovers go to the largest rest, and
    /// a method that was used never reads 0% unless it really rounds there.
    pub fn percent(&self) -> Option<[u32; 3]> {
        let parts = [self.direct, self.remuxed, self.converted];
        let total: u64 = parts.iter().sum();
        if total == 0 {
            return None;
        }
        let mut out = parts.map(|p| (p * 100 / total) as u32);
        let mut order = [0, 1, 2];
        order.sort_by_key(|i| std::cmp::Reverse(parts[*i] * 100 % total));
        let missing = 100 - out.iter().sum::<u32>();
        for i in order.into_iter().take(missing as usize) {
            out[i] += 1;
        }
        Some(out)
    }
}

/// The watch history of a period.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WatchOverview {
    /// An admin linked Jellystat.
    pub linked: bool,
    /// It answered.
    pub reachable: bool,
    /// Length of the period.
    pub days: u32,
    /// Every day of it, oldest first.
    pub daily: Vec<DayTotal>,
    /// How plays reached devices.
    pub methods: MethodTotals,
    /// Most played films.
    pub movies: Vec<Ranked>,
    /// Most played shows.
    pub series: Vec<Ranked>,
    /// Most played music.
    pub music: Vec<Ranked>,
    /// Who watched most.
    pub people: Vec<Ranked>,
    /// The apps used most.
    pub apps: Vec<Ranked>,
}

impl WatchOverview {
    /// Plays and time over the whole period.
    pub fn totals(&self) -> WatchTotals {
        self.daily
            .iter()
            .fold(WatchTotals::default(), |sum, d| WatchTotals {
                plays: sum.plays + d.plays,
                seconds: sum.seconds + d.minutes * 60,
            })
    }

    /// Nothing was played in the period.
    pub fn is_quiet(&self) -> bool {
        self.totals().plays == 0 && self.movies.is_empty() && self.series.is_empty()
    }
}

/// `daily` in at most `most` bars: each bar is `(first day, last day, plays,
/// minutes)`. 90 days in 30 bars reads better than 90 slivers, on a phone
/// above all. Days are grouped from the newest back, so the last bar is
/// always complete.
pub fn bars(daily: &[DayTotal], most: usize) -> Vec<(String, String, u64, u64)> {
    let per = daily.len().div_ceil(most.max(1)).max(1);
    let mut out: Vec<(String, String, u64, u64)> = daily
        .rchunks(per)
        .filter_map(|days| {
            Some((
                days.first()?.date.clone(),
                days.last()?.date.clone(),
                days.iter().map(|d| d.plays).sum(),
                days.iter().map(|d| d.minutes).sum(),
            ))
        })
        .collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: u32) -> DayTotal {
        DayTotal {
            date: format!("2026-12-{n:02}"),
            plays: 1,
            minutes: 30,
        }
    }

    #[test]
    fn reads_what_the_plugin_sends() {
        let now: NowWatching = serde_json::from_str(
            r#"{"Linked":true,"Reachable":true,"Sessions":[{"SessionId":"s1",
                "Person":{"Day":{"Plays":2,"Seconds":5400},"Week":{"Plays":9,"Seconds":30000},
                    "Month":{"Plays":31,"Seconds":90000},
                    "Last":{"Name":"Half Loop","SeriesName":"Severance","Season":1,"Episode":2,
                        "UserName":"Sam","Date":"2026-12-30T20:00:00Z","Seconds":3000}},
                "Title":null}]}"#,
        )
        .unwrap();
        let person = now.sessions[0].person.as_ref().unwrap();
        assert_eq!((person.day.plays, person.month.seconds), (2, 90_000));
        assert_eq!(person.last.as_ref().unwrap().episode, Some(2));
        assert!(now.sessions[0].title.is_none());
        // A plugin without Jellystat set up.
        let none: WatchOverview = serde_json::from_str(r#"{"Linked":false}"#).unwrap();
        assert!(!none.linked && none.is_quiet());
    }

    #[test]
    fn percentages_add_up() {
        let m = |direct, remuxed, converted| {
            MethodTotals {
                direct,
                remuxed,
                converted,
            }
            .percent()
        };
        assert_eq!(m(1, 1, 1), Some([34, 33, 33]));
        assert_eq!(m(2, 0, 1), Some([67, 0, 33]));
        assert_eq!(m(0, 0, 0), None);
        for (a, b, c) in [(7, 11, 13), (999, 1, 0), (5, 5, 1)] {
            assert_eq!(m(a, b, c).unwrap().iter().sum::<u32>(), 100);
        }
    }

    #[test]
    fn bars_group_days_from_the_newest() {
        let daily: Vec<DayTotal> = (1..=7).map(day).collect();
        assert_eq!(bars(&daily, 30).len(), 7);
        let grouped = bars(&daily, 4);
        assert_eq!(grouped.len(), 4);
        assert_eq!(
            grouped[0],
            ("2026-12-01".into(), "2026-12-01".into(), 1, 30)
        );
        assert_eq!(
            grouped[3],
            ("2026-12-06".into(), "2026-12-07".into(), 2, 60)
        );
        assert!(bars(&[], 4).is_empty());
    }

    #[test]
    fn totals_add_the_days() {
        let o = WatchOverview {
            daily: vec![day(1), day(2)],
            ..WatchOverview::default()
        };
        assert_eq!(
            o.totals(),
            WatchTotals {
                plays: 2,
                seconds: 3600
            }
        );
        assert!(!o.is_quiet());
    }
}
