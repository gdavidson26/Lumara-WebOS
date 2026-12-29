//! What the player does when a TV hides Lumara and shows it again.
//!
//! The TV takes the video decoder back, so the player lets go of the video and
//! remembers where it was. On return the film is there again, paused at the same
//! spot: whoever comes back may not be the one who left.
//!
//! What the server hears matters most, because the app can be stopped for good
//! at any moment after this and the resume point must already be right:
//!
//! - Playing the original file: a paused progress report. The session stays
//!   open, so coming back doesn't count as watching the title again. If nobody
//!   comes back, the server closes it by itself after a few minutes, at the
//!   position it was told.
//! - A stream the server is making (repackaged, converted or live): a stop,
//!   which ends the work on the server. Coming back asks for a new stream.

use lumara_playback::Rung;

/// How to let go of the video, and how to get it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pause {
    /// Keep the server's session and load the same file again on return.
    Keep,
    /// End the session (and the server's work) and ask again on return.
    End,
}

/// Decides between the two for the stream that's loaded.
pub fn pause_for(rung: Rung, live: bool) -> Pause {
    if rung == Rung::DirectPlay && !live {
        Pause::Keep
    } else {
        Pause::End
    }
}

/// Where to continue: where the picture was, or where it was going to begin
/// when it hadn't started (the element still says 0:00 then, which would wipe
/// the resume point). Live TV always continues live.
pub fn continue_at(started: bool, position: f64, begin: f64, live: bool) -> f64 {
    if live {
        0.0
    } else if started {
        position
    } else {
        begin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_original_file_keeps_its_session() {
        assert_eq!(pause_for(Rung::DirectPlay, false), Pause::Keep);
        assert_eq!(pause_for(Rung::DirectPlay, true), Pause::End);
        for rung in [
            Rung::DirectStream,
            Rung::AudioConversion,
            Rung::VideoConversion,
        ] {
            assert_eq!(pause_for(rung, false), Pause::End);
        }
    }

    #[test]
    fn the_resume_point_survives_leaving_before_the_first_frame() {
        assert_eq!(continue_at(true, 1407.2, 1380.0, false), 1407.2);
        assert_eq!(continue_at(false, 0.0, 1407.2, false), 1407.2);
        assert_eq!(continue_at(true, 90.0, 0.0, true), 0.0);
    }
}
