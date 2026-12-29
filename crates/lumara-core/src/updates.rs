//! # Update checks (opt-in)
//!
//! Where each Lumara app learns about a newer version, and the shapes it
//! reads. The rules are CLAUDE.md §10a (user decisions 2026-11-22):
//!
//! - **Opt-in.** Nothing here runs until the person presses "Check for
//!   updates" or turns on "Check automatically" (off by default).
//! - **Lumara Web** (in any browser, Windows included) ships inside the
//!   Companion plugin, so it asks the plugin (`/Lumara/Updates`), which asks
//!   the Jellyfin server's catalogue, which reads the public
//!   `Lumara-Companion-Jellyfin` repository. No new request leaves the
//!   browser, and the hosted page's strict CSP stays as it is. Admins can turn
//!   on Jellyfin's automatic plugin updates from the same place.
//! - **Store builds** never check: the store updates them, and store rules
//!   forbid an app updating itself.
//! - **Sideloaded builds** (Homebrew Channel, Apps2Samsung, APK) read the
//!   GitHub Releases API of their own public repository, which is created
//!   only when that app's first release is ready. Until then their channel
//!   is [`Channel::NotYet`]. They only ever show a link, never download or
//!   install anything.

use serde::Deserialize;

use crate::admin::plugins::version_cmp;
use crate::{CoreError, CoreResult, Platform};

/// The public repository of the Companion plugin (and so Lumara Web).
pub const PLUGIN_REPO: &str = "gdavidson26/Lumara-Companion-Jellyfin";

/// How this copy of Lumara was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    /// Lumara Web served by the Companion plugin.
    Hosted,
    /// From an app store (LG, Samsung, Google Play, Amazon).
    Store,
    /// Installed by hand (Homebrew Channel, Apps2Samsung, an APK).
    Sideloaded,
}

/// Where an app looks for a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The Companion plugin's catalogue status (`/Lumara/Updates`).
    PluginCatalogue,
    /// The store handles updates; Lumara doesn't check.
    Store,
    /// The GitHub Releases API of this public repository ("owner/name").
    GitHub(&'static str),
    /// This app has no public release repository yet.
    NotYet,
}

impl Channel {
    /// Whether this app can find out about a newer version itself.
    pub fn can_check(self) -> bool {
        matches!(self, Channel::PluginCatalogue | Channel::GitHub(_))
    }
}

/// The release repository of each sideloadable app. `None` until it's
/// created, which happens only when that app's first release is ready (never
/// ahead of time); fill it in then, in the format of [`PLUGIN_REPO`].
fn sideload_repo(platform: Platform) -> Option<&'static str> {
    match platform {
        // Public since 1.0.0 (2026-12-28).
        Platform::WebOs => Some("gdavidson26/Lumara-WebOS"),
        Platform::Tizen
        | Platform::AndroidTv
        | Platform::AndroidMobile
        | Platform::FireTvAndroid
        | Platform::FireTvVega
        | Platform::Desktop => None,
    }
}

/// The update channel for this platform and way of installing.
pub fn channel(platform: Platform, distribution: Distribution) -> Channel {
    match distribution {
        Distribution::Store => Channel::Store,
        Distribution::Hosted => Channel::PluginCatalogue,
        Distribution::Sideloaded => match platform {
            // Vega apps only come from the Amazon Appstore.
            Platform::FireTvVega => Channel::Store,
            p => sideload_repo(p).map_or(Channel::NotYet, Channel::GitHub),
        },
    }
}

/// The plugin's answer to `GET /Lumara/Updates`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PluginUpdate {
    /// Installed plugin version ("1.0.2.12").
    pub installed: String,
    /// Newest compatible catalogue version, `None` if the catalogue couldn't
    /// be read.
    #[serde(default)]
    pub latest: Option<String>,
    /// A newer compatible version exists.
    #[serde(default)]
    pub update_available: bool,
    /// Jellyfin installs new versions of the plugin by itself.
    #[serde(default)]
    pub auto_update: bool,
    /// When the server last read the catalogue, ISO 8601 UTC.
    #[serde(default)]
    pub checked_utc: Option<String>,
    /// What the newest version changes, from the catalogue. Text by whoever
    /// runs the repository: read it with [`crate::patch_notes`], never as HTML.
    /// Plugins up to 1.2 don't send it.
    #[serde(default)]
    pub notes: Option<String>,
}

impl PluginUpdate {
    /// Parses the plugin's JSON.
    pub fn parse(json: &str) -> CoreResult<Self> {
        serde_json::from_str(json).map_err(|e| CoreError::Decode(e.to_string()))
    }
}

/// The GitHub API address of a repository's newest release (not drafts or
/// pre-releases, which `/releases/latest` leaves out).
pub fn latest_release_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

