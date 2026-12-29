//! What carries over from one title to the next in the player.
//!
//! Every episode opens a fresh player, so anything that has to outlast one
//! lives here, in an app-wide context: the sleep timer, how many episodes have
//! played with nobody touching the remote ("Still watching?"), and the
//! languages someone picked by hand while watching a show. All of it is gone
//! when Lumara closes; nothing is stored or sent anywhere.

use std::collections::HashMap;

use dioxus::prelude::*;
use lumara_core::model::MediaItem;
use lumara_core::playback::MediaStream;
use lumara_playback::{Languages, SubtitleMode, choice};

use crate::state::AppState;

/// Lengths offered for the sleep timer, in minutes.
pub const SLEEP_MINUTES: [u32; 5] = [15, 30, 45, 60, 90];

/// A timer that ran out this long ago belongs to an evening that's over: it
/// must not pause what's started now. Shorter gaps happen between episodes.
const STALE_MS: f64 = 2.0 * 60_000.0;

/// The sleep timer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Sleep {
    /// Not set.
    #[default]
    Off,
    /// Pauses at a moment.
    At {
        /// Clock time in milliseconds.
        ms: f64,
        /// The length that was chosen, to mark it in the menu.
        minutes: u32,
    },
    /// Doesn't start another title after this one.
    EndOfTitle,
}

impl Sleep {
    /// Starts counting `minutes` from `now` (milliseconds).
    pub fn minutes(minutes: u32, now: f64) -> Self {
        Self::At {
            ms: now + f64::from(minutes) * 60_000.0,
            minutes,
        }
    }

    /// Time's up.
    pub fn is_due(self, now: f64) -> bool {
        matches!(self, Self::At { ms, .. } if now >= ms)
    }

    /// Left over from earlier: ran out while nothing was playing.
    pub fn is_stale(self, now: f64) -> bool {
        matches!(self, Self::At { ms, .. } if now >= ms + STALE_MS)
    }

    /// Whole minutes until it pauses, rounded up.
    pub fn minutes_left(self, now: f64) -> Option<u32> {
        match self {
            Self::At { ms, .. } => Some(((ms - now).max(0.0) / 60_000.0).ceil() as u32),
            _ => None,
        }
    }

    /// The next choice when a remote button steps through them: every length,
    /// then the end of this title (`has_end`), then off.
    pub fn next(self, now: f64, has_end: bool) -> Self {
        let longer = match self {
            Self::Off => Some(SLEEP_MINUTES[0]),
            Self::At { minutes, .. } => SLEEP_MINUTES.into_iter().find(|m| *m > minutes),
            Self::EndOfTitle => return Self::Off,
        };
        match longer {
            Some(m) => Self::minutes(m, now),
            None if has_end => Self::EndOfTitle,
            None => Self::Off,
        }
    }
}

/// Whether to ask "Still watching?" instead of starting the next episode:
/// `finished` episodes in a row ended without a button press.
/// `limit` 0 = never ask.
pub fn should_ask(limit: u32, finished: u32) -> bool {
    limit > 0 && finished >= limit
}

/// Languages picked by hand while watching.
#[derive(Debug, Clone, Default, PartialEq)]
struct Pick {
    audio: Option<String>,
    subtitle: Option<(SubtitleMode, Option<String>)>,
}

impl Pick {
    /// The viewer's settings with this pick on top.
    fn over(&self, mut settings: Languages) -> Languages {
        if self.audio.is_some() {
            settings.audio.clone_from(&self.audio);
        }
        if let Some((mode, language)) = &self.subtitle {
            settings.mode = *mode;
            settings.subtitle.clone_from(language);
        }
        settings
    }
}

/// What a pick counts for: the whole show, or this film.
fn title_key(item: &MediaItem) -> String {
    item.episode
        .as_ref()
        .map_or_else(|| item.id.clone(), |e| e.series_id.clone())
}

/// The app-wide state (see the module's header).
#[derive(Clone, Copy, PartialEq)]
pub struct Viewing {
    /// The sleep timer.
    pub sleep: Signal<Sleep>,
    finished: Signal<u32>,
    picks: Signal<HashMap<String, Pick>>,
    /// Playback numbers stay on the picture, until the app is closed.
    pub stats: Signal<bool>,
}

impl Viewing {
    /// Creates it. Called once by the root component.
    pub fn init() -> Self {
        Self {
            sleep: Signal::new(Sleep::Off),
            finished: Signal::new(0),
            picks: Signal::new(HashMap::new()),
            stats: Signal::new(false),
        }
    }

    /// Somebody is there: they pressed a button or moved the pointer.
    pub fn attended(mut self) {
        if *self.finished.peek() > 0 {
            self.finished.set(0);
        }
    }

