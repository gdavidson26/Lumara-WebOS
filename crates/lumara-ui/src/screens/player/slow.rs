//! When the connection is too slow for the video.
//!
//! Without this a film on a slow line shows a spinner that never ends. Three
//! steps, each with its own reason:
//!
//! 1. [`Patience`] counts the seconds someone waited, so one long wait and many
//!    short ones both end in a question.
//! 2. [`measure`] times a small download, because waiting has other causes (a
//!    server still starting its conversion, a file this device can't play) that
//!    a lower quality wouldn't cure.
//! 3. [`SlowLine`] says what was found and which quality to offer. The original
//!    stays the default: nothing is lowered until the viewer asks for it.

use std::time::Duration;

use lumara_core::CoreResult;
use lumara_core::server::MediaServer;

/// Seconds of waiting before the line is looked at.
const ENOUGH: f64 = 10.0;
/// And after "Keep waiting": they've been told, so don't ask every moment.
const ENOUGH_AGAIN: f64 = 60.0;
/// After "Lower quality": the server has to start converting first, which takes
/// 7 seconds on a quick PC with LG's test line (512 kbit/s), longer elsewhere.
const ENOUGH_LOWER: f64 = 25.0;
/// What a second of playing takes off again. Someone who jumps around a lot
/// waits a little each time, with minutes of film in between.
const FORGIVES: f64 = 0.1;

/// Counts how long someone has been kept waiting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patience {
    waited: f64,
    enough: f64,
}

impl Patience {
    /// Nobody has waited yet.
    pub fn new() -> Self {
        Self {
            waited: 0.0,
            enough: ENOUGH,
        }
    }

    /// Another second went by. `true` when it's time to look at the line; the
    /// count then starts over.
    pub fn second(&mut self, waiting: bool) -> bool {
        self.waited = if waiting {
            self.waited + 1.0
        } else {
            (self.waited - FORGIVES).max(0.0)
        };
        let worn = self.waited >= self.enough;
        if worn {
            self.waited = 0.0;
        }
        worn
    }

    /// They chose a lower quality, which is on its way.
    pub fn lowered(&mut self) {
        self.waited = 0.0;
        self.enough = ENOUGH_LOWER;
    }

    /// They chose to wait.
    pub fn keep_waiting(&mut self) {
        self.waited = 0.0;
        self.enough = ENOUGH_AGAIN;
    }
}

/// The qualities offered, in bits per second for picture and sound together.
/// The last two are the lowest steps of Jellyfin's own quality menu; below
/// that its encoder has nothing left to make a picture with.
const LEVELS: [u64; 7] = [
    20_000_000, 10_000_000, 6_000_000, 3_000_000, 1_500_000, 720_000, 420_000,
];
/// How much of the line a stream may use: the rest covers what wraps the video
/// and the moments the line is slower.
const SHARE: f64 = 0.75;

/// A connection that can't keep up with what's playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlowLine {
    /// What the line gave, in bits per second.
    pub measured: u64,
    /// What the video needs, when that's known.
    pub needed: Option<u64>,
    /// The quality to offer; `None` when this is the lowest already.
    pub lower: Option<u64>,
}

impl SlowLine {
    /// Compares the two. `None` when the line is fast enough, and the wait has
    /// another cause.
    pub fn found(measured: u64, needed: Option<u64>) -> Option<Self> {
        // Unknown for some live channels: 3 Mbit/s carries an ordinary one.
        if measured >= needed.unwrap_or(3_000_000) {
            return None;
        }
        let below = || {
            LEVELS
                .into_iter()
                .filter(move |l| needed.is_none_or(|n| *l < n))
        };
        let lower = below()
            .find(|l| *l as f64 <= measured as f64 * SHARE)
            .or_else(|| below().next_back());
        Some(Self {
            measured,
            needed,
            lower,
        })
    }
}

/// What the stream takes, in bits per second. `file` is the file's own bitrate,
/// `cap` the viewer's streaming quality setting and `limit` a quality lowered
/// earlier in this player.
pub fn needed(file: Option<u64>, cap: Option<u64>, limit: Option<u64>) -> Option<u64> {
    // Some servers write 0 for "unknown".
    let file = file.filter(|b| *b >= 1_000);
    limit.or(match (file, cap) {
        (Some(f), Some(c)) => Some(f.min(c)),
        (f, _) => f,
    })
}