/// The newest release of a sideloaded app, as shown in Settings > About.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Version without the tag's `v` ("1.2.0").
    pub version: String,
    /// The release page on GitHub, checked to belong to the repository.
    pub page: String,
    /// The release's text, which holds its patch notes.
    pub notes: String,
}

/// Most of a release's text that's kept. Ours are a page or two.
const NOTES_MAX: usize = 20_000;

#[derive(Deserialize)]
struct ReleaseDto {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Reads GitHub's answer for `repo`. The release page link is only kept if
/// it's on github.com under that repository's releases, so a tampered or
/// unexpected answer can't send people elsewhere. Tags are `vX.Y.Z`.
pub fn parse_release(json: &str, repo: &str) -> CoreResult<Release> {
    let r: ReleaseDto = serde_json::from_str(json).map_err(|e| CoreError::Decode(e.to_string()))?;
    let version = r.tag_name.trim().trim_start_matches('v').to_string();
    let valid_version = !version.is_empty()
        && version
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    let prefix = format!("https://github.com/{repo}/releases/");
    if r.draft || r.prerelease || !valid_version || !r.html_url.starts_with(&prefix) {
        return Err(CoreError::Decode("not a usable release".into()));
    }
    Ok(Release {
        version,
        page: r.html_url,
        notes: r.body.unwrap_or_default().chars().take(NOTES_MAX).collect(),
    })
}

/// `candidate` is a newer version than `current` ("1.0.10" > "1.0.9").
pub fn is_newer(current: &str, candidate: &str) -> bool {
    version_cmp(candidate, current).is_gt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_follow_the_rules() {
        assert_eq!(
            channel(Platform::Desktop, Distribution::Hosted),
            Channel::PluginCatalogue
        );
        for p in [Platform::WebOs, Platform::Tizen, Platform::AndroidTv] {
            assert_eq!(channel(p, Distribution::Store), Channel::Store);
        }
        assert_eq!(
            channel(Platform::WebOs, Distribution::Sideloaded),
            Channel::GitHub("gdavidson26/Lumara-WebOS")
        );
        // The others have no release repository yet.
        for p in [Platform::Tizen, Platform::AndroidTv] {
            assert_eq!(channel(p, Distribution::Sideloaded), Channel::NotYet);
            assert!(!Channel::NotYet.can_check());
        }
        assert_eq!(
            channel(Platform::FireTvVega, Distribution::Sideloaded),
            Channel::Store
        );
    }

    #[test]
    fn plugin_status_parses() {
        let s = PluginUpdate::parse(
            r#"{"Installed":"1.0.2.12","Latest":"1.0.3.12","UpdateAvailable":true,"AutoUpdate":false,"CheckedUtc":"2026-11-22T20:46:55Z"}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(s.update_available);
        assert_eq!(s.latest.as_deref(), Some("1.0.3.12"));
        let unknown = PluginUpdate::parse(r#"{"Installed":"1.0.2.12","Latest":null}"#)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(unknown.latest, None);
        assert!(!unknown.update_available);
    }

    #[test]
    fn releases_are_checked_before_use() {
        let repo = "gdavidson26/Lumara-WebOS";
        let ok = r#"{"tag_name":"v1.2.0","html_url":"https://github.com/gdavidson26/Lumara-WebOS/releases/tag/v1.2.0","draft":false,"prerelease":false,"body":"Notes.\n\n- One."}"#;
        let r = parse_release(ok, repo).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.version, "1.2.0");
        assert!(r.notes.ends_with("- One."));
        for bad in [
            // A link to somewhere else.
            r#"{"tag_name":"v1.2.0","html_url":"https://evil.example/releases/"}"#,
            r#"{"tag_name":"v1.2.0","html_url":"https://github.com/someone/Other/releases/tag/v1.2.0"}"#,
            // Not a version.
            r#"{"tag_name":"latest","html_url":"https://github.com/gdavidson26/Lumara-WebOS/releases/tag/latest"}"#,
            r#"{"tag_name":"v1.2.0","html_url":"https://github.com/gdavidson26/Lumara-WebOS/releases/tag/v1.2.0","prerelease":true}"#,
            "not json",
        ] {
            assert!(parse_release(bad, repo).is_err(), "{bad}");
        }
        assert_eq!(
            latest_release_url(repo),
            "https://api.github.com/repos/gdavidson26/Lumara-WebOS/releases/latest"
        );
    }

    #[test]
    fn newer_compares_numbers() {
        assert!(is_newer("1.0.9", "1.0.10"));
        assert!(!is_newer("1.0.10", "1.0.9"));
        assert!(!is_newer("1.0.2", "1.0.2.0"));
    }
}
