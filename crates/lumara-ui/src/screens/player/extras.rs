//! Player extras from Phase 8 part 1c, kept apart from the (large) player
//! screen so each rule is small and tested:
//!
//! - **Percentage seek:** Shift+1 to Shift+9 jump to 10 % to 90 %
//!   (user decision 2026-11-12: plain 0 and 9 stay volume). Matched by the
//!   physical key (`Digit1`), because Shift+1 types "!" on a US keyboard and
//!   other characters elsewhere.
//! - **Frame step:** `,` and `.` (rebindable) pause and move one frame, using
//!   the video stream's frame rate when the server reports it.
//! - **Hold for 2x:** holding Right (keyboard or remote, controls hidden) or
//!   pressing and holding the picture (touch and mouse) plays at double speed
//!   until released. A short press still does what it did before.
//! - Picture-in-picture is a platform call (`Video::toggle_pip`) behind its
//!   own shortcut and button; nothing here.

use lumara_core::Platform;

/// How long a press must last before it counts as a hold.
pub const HOLD_MS: f64 = 450.0;

/// Speed while held.
pub const HOLD_RATE: f64 = 2.0;

/// Frame length when the stream doesn't say (film is 24 frames a second).
const FALLBACK_FPS: f64 = 24.0;

/// Where Shift+digit jumps to, for a title `duration` seconds long:
/// `Digit1` .. `Digit9` with Shift held -> 10 % .. 90 %. `None` for any
/// other key, without Shift, or without a known length.
pub fn percent_target(code: &str, shift: bool, duration: f64) -> Option<f64> {
    if !shift || !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let digit = code.strip_prefix("Digit")?.parse::<u8>().ok()?;
    (1..=9)
        .contains(&digit)
        .then(|| duration * f64::from(digit) / 10.0)
}

/// One frame, in seconds, at `fps` (24 when unknown or implausible).
pub fn frame_seconds(fps: Option<f64>) -> f64 {
    let fps = fps
        .filter(|f| (5.0..=240.0).contains(f))
        .unwrap_or(FALLBACK_FPS);
    1.0 / fps
}

/// Where a frame step lands: one frame from `now`, kept inside the title.
pub fn frame_step(now: f64, forward: bool, fps: Option<f64>, duration: f64) -> f64 {
    let step = frame_seconds(fps);
    let next = if forward { now + step } else { now - step };
    next.clamp(0.0, duration.max(0.0))
}

/// Whether this device plays at speeds other than normal. LG says its player
/// doesn't, so nothing there offers it:
/// <https://webostv.developer.lge.com/develop/specifications/streaming-protocol-drm>
pub fn has_speeds(platform: Platform) -> bool {
    platform != Platform::WebOs
}

/// What a held key or press should do now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoldEvent {
    /// Nothing yet (or already speeding).
    Wait,
    /// The press became a hold: switch to [`HOLD_RATE`].
    Start,
    /// Released after a hold: go back to this speed.
    Restore(f64),
    /// Released before it became a hold: treat it as a normal press.
    Tap,
}

/// Tells a tap from a hold. Times are milliseconds from any clock.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hold {
    /// When the press started, while it lasts.
    since: Option<f64>,
    /// Speed before the hold started, while holding.
    before: Option<f64>,
}

impl Hold {
    /// A press or key repeat at `now` while playing at `rate`. Key repeats
    /// call this again; only the first call starts the clock.
    pub fn press(&mut self, now: f64, rate: f64) -> HoldEvent {
        let since = *self.since.get_or_insert(now);
        if self.before.is_none() && now - since >= HOLD_MS {
            self.before = Some(rate);
            return HoldEvent::Start;
        }
        HoldEvent::Wait
    }

    /// The pressed time passed without a release (pointer presses don't
    /// repeat, so a timer calls this). Same as a repeat at `now`.
    pub fn tick(&mut self, now: f64, rate: f64) -> HoldEvent {
        if self.since.is_some() {
            self.press(now, rate)
        } else {
            HoldEvent::Wait
        }
    }

    /// The key or pointer was released.
    pub fn release(&mut self) -> HoldEvent {
        let was = std::mem::take(self);
        match (was.since, was.before) {
            (_, Some(rate)) => HoldEvent::Restore(rate),
            (Some(_), None) => HoldEvent::Tap,
            (None, None) => HoldEvent::Wait,
        }
    }

    /// A hold is speeding playback up right now.
    pub fn active(&self) -> bool {
        self.before.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lg_tvs_only_play_at_normal_speed() {
        assert!(!has_speeds(Platform::WebOs));
        assert!(has_speeds(Platform::Desktop) && has_speeds(Platform::AndroidMobile));
    }

    #[test]
    fn shift_digits_jump_by_tenths() {
        assert_eq!(percent_target("Digit1", true, 600.0), Some(60.0));
        assert_eq!(percent_target("Digit9", true, 600.0), Some(540.0));
        // 0 isn't a percentage key, plain digits are volume, others ignored.
        assert_eq!(percent_target("Digit0", true, 600.0), None);
        assert_eq!(percent_target("Digit5", false, 600.0), None);
        assert_eq!(percent_target("KeyA", true, 600.0), None);
        assert_eq!(percent_target("Digit5", true, f64::NAN), None);
        assert_eq!(percent_target("Digit5", true, 0.0), None);
    }

    #[test]
    fn frames_use_the_stream_rate() {
        assert!((frame_seconds(Some(25.0)) - 0.04).abs() < 1e-9);
        assert!((frame_seconds(None) - 1.0 / 24.0).abs() < 1e-9);
        assert!((frame_seconds(Some(0.0)) - 1.0 / 24.0).abs() < 1e-9);
        assert!((frame_step(10.0, true, Some(50.0), 100.0) - 10.02).abs() < 1e-9);
        assert_eq!(frame_step(0.0, false, Some(25.0), 100.0), 0.0);
        assert_eq!(frame_step(100.0, true, Some(25.0), 100.0), 100.0);
    }

    #[test]
    fn a_short_press_is_a_tap() {
        let mut h = Hold::default();
        assert_eq!(h.press(0.0, 1.0), HoldEvent::Wait);
        assert_eq!(h.press(200.0, 1.0), HoldEvent::Wait);
        assert_eq!(h.release(), HoldEvent::Tap);
        assert_eq!(h.release(), HoldEvent::Wait);
    }

    #[test]
    fn a_long_press_speeds_up_then_restores() {
        let mut h = Hold::default();
        h.press(1000.0, 1.25);
        assert_eq!(h.press(1000.0 + HOLD_MS, 1.25), HoldEvent::Start);
        assert!(h.active());
        // Further repeats don't start it again.
        assert_eq!(h.press(2000.0, HOLD_RATE), HoldEvent::Wait);
        assert_eq!(h.release(), HoldEvent::Restore(1.25));
        assert!(!h.active());
        // A timer tick without a press does nothing.
        assert_eq!(h.tick(5000.0, 1.0), HoldEvent::Wait);
    }
}
