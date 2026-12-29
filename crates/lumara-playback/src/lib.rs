//! # lumara-playback
//!
//! The heart of Lumara's **direct play first** promise.
//!
//! Pipeline:
//! 1. **Capability probe** ([`caps`]): this crate defines exactly which
//!    formats to ask the device about; each platform runs the questions
//!    (`canPlayType` / `MediaSource.isTypeSupported` in browsers; AVPlay on
//!    Tizen and `MediaCodecList` on Android in later phases) and hands the raw
//!    answers back, which [`caps::DeviceCapabilities::from_probe`] interprets.
//! 2. **Device profile** ([`profile`]): capabilities plus the viewer's
//!    preferences become the profile sent to the server, which then decides
//!    what can be sent as-is.
//! 3. **Decision ladder** ([`decision`]): Direct Play, then Direct Stream
//!    (remux, no re-encode), then audio-only conversion, then video conversion,
//!    which always shows why. "Never convert video" refuses the last rung with
//!    an explanation instead.
//!
//! Quirk tables correct the probe per platform: [`webos`] for LG TVs; Tizen and
//! Android TV arrive with those phases. Desktop browsers answer truthfully for
//! the formats asked here, so the web build needs no corrections. Every entry
//! cites its source and carries a test.
//!
//! Rust never decodes video frames itself: decoding always happens in the
//! platform's native pipeline (the browser's `<video>` element here).
//!
//! [`ass`] reads and lays out styled ASS/SSA subtitles, so they're drawn on
//! the device instead of burned into the picture by the server.

pub mod ass;
pub mod caps;
pub mod choice;
pub mod decision;
pub mod delivery;
pub mod profile;
pub mod tracks;
pub mod webos;

pub use caps::{DeviceCapabilities, ProbeQuery, ProbeReport, probe_queries};
pub use choice::{Languages, SubtitleMode};
pub use decision::{Plan, PlanError, Reason, Rung, StreamTarget, decide, direct_play_holds};
pub use profile::{PlaybackPrefs, SubtitleRenderers, build_profile, live_tv_profile};
pub use tracks::{AudioSwitch, ListedTrack, audio_switch};
pub use webos::Overrides;