/// The lower of the viewer's quality setting and `limit`.
pub fn capped(cap: Option<u64>, limit: Option<u64>) -> Option<u64> {
    match (cap, limit) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Test downloads, smallest first: a slow line needs only the first, and on a
/// quick one the time to say hello would count for more than the bytes.
const SIZES: [u32; 3] = [64 * 1024, 1024 * 1024, 4 * 1024 * 1024];
/// A download that took this long says enough.
const TELLING: f64 = 500.0;
/// Longest a test may take. What didn't arrive by then says enough too.
const LONGEST: Duration = Duration::from_secs(8);

/// Times a small download from the server, in bits per second. `None` when the
/// server can't be asked, which says nothing about the line.
///
/// The video that's waiting downloads at the same time and takes its part, so
/// this is what the line has to spare rather than all of it.
pub async fn measure(server: &dyn MediaServer) -> Option<u64> {
    let mut found = None;
    for size in SIZES {
        let from = crate::time::now_ms();
        let answer: Option<CoreResult<()>> =
            crate::time::with_timeout(LONGEST, server.speed_test(size)).await;
        let took = crate::time::now_ms() - from;
        match answer {
            Some(Ok(())) => found = Some(speed(size, took)),
            // Too slow for this much: at best this fast.
            None => return Some(speed(size, LONGEST.as_millis() as f64)),
            Some(Err(_)) => return found,
        }
        if took >= TELLING {
            break;
        }
    }
    found
}

fn speed(bytes: u32, ms: f64) -> u64 {
    (f64::from(bytes) * 8.0 * 1000.0 / ms.max(1.0)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_long_wait_or_many_short_ones_are_enough() {
        let mut p = Patience::new();
        assert_eq!((0..10).position(|_| p.second(true)), Some(9));
        // Four seconds of waiting for every four of film.
        let mut p = Patience::new();
        let asked = (0..40).position(|i| p.second(i % 8 < 4));
        assert!(asked.is_some_and(|at| at < 24), "{asked:?}");
        // A second for each jump, half a minute apart.
        let mut p = Patience::new();
        assert!(!(0..3600).any(|i| p.second(i % 30 == 0)));
    }

    #[test]
    fn keep_waiting_is_respected_for_a_minute() {
        let mut p = Patience::new();
        p.keep_waiting();
        assert_eq!((0..100).position(|_| p.second(true)), Some(59));
        // A lower quality gets time to start.
        p.lowered();
        assert_eq!((0..100).position(|_| p.second(true)), Some(24));
    }

    #[test]
    fn a_quick_line_is_not_to_blame() {
        assert_eq!(SlowLine::found(9_000_000, Some(8_000_000)), None);
        assert_eq!(SlowLine::found(3_000_000, None), None);
    }

    #[test]
    fn the_quality_fits_the_line() {
        let lower = |measured, needed| SlowLine::found(measured, needed).unwrap().lower;
        assert_eq!(lower(30_000_000, Some(60_000_000)), Some(20_000_000));
        assert_eq!(lower(2_100_000, Some(8_000_000)), Some(1_500_000));
        // LG tests at 512 kbit/s: the lowest is the best there is.
        assert_eq!(lower(512_000, Some(8_000_000)), Some(420_000));
        // Always below what doesn't fit, even when the line looks better now.
        assert_eq!(lower(1_400_000, Some(1_500_000)), Some(720_000));
        assert_eq!(lower(300_000, Some(720_000)), Some(420_000));
        assert_eq!(lower(300_000, Some(420_000)), None);
        assert_eq!(lower(1_000_000, None), Some(720_000));
    }

    #[test]
    fn what_a_stream_needs() {
        let mbit = |n: u64| Some(n * 1_000_000);
        assert_eq!(needed(mbit(60), None, None), mbit(60));
        assert_eq!(needed(mbit(60), mbit(20), None), mbit(20));
        assert_eq!(needed(mbit(60), mbit(20), mbit(3)), mbit(3));
        assert_eq!(needed(Some(0), mbit(20), None), None);
        assert_eq!(capped(mbit(20), mbit(3)), mbit(3));
        assert_eq!(capped(None, mbit(3)), mbit(3));
        assert_eq!(capped(mbit(20), None), mbit(20));
    }

    #[test]
    fn bytes_become_bits_per_second() {
        assert_eq!(speed(64 * 1024, 1024.0), 512_000);
    }
}
