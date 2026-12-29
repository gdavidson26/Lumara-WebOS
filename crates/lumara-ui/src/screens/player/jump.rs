//! Jumping back and forward while watching.
//!
//! One press jumps at once. Presses that follow quickly, and a button held
//! down, are added up first and jump together: on a stream the server
//! converts, every jump starts the conversion over, so ten in a row used to
//! mean ten restarts and a long wait. The time and the preview picture move
//! with every press, so it's clear where the jump will land.

/// Presses closer together than this (milliseconds) belong to one jump. Longer
/// than the pause a remote makes before it starts repeating (about 500 ms).
const TOGETHER_MS: f64 = 700.0;

/// Presses closer than this come from a button held down, not from a thumb.
const HELD_MS: f64 = 220.0;

/// How long after the last press the jump happens.
pub const SETTLE_MS: u64 = 350;

/// The presses of one jump.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Run {
    last: f64,
    held: u32,
    /// Counts every press, so a waiting jump can tell whether another came.
    pub presses: u64,
}

impl Run {
    /// A press at `now`. Returns whether it joins the presses before it, and
    /// how many steps it's worth.
    pub fn press(&mut self, now: f64) -> (bool, f64) {
        let gap = now - self.last;
        self.last = now;
        self.presses += 1;
        self.held = if (0.0..HELD_MS).contains(&gap) {
            self.held + 1
        } else {
            0
        };
        // Held for a second or so it gets faster, or crossing a film at ten
        // seconds a step would take minutes.
        let steps = match self.held {
            0..=9 => 1.0,
            10..=24 => 2.0,
            _ => 4.0,
        };
        ((0.0..TOGETHER_MS).contains(&gap), steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_presses_jump_at_once() {
        let mut r = Run::default();
        assert_eq!(r.press(10_000.0), (false, 1.0));
        assert_eq!(r.press(12_000.0), (false, 1.0));
    }

    #[test]
    fn quick_presses_are_added_up_without_getting_bigger() {
        let mut r = Run::default();
        r.press(10_000.0);
        for i in 1..30 {
            assert_eq!(r.press(10_000.0 + 300.0 * f64::from(i)), (true, 1.0));
        }
    }

    #[test]
    fn holding_gets_faster_and_letting_go_starts_over() {
        let mut r = Run::default();
        let mut now = 10_000.0;
        r.press(now);
        let mut steps = Vec::new();
        now += 500.0;
        for _ in 0..40 {
            steps.push(r.press(now).1);
            now += 100.0;
        }
        assert_eq!(steps[0], 1.0);
        assert_eq!(steps[12], 2.0);
        assert_eq!(steps[39], 4.0);
        assert_eq!(r.press(now + 1000.0), (false, 1.0));
    }

    #[test]
    fn a_clock_set_back_doesnt_stick() {
        let mut r = Run::default();
        r.press(10_000.0);
        assert_eq!(r.press(5_000.0), (false, 1.0));
    }
}
