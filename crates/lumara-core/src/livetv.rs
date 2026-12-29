//! Live TV: channels, guide programmes and recording schedules, as screens
//! see them. Server adapters fill these from their own APIs (Jellyfin:
//! `/LiveTv/*`).
//!
//! Times are Unix seconds (UTC) so the guide can lay programmes out with
//! plain arithmetic; [`parse_iso_utc`] reads the servers' ISO 8601 times.

use serde::{Deserialize, Serialize};

use crate::model::ImageRef;

/// A TV channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    /// Item id (play it like any other item).
    pub id: String,
    /// Name ("BBC One").
    pub name: String,
    /// Channel number as the tuner lists it ("101", "4.1").
    pub number: Option<String>,
    /// Logo.
    pub logo: Option<ImageRef>,
    /// What's on now, when the guide knows.
    pub now: Option<Program>,
    /// The viewer marked it as a favorite.
    pub favorite: bool,
}

/// What kind of programme, for the guide's colour hints and filters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramKind {
    /// A film.
    Movie,
    /// An episode of a series.
    Series,
    /// News.
    News,
    /// Children's.
    Kids,
    /// Sport.
    Sports,
    /// Anything else.
    #[default]
    Other,
}

/// One programme in the guide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// Programme id (for details and recording).
    pub id: String,
    /// Channel it airs on.
    pub channel_id: String,
    /// Title ("The News at Ten").
    pub title: String,
    /// Episode title, for series.
    pub episode_title: Option<String>,
    /// Summary.
    pub overview: Option<String>,
    /// Start, Unix seconds.
    pub start: i64,
    /// End, Unix seconds.
    pub end: i64,
    /// Still or poster.
    pub image: Option<ImageRef>,
    /// Kind.
    pub kind: ProgramKind,
    /// Season and episode numbers, when the guide gives them.
    pub season_episode: Option<(u32, u32)>,
    /// Part of a series (so a series recording can be offered).
    pub is_series: bool,
    /// A recording is scheduled for this airing.
    pub timer_id: Option<String>,
    /// A series recording covers it.
    pub series_timer_id: Option<String>,
}

impl Program {
    /// On air at `now` (Unix seconds).
    pub fn airing_at(&self, now: i64) -> bool {
        self.start <= now && now < self.end
    }

    /// How far through it `now` is, 0–1.
    pub fn progress(&self, now: i64) -> f64 {
        let len = (self.end - self.start).max(1) as f64;
        ((now - self.start) as f64 / len).clamp(0.0, 1.0)
    }
}

/// A scheduled (or running) recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    /// Timer id (to cancel it).
    pub id: String,
    /// Programme it records.
    pub program_id: Option<String>,
    /// Programme title.
    pub title: String,
    /// Channel name.
    pub channel_name: Option<String>,
    /// Start, Unix seconds.
    pub start: i64,
    /// End, Unix seconds.
    pub end: i64,
    /// Recording right now.
    pub in_progress: bool,
    /// Created by a series recording (cancelling it skips just this one).
    pub series_timer_id: Option<String>,
}

/// Reads an ISO 8601 UTC time ("2026-10-18T20:00:00.0000000Z", with or
/// without fraction or `Z`) as Unix seconds. Offsets other than UTC aren't
/// used by Jellyfin's API and aren't accepted.
pub fn parse_iso_utc(s: &str) -> Option<i64> {
    let s = s.trim().trim_end_matches('Z');
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let time = time.split('.').next()?;
    let mut t = time.split(':');
    let (h, min, sec): (i64, i64, i64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next().unwrap_or("0").parse().ok()?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 || sec > 60 {
        return None;
    }
    Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + min * 60 + sec)
}

/// Unix seconds as ISO 8601 UTC ("2026-10-18T20:00:00Z"), for API queries.
pub fn format_iso_utc(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's
/// algorithm, http://howardhinnant.github.io/date_algorithms.html).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The inverse of [`days_from_civil`].
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jellyfin_times() {
        assert_eq!(parse_iso_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso_utc("2026-10-18T20:00:00.0000000Z"),
            Some(1_792_353_600)
        );
        assert_eq!(parse_iso_utc("2000-02-29T12:30:15"), Some(951_827_415));
        assert_eq!(parse_iso_utc("not a date"), None);
        assert_eq!(parse_iso_utc("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn formats_round_trip() {
        for t in [0, 951_827_415, 1_792_353_600, 4_102_444_799] {
            assert_eq!(parse_iso_utc(&format_iso_utc(t)), Some(t));
        }
        assert_eq!(format_iso_utc(1_792_353_600), "2026-10-18T20:00:00Z");
    }

    #[test]
    fn progress_and_airing() {
        let p = Program {
            id: "p".into(),
            channel_id: "c".into(),
            title: "t".into(),
            episode_title: None,
            overview: None,
            start: 100,
            end: 200,
            image: None,
            kind: ProgramKind::Other,
            season_episode: None,
            is_series: false,
            timer_id: None,
            series_timer_id: None,
        };
        assert!(p.airing_at(150) && !p.airing_at(200) && !p.airing_at(99));
        assert_eq!(p.progress(150), 0.5);
        assert_eq!(p.progress(500), 1.0);
    }
}
