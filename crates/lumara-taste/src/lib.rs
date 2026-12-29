//! # lumara-taste
//!
//! Lumara's **only** form of "learning", and it never leaves the device.
//!
//! Records what one person does with films and shows on this device
//! (finished, watched part of, gave up on, favorited, rated, lingered on the
//! details page) together with each title's genres, tags, people, studios,
//! decade and runtime, and the local hour it happened. From that it keeps
//! time-decayed affinities and ranks unwatched library titles for the Home
//! rows "Recommended for you", "Because you watched..." and "Your kind of
//! evening" (or morning, afternoon, late night).
//!
//! - [`profile`]: the stored events and title snapshots, and the rules for
//!   what counts as an event.
//! - [`affinity`]: from events to per-feature likes and dislikes.
//! - [`recommend`]: scoring candidates and building the rows.
//!
//! Hard rules (CLAUDE.md §10): no network access from this crate, ever (it
//! has no HTTP dependency and takes the clock as an argument, so it's pure
//! and testable). The app stores the profile on the device only: IndexedDB
//! on the web and TVs, SQLite on Android. It is never sent to the media
//! server, the Companion plugin, settings sync or any integration. The person
//! can see, pause and erase it in Settings > Privacy.

pub mod affinity;
pub mod profile;
pub mod recommend;

pub use affinity::{Affinity, Facet};
pub use profile::{Event, EventKind, HistoryEntry, Profile, Title, TitleKind, classify_play};
pub use recommend::{
    BecauseRow, Candidates, Daypart, DaypartRow, Pick, ROW_SIZE, Reason, Rows, RowsBuilder, rows,
};
