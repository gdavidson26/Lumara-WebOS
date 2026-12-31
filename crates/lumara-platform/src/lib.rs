//! # lumara-platform
//!
//! The seam between shared Rust code and each operating system. Screens and
//! services ask this crate *what device am I on* and *what can it do*, and use
//! its storage, instead of checking for a specific OS themselves. That's what
//! keeps the UI identical everywhere.
//!
//! Implemented so far (Phase 1):
//! - [`detect`]: which [`Platform`] we're running on and the web engine
//!   version, parsed from the user-agent on TVs (see [`engine`]).
//! - [`capabilities`]: optional device features such as live CSS blur.
//! - [`storage`]: a key-value store for non-secret data like settings.
//!
//! - [`net`]: the real HTTP transport (browser fetch on the web, rustls natively).
//! - [`vault`]: encrypted token storage (WebCrypto non-extractable key on the web).
//! - [`device`]: a random per-installation device id for Jellyfin sessions.
//! - [`player`]: drives the video element (files, HLS via hls.js, PGS subtitles).
//! - [`fonts`]: fonts attached to a video, registered for its styled subtitles.
//! - [`perf`]: device signals and frame timing for the motion tiers.
//! - [`media`]: runs the playback capability probe (what the browser can decode).
//! - [`keys`]: keeps keys working when focus falls back to the page body.
//! - [`lifecycle`]: being hidden and shown again on a TV, and leaving the app.
//! - [`hosted`]: Lumara Web served by the Companion plugin (server known up front).
//! - [`packaged`]: running from inside a TV package (relative files, classic scripts).
//! - [`local_db`]: device-only documents in IndexedDB (the taste profile).
//! - [`boot`]: the start-up splash drawn by the HTML shell.
//!
//! Coming in later phases: the video player bridge (Phase 4 web, Phase 7
//! webOS, Phase 8 Tizen, Phase 9 Android), display/HDR and audio passthrough
//! capabilities.

pub mod boot;
pub mod clipboard;
pub mod device;
pub mod engine;
pub mod file_pick;
pub mod fonts;
pub mod glide;
pub mod history;
pub mod hosted;
pub mod keys;
pub mod launch;
pub mod lifecycle;
pub mod local_db;
pub mod locale;
pub mod media;
pub mod net;
pub mod packaged;
pub mod perf;
pub mod pictures;
pub mod player;
pub mod plugin_frame;
pub mod plugin_page;
pub mod reveal;
pub mod scene;
pub mod socket;
pub mod storage;
pub mod tv;
pub mod vault;

use lumara_core::Platform;
use lumara_core::settings::{Capability, CapabilitySet};

pub use engine::EngineInfo;

/// What Lumara knows about the device at start-up.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    /// The platform we're running on.
    pub platform: Platform,
    /// Web engine details (TVs and desktop browsers). `None` outside a browser.
    pub engine: Option<EngineInfo>,
}

/// Detects the current platform.
///
/// On web targets this reads the user-agent. Natively it returns
/// [`Platform::Desktop`]; Android detection arrives with the Android shell in
/// Phase 7, which passes the platform in explicitly.
pub fn detect() -> DeviceInfo {
    #[cfg(target_arch = "wasm32")]
    {
        let ua = web_sys::window()
            .and_then(|w| w.navigator().user_agent().ok())
            .unwrap_or_default();
        let engine = EngineInfo::from_user_agent(&ua);
        DeviceInfo {
            platform: engine.platform,
            engine: Some(engine),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        DeviceInfo {
            platform: Platform::Desktop,
            engine: None,
        }
    }
}

/// Detects optional capabilities that affect which settings are shown.
pub fn capabilities(device: &DeviceInfo) -> CapabilitySet {
    let mut caps = CapabilitySet::new();
    if supports_backdrop_filter() {
        caps.insert(Capability::BackdropFilter);
    }
    match device.platform {
        Platform::WebOs => {
            // Every webOS 5+ TV ships with a Magic Remote (pointer) and colour keys.
            caps.insert(Capability::PointerRemote);
            caps.insert(Capability::ColorKeys);
        }
        Platform::Tizen => caps.insert(Capability::ColorKeys),
        _ => {}
    }
    caps
}

/// Whether the web engine supports CSS `backdrop-filter` (live glass, tier A).
///
/// Uses `CSS.supports()` rather than guessing from the engine version, because
/// some TV builds disable the feature even on engine versions that have it.
fn supports_backdrop_filter() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::css::supports_with_value("backdrop-filter", "blur(2px)").unwrap_or(false)
            || web_sys::css::supports_with_value("-webkit-backdrop-filter", "blur(2px)")
                .unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Native shells render with a modern system webview.
        true
    }
}