    /// An episode ended by itself. Returns how many have in a row.
    pub fn finished_one(mut self) -> u32 {
        let n = *self.finished.peek() + 1;
        self.finished.set(n);
        n
    }

    /// The viewer chose this sound track.
    pub fn picked_audio(mut self, item: &MediaItem, stream: &MediaStream) {
        let language = choice::language_of(stream).map(str::to_string);
        self.picks.write().entry(title_key(item)).or_default().audio = language;
    }

    /// The viewer chose these subtitles (`None` = off).
    pub fn picked_subtitle(mut self, item: &MediaItem, stream: Option<&MediaStream>) {
        let pick = match stream {
            None => (SubtitleMode::Off, None),
            Some(s) => {
                let mode = if s.is_forced {
                    SubtitleMode::Forced
                } else {
                    SubtitleMode::Always
                };
                (mode, choice::language_of(s).map(str::to_string))
            }
        };
        self.picks
            .write()
            .entry(title_key(item))
            .or_default()
            .subtitle = Some(pick);
    }

    /// The languages to start `item` with: the settings, unless the viewer
    /// picked others for this show.
    pub fn languages(&self, app: &AppState, item: &MediaItem) -> Languages {
        let wanted = |id: &str| Some(app.choice(id, "any")).filter(|l| l != "any");
        let settings = Languages {
            audio: wanted("playback.audio_language"),
            subtitle: wanted("playback.subtitle_language"),
            mode: SubtitleMode::from_id(&app.choice("playback.subtitle_mode", "server")),
            direct_audio: app.flag("playback.prefer_direct_audio", true),
        };
        match self.picks.peek().get(&title_key(item)) {
            Some(pick) => pick.over(settings),
            None => settings,
        }
    }
}

/// The app's [`Viewing`].
pub fn use_viewing() -> Viewing {
    use_context::<Viewing>()
}

/// Where Resume starts: the saved place, or a little before it
/// (`playback.resume_rewind`), to pick up the scene again.
pub fn resume_from(app: &AppState, saved: u64) -> u64 {
    let back = app
        .choice("playback.resume_rewind", "0")
        .parse()
        .unwrap_or(0);
    saved.saturating_sub(back)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: f64 = 60_000.0;

    #[test]
    fn a_timer_counts_down_and_runs_out() {
        let s = Sleep::minutes(15, 1000.0);
        assert_eq!(s.minutes_left(1000.0), Some(15));
        assert_eq!(s.minutes_left(1000.0 + 0.5 * MIN), Some(15), "rounded up");
        assert!(!s.is_due(1000.0 + 14.9 * MIN));
        assert!(s.is_due(1000.0 + 15.0 * MIN));
        assert!(!s.is_stale(1000.0 + 16.0 * MIN), "between two episodes");
        assert!(s.is_stale(1000.0 + 18.0 * MIN));
        assert!(!Sleep::Off.is_due(1e15) && !Sleep::EndOfTitle.is_due(1e15));
        assert_eq!(Sleep::EndOfTitle.minutes_left(0.0), None);
    }

    #[test]
    fn a_button_steps_through_every_choice() {
        let mut s = Sleep::Off;
        let mut seen = Vec::new();
        for _ in 0..7 {
            s = s.next(0.0, true);
            seen.push(match s {
                Sleep::At { minutes, .. } => minutes,
                Sleep::EndOfTitle => 1000,
                Sleep::Off => 0,
            });
        }
        assert_eq!(seen, [15, 30, 45, 60, 90, 1000, 0]);
        // Live TV never ends.
        assert_eq!(Sleep::minutes(90, 0.0).next(0.0, false), Sleep::Off);
    }

    #[test]
    fn asks_only_after_the_limit() {
        assert!(!should_ask(3, 2));
        assert!(should_ask(3, 3));
        assert!(!should_ask(0, 50), "switched off");
    }

    #[test]
    fn a_pick_wins_over_the_settings() {
        let settings = Languages {
            audio: Some("en".into()),
            subtitle: Some("en".into()),
            mode: SubtitleMode::Foreign,
            direct_audio: true,
        };
        assert_eq!(Pick::default().over(settings.clone()), settings);
        let pick = Pick {
            audio: Some("ja".into()),
            subtitle: None,
        };
        let l = pick.over(settings.clone());
        assert_eq!(l.audio.as_deref(), Some("ja"));
        assert_eq!(l.mode, SubtitleMode::Foreign, "subtitles as set");
        let off = Pick {
            audio: None,
            subtitle: Some((SubtitleMode::Off, None)),
        };
        assert_eq!(off.over(settings).mode, SubtitleMode::Off);
    }
}
