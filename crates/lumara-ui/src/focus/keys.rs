//! Remote-control key mapping.
//!
//! TV remotes don't send the same key events as a keyboard. Each platform has
//! its own codes for Back and the colour keys, and some report
//! `key == "Unidentified"`, so we map from both the DOM `key` string and the
//! legacy numeric `keyCode` into one [`RemoteKey`].
//!
//! Sources:
//! - LG webOS key codes: <https://webostv.developer.lge.com/develop/guides/magic-remote>
//!   (Back = 461; colour keys 403–406)
//! - Samsung Tizen key codes: <https://developer.samsung.com/smarttv/develop/guides/user-interaction/remote-control.html>
//!   (Back = 10009; colour keys 403–406 after `tizen.tvinputdevice.registerKey`)
//!
//! Both use the same codes for the media buttons: Rewind 412, Stop 413,
//! Play 415, Fast forward 417, Pause 19 (Samsung adds 10252 for Play/Pause).

/// A remote/keyboard action Lumara understands, independent of platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteKey {
    /// D-pad up.
    Up,
    /// D-pad down.
    Down,
    /// D-pad left.
    Left,
    /// D-pad right.
    Right,
    /// OK / Enter / centre button.
    Select,
    /// Back (or Escape on a keyboard).
    Back,
    /// Red colour key.
    Red,
    /// Green colour key.
    Green,
    /// Yellow colour key.
    Yellow,
    /// Blue colour key.
    Blue,
    /// One button for both: plays when paused, pauses when playing.
    PlayPause,
    /// A Play button of its own: only ever starts.
    Play,
    /// A Pause button of its own: only ever pauses.
    Pause,
    /// Stop: leaves the film, like Back does.
    Stop,
    /// Rewind.
    Rewind,
    /// Fast forward.
    FastForward,
    /// A function key used only by the maintainer dev panel (F2 on a keyboard).
    DevToggle,
}

/// Maps a DOM `KeyboardEvent.key` string and `keyCode` to a [`RemoteKey`].
///
/// `key` is tried first because it's the modern, layout-aware value; `keyCode`
/// covers TV firmware that reports `Unidentified` for remote-specific buttons.
pub fn map(key: &str, key_code: u32) -> Option<RemoteKey> {
    let by_key = match key {
        "ArrowUp" | "Up" => Some(RemoteKey::Up),
        "ArrowDown" | "Down" => Some(RemoteKey::Down),
        "ArrowLeft" | "Left" => Some(RemoteKey::Left),
        "ArrowRight" | "Right" => Some(RemoteKey::Right),
        "Enter" | "Accept" | " " => Some(RemoteKey::Select),
        "Escape" | "GoBack" | "BrowserBack" | "XF86Back" | "Backspace" => Some(RemoteKey::Back),
        "ColorF0Red" => Some(RemoteKey::Red),
        "ColorF1Green" => Some(RemoteKey::Green),
        "ColorF2Yellow" => Some(RemoteKey::Yellow),
        "ColorF3Blue" => Some(RemoteKey::Blue),
        "MediaPlayPause" => Some(RemoteKey::PlayPause),
        "MediaPlay" => Some(RemoteKey::Play),
        "MediaPause" => Some(RemoteKey::Pause),
        "MediaStop" => Some(RemoteKey::Stop),
        "MediaRewind" => Some(RemoteKey::Rewind),
        "MediaFastForward" => Some(RemoteKey::FastForward),
        "F2" => Some(RemoteKey::DevToggle),
        _ => None,
    };
    by_key.or(match key_code {
        38 => Some(RemoteKey::Up),
        40 => Some(RemoteKey::Down),
        37 => Some(RemoteKey::Left),
        39 => Some(RemoteKey::Right),
        13 => Some(RemoteKey::Select),
        27 | 461 | 10009 => Some(RemoteKey::Back),
        403 => Some(RemoteKey::Red),
        404 => Some(RemoteKey::Green),
        405 => Some(RemoteKey::Yellow),
        406 => Some(RemoteKey::Blue),
        10252 => Some(RemoteKey::PlayPause),
        415 => Some(RemoteKey::Play),
        19 => Some(RemoteKey::Pause),
        413 => Some(RemoteKey::Stop),
        412 => Some(RemoteKey::Rewind),
        417 => Some(RemoteKey::FastForward),
        _ => None,
    })
}

