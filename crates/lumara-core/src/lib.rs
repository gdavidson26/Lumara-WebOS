//! # lumara-core
//!
//! The foundation every other Lumara crate builds on. It owns the things that
//! must mean exactly the same on every platform:
//!
//! - **Identity** — the app IDs and the [`Platform`] enum that names every
//!   OS Lumara targets. Per-OS behaviour (settings defaults, quirk tables,
//!   which UI affordances appear) is always keyed off [`Platform`], never off
//!   ad-hoc `cfg` checks scattered through screens.
//! - **Domain model** ([`model`]) — server-agnostic types (items, libraries,
//!   people, sessions) that the Jellyfin and Emby adapters translate into.
//! - **Playback types** ([`playback`]) — media sources, streams, device
//!   profiles, segments and progress reports, shared by every server adapter.
//! - **[`server::MediaServer`]** — the one interface the UI talks to, so adding
//!   Emby after Jellyfin needs no UI changes.
//! - **Settings schema** ([`settings`]) — typed settings with per-OS defaults and
//!   scope resolution (global → server → profile → library → series).
//! - **Egress-guarded HTTP** ([`http`]) — refuses to talk to any host the user
//!   did not configure; this is how the "no data leaves the device" promise is
//!   enforced in code rather than just in policy.

use serde::{Deserialize, Serialize};

pub mod admin;
pub mod age_rating;
pub mod companion;
pub mod error;
pub mod health;
pub mod http;
pub mod launch;
pub mod livetv;
pub mod manage;
pub mod model;
pub mod notify;
pub mod patch_notes;
pub mod playback;
pub mod requests;
pub mod server;
pub mod settings;
pub mod subtitles;
pub mod track_name;
pub mod updates;
pub mod watching;
pub use error::{CoreError, CoreResult};

/// Reverse-domain application ID used by every store and package format.
///
/// Changing this after the first public release would orphan existing installs
/// (users would get a second app and lose their settings), so treat it as frozen.
///
/// App listings expect an ID under a domain the developer owns, or this
/// `io.github.<user name>` form for projects on GitHub. Lumara has no domain:
/// <https://www.webosbrew.org/develop/guides/publishing/rules/>
pub const APP_ID: &str = "io.github.gdavidson26.lumara";

/// Application ID for maintainer-only development builds.
///
/// A distinct ID lets a dev build (with the `devtools` panel) be installed on
/// the same TV *next to* the public release instead of replacing it.
pub const DEV_APP_ID: &str = "io.github.gdavidson26.lumara.dev";

/// Human-facing product name.
pub const APP_NAME: &str = "Lumara";

/// Every operating system / device family Lumara builds for.
///
/// This is the key for per-OS settings defaults, playback quirk tables and
/// release packaging. Add a variant only together with a `platforms/<os>/`
/// folder, an entry in `meta/platforms.toml`, and a commit scope (CLAUDE.md §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    /// LG smart TVs (webOS 5+ / 2020 models and newer). Packaged web app (`.ipk`).
    WebOs,
    /// Samsung smart TVs (Tizen 5.5+ / 2020 models and newer). Packaged web app (`.wgt`).
    Tizen,
    /// Android TV and Google TV devices (Shield, Chromecast with Google TV, TV sets).
    AndroidTv,
    /// Android phones and tablets (touch-first layout).
    AndroidMobile,
    /// Amazon Fire TV devices that still run Android-based Fire OS (sideloadable).
    FireTvAndroid,
    /// Amazon Fire TV devices running the Linux-based Vega OS (Appstore only).
    FireTvVega,
    /// Desktop browser / desktop shell used for development and the mock server.
    Desktop,
}

impl Platform {
    /// All platforms, in the order used for docs and the README matrix.
    pub const ALL: [Platform; 7] = [
        Platform::WebOs,
        Platform::Tizen,
        Platform::AndroidTv,
        Platform::AndroidMobile,
        Platform::FireTvAndroid,
        Platform::FireTvVega,
        Platform::Desktop,
    ];

    /// `true` for "10-foot" platforms driven by a remote control (D-pad focus
    /// navigation, overscan-safe layout, larger type) rather than touch.
    pub const fn is_tv(self) -> bool {
        matches!(
            self,
            Platform::WebOs
                | Platform::Tizen
                | Platform::AndroidTv
                | Platform::FireTvAndroid
                | Platform::FireTvVega
        )
    }

    /// `true` when the UI runs as WebAssembly inside the TV's web engine
    /// (as opposed to an Android webview hosted by a native shell).
    pub const fn is_web_runtime(self) -> bool {
        matches!(
            self,
            Platform::WebOs | Platform::Tizen | Platform::FireTvVega | Platform::Desktop
        )
    }

    /// Stable identifier used in commit scopes, tags (`<id>-v1.2.3`) and file names.
    pub const fn id(self) -> &'static str {
        match self {
            Platform::WebOs => "webos",
            Platform::Tizen => "tizen",
            Platform::AndroidTv => "androidtv",
            Platform::AndroidMobile => "android",
            Platform::FireTvAndroid => "firetv",
            Platform::FireTvVega => "vega",
            Platform::Desktop => "desktop",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_ids_are_unique() {
        let mut ids: Vec<_> = Platform::ALL.iter().map(|p| p.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Platform::ALL.len());
    }

    #[test]
    fn tv_platforms_are_remote_driven() {
        assert!(Platform::WebOs.is_tv());
        assert!(Platform::FireTvVega.is_tv());
        assert!(!Platform::AndroidMobile.is_tv());
        assert!(!Platform::Desktop.is_tv());
    }

    #[test]
    fn app_ids_differ_so_dev_builds_install_side_by_side() {
        assert_ne!(APP_ID, DEV_APP_ID);
        assert!(DEV_APP_ID.starts_with(APP_ID));
    }
}
