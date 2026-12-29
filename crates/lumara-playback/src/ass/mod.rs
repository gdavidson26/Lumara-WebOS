//! Styled subtitles (ASS/SSA), drawn by Lumara itself.
//!
//! ASS files carry fonts, colours, outlines, positions and movement, and
//! anime releases rely on them for signs and songs. Lumara draws them as
//! positioned text in the page (the browser does text shaping, right-to-left
//! text and font fallback) instead of using libass. The usual browser build
//! of libass (JASSUB) bundles LGPL code, which a statically linked WASM app
//! can't ship without offering relinking, and Lumara's dependency policy keeps
//! the GPL family out so the apps can stay MPL-2.0 in every app store (see
//! deny.toml). This renderer is Lumara's own, under the MPL like the rest of
//! the app.
//!
//! Pipeline: [`Track::parse`] reads the file ([`script`]) and every event's
//! override tags ([`tags`]) once; [`Track::frame`] lays out the events
//! showing at a moment ([`layout`]) as boxes with inline CSS for the player's
//! overlay. [`fonts`] reads the names inside fonts attached to the video so
//! the player can register them under the names the script uses.
//!
//! What it doesn't draw (see [`tags`] for detail): vector drawings and
//! clips, karaoke highlighting, `\t` animation, 3D rotation and shearing.
//! Prior art for DOM-based ASS: <https://github.com/weizhenye/ASS> (MIT).

pub mod fonts;
pub mod layout;
pub mod script;
pub mod tags;

pub use fonts::{FontInfo, read_font};
pub use layout::{
    Frame, Item, Placed, Span, Track, Viewport, picture_rect, picture_rect_fill, safe_family,
};
pub use script::{Colour, Event, Script, Style};
