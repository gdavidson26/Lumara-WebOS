//! # lumara-ui
//!
//! One UI codebase for every platform, built with **Dioxus**: rendered as DOM
//! via WebAssembly on TVs and inside a webview on Android.
//!
//! - [`theme`]: Lumara Glass tokens and the three glass tiers.
//! - [`focus`]: the spatial focus engine and remote key mapping.
//! - [`i18n`]: every user-visible string.
//! - [`state`]: app-wide state (settings, device info) shared via context.
//! - [`components`] and [`media`]: shared building blocks (rows, cards,
//!   artwork with BlurHash placeholders, the screen backdrop).
//! - [`artwork`]: image sizing and BlurHash decoding.
//! - [`brand`]: the logo files; [`qr`]: the Quick Connect QR code.
//! - [`session`]: saved accounts, the encrypted token vault, the active server.
//! - [`taste`]: the on-device taste profile behind the recommendation rows.
//! - [`screens`]: Home, choosing a server and profile, sign-in, Library,
//!   Details, Search, Accounts and the schema-generated Settings.
//! - [`app`]: the root component, routes and the shell.
//!
//! Screens may only use tokens and shared components; no hard-coded colours,
//! sizes or durations (CLAUDE.md §12). The maintainer-only dev panel is pulled
//! in **only** with the `devtools` feature; release builds never enable it.

pub mod app;
pub mod approve;
pub mod artwork;
mod blur;
pub mod brand;
pub mod browse;
pub mod companion;
pub mod components;
pub mod controls;
mod dev;
pub mod drag;
pub mod fault;
pub mod focus;
pub mod form;
pub mod hidden_profiles;
pub mod i18n;
pub mod icons;
pub mod item_actions;
pub mod kids;
pub mod launch;
pub mod look;
pub mod media;
pub mod motion;
pub mod music;
pub mod notice;
pub mod notices;
pub mod pace;
pub mod pictures;
pub mod profiles;
pub mod qr;
pub mod queue;
pub mod reading;
mod release_check;
pub mod requests;
pub mod scene;
pub mod screens;
mod screensaver;
pub mod session;
pub mod settings_sync;
pub mod shortcuts;
pub mod state;
pub mod taste;
pub mod theme;
mod time;
pub mod topbar;
mod viewing;
pub mod whats_new;

pub use app::App;

/// Returns `true` when this build includes the maintainer-only dev tools.
///
/// Release builds always return `false` because the `devtools` feature (and
/// the whole `lumara-devtools` crate) is not compiled in at all.
pub const fn devtools_enabled() -> bool {
    cfg!(feature = "devtools")
}

/// Marker linked into the binary only for dev builds, so the release gate can
/// detect an accidental devtools build (see `lumara_devtools::LUMARA_DEVTOOLS_MARKER`).
#[cfg(feature = "devtools")]
pub use lumara_devtools::LUMARA_DEVTOOLS_MARKER;

#[cfg(test)]
mod tests {
    #[test]
    fn devtools_follow_the_feature_flag() {
        assert_eq!(super::devtools_enabled(), cfg!(feature = "devtools"));
    }
}
