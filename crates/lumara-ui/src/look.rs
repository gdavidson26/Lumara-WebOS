//! What every poster needs to know about the settings, worked out once.
//!
//! A poster used to look up the whole appearance twice and six settings
//! besides. With 100 posters on Home that was over a second of a 2020 TV's
//! time, and all of them were drawn again whenever the settings document
//! arrived, even with nothing in it that changed them. [`Look`] is one shared
//! answer: posters are only drawn again when it is a different one.

use dioxus::prelude::*;

use crate::state::AppState;
use crate::theme::Appearance;

/// The settings that posters and pictures depend on.
#[derive(Debug, Clone, PartialEq)]
pub struct LookValues {
    /// Theme, glass, text size and picture quality.
    pub appearance: Appearance,
    /// Episodes show their show's art instead of their own still.
    pub show_art: bool,
    /// Which tags posters carry.
    pub tags: PosterTags,
    /// The corner they sit in: `top` or `bottom`.
    pub tag_corner: String,
}

/// Which tags posters carry, per Settings > Home screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosterTags {
    /// "4K", "1080p".
    pub quality: bool,
    /// "DV", "HDR10".
    pub hdr: bool,
    /// The community rating.
    pub rating: bool,
    /// "Atmos", "5.1".
    pub audio: bool,
}

/// The shared answer, from context.
#[derive(Clone, Copy)]
pub struct Look(Memo<LookValues>);

impl Look {
    /// Creates it. Call once, in the root component.
    pub fn init(state: AppState) -> Self {
        Self(Memo::new(move || LookValues {
            appearance: state.appearance(),
            show_art: state.choice("home.episode_art", "episode") == "show",
            tags: PosterTags {
                quality: state.flag("home.tag_quality", true),
                hdr: state.flag("home.tag_hdr", false),
                rating: state.flag("home.tag_rating", false),
                audio: state.flag("home.tag_audio", false),
            },
            tag_corner: state.choice("home.tag_position", "top"),
        }))
    }

    /// The values now. The component that reads them is drawn again when they
    /// change.
    pub fn read(&self) -> impl std::ops::Deref<Target = LookValues> + use<> {
        let look = self.0;
        look.read_unchecked()
    }
}

/// The shared look. Reads context directly (not a hook), so it's safe in loops.
pub fn look() -> Look {
    consume_context::<Look>()
}
