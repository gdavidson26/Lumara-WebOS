//! How fast the selection moves while an arrow button is held down
//! (`tv.key_repeat`). The remote decides how often it repeats; this skips some
//! of those presses, or adds one between two.

use std::time::Duration;

/// Slow: the least time between two moves, in milliseconds.
const SLOW_MS: f64 = 220.0;

/// What to do with one arrow press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    /// Too soon after the last one.
    None,
    /// The usual.
    One,
    /// Move, and once more after this long. At most half the time to the next
    /// press, so the selection stops when the button is let go.
    Two(Duration),
}

/// Remembers when the last arrow press counted.
#[derive(Debug, Clone, Copy, Default)]
pub struct Repeat {
    last: f64,
}

impl Repeat {
    /// An arrow press at `now` (milliseconds); `held` says it comes from a
    /// button held down. A fresh press always moves once, whatever the speed.
    pub fn press(&mut self, speed: &str, now: f64, held: bool) -> Moves {
        let gap = now - self.last;
        if held && speed == "slow" && (0.0..SLOW_MS).contains(&gap) {
            return Moves::None;
        }
        self.last = now;
        if held && speed == "fast" && (0.0..500.0).contains(&gap) {
            return Moves::Two(Duration::from_millis((gap / 2.0) as u64));
        }
        Moves::One
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_follows_the_remote() {
        let mut r = Repeat::default();
        for i in 0..5 {
            let now = 1_000.0 + 50.0 * f64::from(i);
            assert_eq!(r.press("standard", now, i > 0), Moves::One);
        }
    }

    #[test]
    fn slow_drops_presses_but_never_a_fresh_one() {
        let mut r = Repeat::default();
        assert_eq!(r.press("slow", 1_000.0, false), Moves::One);
        assert_eq!(r.press("slow", 1_100.0, true), Moves::None);
        assert_eq!(r.press("slow", 1_200.0, true), Moves::None);
        assert_eq!(r.press("slow", 1_230.0, true), Moves::One);
        assert_eq!(r.press("slow", 1_280.0, false), Moves::One);
    }

    #[test]
    fn fast_adds_one_between_two() {
        let mut r = Repeat::default();
        assert_eq!(r.press("fast", 1_000.0, false), Moves::One);
        assert_eq!(
            r.press("fast", 1_100.0, true),
            Moves::Two(Duration::from_millis(50))
        );
        // The first repeat after a long pause has nothing to halve.
        assert_eq!(r.press("fast", 1_700.0, true), Moves::One);
    }
}
