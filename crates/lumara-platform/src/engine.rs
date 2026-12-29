//! Web engine identification from the user-agent string.
//!
//! LG and Samsung TVs keep the browser engine they shipped with for life, so
//! the engine version tells us which CSS/JS/WASM features are safe to use. The
//! version tables we rely on:
//! - LG: <https://webostv.developer.lge.com/develop/specifications/web-api-and-web-engine>
//!   (webOS 5 = Chromium 68, 6 = 79, 22 = 87, 23 = 94, 24 = 108)
//! - Samsung: <https://developer.samsung.com/smarttv/develop/specifications/web-engine-specifications.html>
//!   (Tizen 5.5 = M69, 6.0 = M76, 6.5 = M85, 7.0 = M94, 8.0 = M108, 9.0 = M120)
//!
//! User-agent sniffing is normally a bad idea on the web. On TVs it's the only
//! reliable signal: there's no feature-detection API for "is this a webOS TV".

use lumara_core::Platform;

/// What we know about the web engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    /// The platform implied by the user-agent.
    pub platform: Platform,
    /// Chromium major version, if the engine is Chromium-based.
    pub chromium_major: Option<u32>,
}

impl EngineInfo {
    /// Parses a user-agent string.
    pub fn from_user_agent(ua: &str) -> Self {
        // webOS UAs contain "Web0S" (with a zero) or "WebOS"; Tizen UAs contain "Tizen".
        // Fire TV Vega UAs are still being documented; Fire TV Android WebViews contain "AFT".
        let platform = if ua.contains("Web0S") || ua.contains("WebOS") || ua.contains("webOS") {
            Platform::WebOs
        } else if ua.contains("Tizen") {
            Platform::Tizen
        } else if ua.contains("AFT") {
            Platform::FireTvAndroid
        } else if ua.contains("Android") && ua.contains("TV") {
            Platform::AndroidTv
        } else if ua.contains("Android") {
            Platform::AndroidMobile
        } else {
            Platform::Desktop
        };
        // Some Tizen builds omit the "Chrome/" token; fall back to Samsung's
        // published Tizen → Chromium table in that case.
        let chromium_major = chromium_major(ua).or_else(|| match platform {
            Platform::Tizen => tizen_chromium(ua),
            _ => None,
        });
        Self {
            platform,
            chromium_major,
        }
    }

    /// `true` when the engine is older than Chromium 74, i.e. a 2020 TV
    /// (webOS 5 / Tizen 5.5), which needs the pre-blurred glass fallback.
    pub fn is_legacy(&self) -> bool {
        self.chromium_major.is_some_and(|v| v < 74)
    }

    /// `true` when `<img loading="lazy">` works, so the browser itself leaves
    /// pictures that are far off screen for later. It arrived in Chromium 77
    /// (<https://chromestatus.com/feature/5645767347798016>); older engines
    /// ignore the attribute and fetch every picture at once.
    pub fn has_lazy_images(&self) -> bool {
        self.chromium_major.is_none_or(|v| v >= 77)
    }
}

/// Extracts the Chromium major version from `Chrome/NN.` in the user-agent.
fn chromium_major(ua: &str) -> Option<u32> {
    let start = ua.find("Chrome/")? + "Chrome/".len();
    let digits: String = ua[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// Maps "Tizen X.Y" in the user-agent to its Chromium major version using
/// Samsung's web engine table (linked in the module docs).
fn tizen_chromium(ua: &str) -> Option<u32> {
    let start = ua.find("Tizen ")? + "Tizen ".len();
    let version: String = ua[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    match version.as_str() {
        "5.5" => Some(69),
        "6.0" => Some(76),
        "6.5" => Some(85),
        "7.0" => Some(94),
        "8.0" => Some(108),
        "9.0" => Some(120),
        "10.0" => Some(130),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Representative user-agents, trimmed. The markers we match ("Web0S",
    // "Tizen X.Y", "Chrome/NN") follow the vendors' documented formats; exact
    // strings will be re-checked against the maintainer's real LG and Samsung
    // TVs in Phases 3 and 4, and added here as fixtures.
    const WEBOS_5: &str = "Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/68.0.3440.106 Safari/537.36 WebAppManager";
    const WEBOS_23: &str = "Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/94.0.4606.128 Safari/537.36 WebAppManager";
    const TIZEN_55: &str = "Mozilla/5.0 (SMART-TV; LINUX; Tizen 5.5) AppleWebKit/537.36 (KHTML, like Gecko) 69.0.3497.106/5.5 TV Safari/537.36";
    const TIZEN_7: &str = "Mozilla/5.0 (SMART-TV; LINUX; Tizen 7.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/94.0.4606.31 TV Safari/537.36";
    const DESKTOP: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

    #[test]
    fn detects_webos_and_version() {
        let e = EngineInfo::from_user_agent(WEBOS_5);
        assert_eq!(e.platform, Platform::WebOs);
        assert_eq!(e.chromium_major, Some(68));
        assert!(e.is_legacy());
        assert!(!e.has_lazy_images());
        let newer = EngineInfo::from_user_agent(WEBOS_23);
        assert!(!newer.is_legacy() && newer.has_lazy_images());
    }

    #[test]
    fn detects_tizen() {
        assert_eq!(
            EngineInfo::from_user_agent(TIZEN_55).platform,
            Platform::Tizen
        );
        let t7 = EngineInfo::from_user_agent(TIZEN_7);
        assert_eq!(
            (t7.platform, t7.chromium_major),
            (Platform::Tizen, Some(94))
        );
    }

    #[test]
    fn tizen_without_chrome_token_uses_samsung_table() {
        let e = EngineInfo::from_user_agent(TIZEN_55);
        assert_eq!(e.chromium_major, Some(69));
        assert!(e.is_legacy());
    }

    #[test]
    fn desktop_is_desktop() {
        let d = EngineInfo::from_user_agent(DESKTOP);
        assert_eq!(
            (d.platform, d.chromium_major),
            (Platform::Desktop, Some(141))
        );
    }
}