/// Detects the maintainer's dev-panel unlock sequence on a remote with no
/// function keys: Up, Up, Down, Down, Left, Right, Left, Right.
#[derive(Debug, Default, Clone)]
pub struct SequenceDetector {
    progress: usize,
}

const DEV_SEQUENCE: [RemoteKey; 8] = [
    RemoteKey::Up,
    RemoteKey::Up,
    RemoteKey::Down,
    RemoteKey::Down,
    RemoteKey::Left,
    RemoteKey::Right,
    RemoteKey::Left,
    RemoteKey::Right,
];

impl SequenceDetector {
    /// Feeds one key; returns `true` when the full sequence has just completed.
    pub fn feed(&mut self, key: RemoteKey) -> bool {
        if DEV_SEQUENCE.get(self.progress) == Some(&key) {
            self.progress += 1;
        } else {
            // Restart, allowing this key to be the first of a new attempt.
            self.progress = usize::from(key == DEV_SEQUENCE[0]);
        }
        if self.progress == DEV_SEQUENCE.len() {
            self.progress = 0;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_tv_back_keys_by_code() {
        assert_eq!(map("Unidentified", 461), Some(RemoteKey::Back)); // webOS
        assert_eq!(map("Unidentified", 10009), Some(RemoteKey::Back)); // Tizen
        assert_eq!(map("Escape", 0), Some(RemoteKey::Back));
    }

    #[test]
    fn maps_colour_keys() {
        assert_eq!(map("Unidentified", 403), Some(RemoteKey::Red));
        assert_eq!(map("ColorF3Blue", 0), Some(RemoteKey::Blue));
    }

    #[test]
    fn media_buttons_each_have_their_own_job() {
        // Play and Pause were one toggle once: Play then paused a film that
        // was already playing.
        assert_eq!(map("Unidentified", 415), Some(RemoteKey::Play));
        assert_eq!(map("Unidentified", 19), Some(RemoteKey::Pause));
        assert_eq!(map("Unidentified", 10252), Some(RemoteKey::PlayPause));
        assert_eq!(map("Unidentified", 413), Some(RemoteKey::Stop));
        assert_eq!(map("Unidentified", 412), Some(RemoteKey::Rewind));
        assert_eq!(map("Unidentified", 417), Some(RemoteKey::FastForward));
        assert_eq!(map("MediaPlay", 0), Some(RemoteKey::Play));
        assert_eq!(map("MediaPlayPause", 179), Some(RemoteKey::PlayPause));
    }

    #[test]
    fn key_string_wins_over_code() {
        assert_eq!(map("ArrowLeft", 39), Some(RemoteKey::Left));
    }

    #[test]
    fn dev_sequence_detects_once_and_resets() {
        let mut d = SequenceDetector::default();
        let seq = [
            RemoteKey::Up,
            RemoteKey::Up,
            RemoteKey::Down,
            RemoteKey::Down,
            RemoteKey::Left,
            RemoteKey::Right,
            RemoteKey::Left,
        ];
        for k in seq {
            assert!(!d.feed(k));
        }
        assert!(d.feed(RemoteKey::Right));
        assert!(!d.feed(RemoteKey::Right));
    }

    #[test]
    fn dev_sequence_recovers_from_a_stray_up() {
        let mut d = SequenceDetector::default();
        // Up, Up, Up: the third Up restarts as the first of a new attempt
        // (well, as progress 1), so the user can just keep going.
        d.feed(RemoteKey::Up);
        d.feed(RemoteKey::Up);
        d.feed(RemoteKey::Up);
        for k in [
            RemoteKey::Up,
            RemoteKey::Down,
            RemoteKey::Down,
            RemoteKey::Left,
            RemoteKey::Right,
            RemoteKey::Left,
        ] {
            assert!(!d.feed(k));
        }
        assert!(d.feed(RemoteKey::Right));
    }
}
