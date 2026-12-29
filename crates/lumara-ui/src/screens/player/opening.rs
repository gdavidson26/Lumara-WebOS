//! When a film has really started, so the loading screen can go.
//!
//! LG's player says `canplay` and `playing` 0.7 to 1.5 seconds before the
//! picture moves (traced on webOS 5 and webOS 26, 2026-12-28): it's still
//! jumping to the place to resume at. Taking the loading screen away on those
//! events left a frozen frame with a spinner that came and went. The one sign
//! that holds on every device is the film's own clock starting to run.

/// How far a film that's being opened has come. See the module notes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Opening {
    /// Asked for; the player hasn't said it plays yet.
    #[default]
    Asked,
    /// The player says it plays, and its clock read this many seconds then.
    Says(f64),
    /// Nothing is being opened: the film runs, or it waits for the person.
    Done,
}

impl Opening {
    /// Whether the picture is still kept covered.
    pub fn covers(self) -> bool {
        self != Self::Done
    }

    /// The player says it plays, or it started a jump, with its clock at `at`.
    /// A jump moves the clock without the film running, hence the new mark.
    pub fn says(self, at: f64) -> Self {
        if self.covers() { Self::Says(at) } else { self }
    }

    /// The clock reads `at`. A clock that left its mark means the film runs;
    /// backwards counts too, since a resumed film starts at the last full
    /// picture before the place asked for.
    pub fn clock(self, at: f64) -> Self {
        match self {
            Self::Says(from) if (at - from).abs() > 0.01 => Self::Done,
            other => other,
        }
    }

    /// The film was paused. One that was already said to play is uncovered, so
    /// the person sees where they stopped; a pause before that belongs to the
    /// film that was open before this one.
    pub fn paused(self) -> Self {
        match self {
            Self::Says(_) => Self::Done,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frozen_clock_keeps_the_loading_screen() {
        // The 2020 TV: "playing" twice at the place, then the film runs from
        // the picture 3.4 seconds before it.
        let o = Opening::Asked.clock(6735.0);
        assert!(o.covers(), "nothing said to play yet");
        let o = o.says(6735.0).clock(6735.0).says(6735.0).clock(6735.0);
        assert!(o.covers());
        assert_eq!(o.clock(6731.62), Opening::Done);
    }

    #[test]
    fn a_film_from_the_beginning_shows_once_it_runs() {
        let o = Opening::Asked.says(0.0);
        assert!(o.clock(0.0).covers());
        assert!(!o.clock(0.2).covers());
    }

    #[test]
    fn a_jump_while_opening_is_not_the_film_running() {
        // Automatic intro skipping right at the start.
        let o = Opening::Asked.says(0.0).says(92.0);
        assert!(o.clock(92.0).covers());
        assert!(!o.clock(92.3).covers());
    }

    #[test]
    fn pausing_uncovers_only_the_film_being_opened() {
        assert_eq!(Opening::Asked.paused(), Opening::Asked);
        assert_eq!(Opening::Says(5.0).paused(), Opening::Done);
    }

    #[test]
    fn a_running_film_never_goes_back_under_the_cover() {
        let o = Opening::Done.says(10.0).clock(10.0).paused();
        assert!(!o.covers());
    }
}
