//! Keeping the scrub bar and the buttons under it apart.
//!
//! They're one press from each other, and Left and Right mean different things
//! on them: move along the buttons, or jump through the film. A thumb on a
//! remote's ring often slips, pressing Up or Down in the middle of a run of
//! Rights, or just as one ends. One slip used to be enough to throw the film
//! forward while looking for the subtitles, or to land on a button while
//! looking for a scene. So a press across comes from the thumb only when the
//! last one along is a moment ago, and the other way round.

/// How soon after a press one in the other direction is a slip, in
/// milliseconds. Pressing two directions on purpose takes longer than this.
const SLIP_MS: f64 = 200.0;

/// After the controls went away by themselves, how long a press still means
/// the button that was selected, in milliseconds. It was on its way already.
pub const JUST_HID_MS: f64 = 700.0;

/// When the arrows were last pressed in each direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lanes {
    along: f64,
    across: f64,
}

impl Default for Lanes {
    fn default() -> Self {
        // Long ago: the first press is always meant.
        Self {
            along: f64::NEG_INFINITY,
            across: f64::NEG_INFINITY,
        }
    }
}

impl Lanes {
    /// An arrow press at `now`: `along` a lane (Left, Right) or across to the
    /// next one (Up, Down). Returns whether it was meant.
    ///
    /// `now` is when the button was pressed, not when the app got to it: a TV
    /// that was busy hands over several presses at once.
    pub fn press(&mut self, along: bool, now: f64) -> bool {
        let (same, other) = if along {
            (&mut self.along, self.across)
        } else {
            (&mut self.across, self.along)
        };
        if (0.0..SLIP_MS).contains(&(now - other)) {
            return false;
        }
        *same = now;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_in_a_run_changes_nothing() {
        let mut l = Lanes::default();
        assert!(l.press(true, 1000.0));
        assert!(l.press(true, 1200.0));
        assert!(!l.press(false, 1300.0), "Up in the middle of the run");
        assert!(l.press(true, 1400.0), "and the run goes on");
    }

    #[test]
    fn arriving_on_a_lane_doesnt_start_moving_along_it() {
        let mut l = Lanes::default();
        assert!(l.press(false, 1000.0));
        assert!(!l.press(true, 1100.0));
        assert!(l.press(true, 1260.0));
    }

    #[test]
    fn presses_that_are_meant_always_count() {
        let mut l = Lanes::default();
        for (i, along) in [true, false, false, true, true, false].iter().enumerate() {
            assert!(l.press(*along, 300.0 * i as f64), "press {i}");
        }
    }
}
