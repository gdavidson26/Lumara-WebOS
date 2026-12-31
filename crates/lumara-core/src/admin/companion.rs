//! The Companion plugin's own settings (admins), as Lumara's settings screen
//! for it edits them.
//!
//! Reading: [`CompanionSettings`] comes out of the plugin's configuration
//! document (`/Plugins/{id}/Configuration`), which also holds encrypted
//! addresses and keys that are never read here. Which services are linked comes
//! from `GET /Lumara/Integrations` ([`Integration`]): only whether something is
//! set, never what.
//!
//! Writing: each part has its own endpoint, which checks what it's given. The
//! limits here are the plugin's, so a form can say what's wrong before sending.

use serde::{Deserialize, Serialize};

/// The Companion plugin's id.
pub const PLUGIN_ID: &str = "f71150e9-169e-45da-87d0-68dee97fd2e3";
/// Longest server name in the branding.
pub const MAX_BRAND_NAME: usize = 40;
/// Longest sign-in or maintenance message.
pub const MAX_MESSAGE: usize = 300;
/// Longest countdown before maintenance, in minutes (a week).
pub const MAX_ANNOUNCE: u32 = 7 * 24 * 60;
/// Longest prefix for copied tags.
pub const MAX_TAG_PREFIX: usize = 20;
/// Biggest logo, in bytes.
pub const MAX_LOGO: usize = 512 * 1024;
/// Biggest sign-in banner, in bytes.
pub const MAX_BANNER: usize = 2 * 1024 * 1024;

/// Whether a plugin id is the Companion's, however it's written.
pub fn is_companion(plugin_id: &str) -> bool {
    let hex = |s: &str| s.replace('-', "").to_ascii_lowercase();
    hex(plugin_id) == hex(PLUGIN_ID)
}

/// Which web app opens at the server's address.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebMode {
    /// Only the standard Jellyfin web app.
    #[default]
    Off,
    /// The standard app, with Lumara next to it.
    SideBySide,
    /// Lumara, with a way back to the standard app.
    Replace,
}

/// The web app part (`PUT /Lumara/Web/Settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct WebSettings {
    /// What opens at the server's address.
    pub web_mode: WebMode,
    /// The standard app shows a button that opens Lumara.
    pub show_stock_button: bool,
}

/// The maintenance notice (`PUT /Lumara/Maintenance`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MaintenanceForm {
    /// Show it.
    pub enabled: bool,
    /// What it says.
    pub message: String,
    /// When it starts, ISO 8601 UTC (`None` = right away).
    pub start_utc: Option<String>,
    /// When it ends (`None` = when it's switched off).
    pub end_utc: Option<String>,
    /// Only admins can use the server meanwhile.
    pub lock_out: bool,
    /// Minutes of countdown before it starts.
    pub announce_minutes: u32,
}

impl Default for MaintenanceForm {
    fn default() -> Self {
        Self {
            enabled: false,
            message: String::new(),
            start_utc: None,
            end_utc: None,
            lock_out: false,
            announce_minutes: 60,
        }
    }
}

/// How the server presents itself (`PUT /Lumara/Branding`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BrandForm {
    /// Name on the sign-in screen ("" = the server's own).
    pub name: String,
    /// Message on the sign-in screen.
    pub message: String,
    /// `#RRGGBB` for people who haven't picked a color ("" = Lumara's).
    pub accent: String,
}

/// Requests, the calendar and tags (`PUT /Lumara/Requests/Settings`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RequestForm {
    /// Request the next season when someone finishes the newest one.
    pub auto_request_next_season: bool,
    /// Request the next film of a collection.
    pub auto_request_next_movie: bool,
    /// Copy the *arr apps' tags every night.
    pub copy_arr_tags: bool,
    /// What copied tags start with.
    pub tag_prefix: String,
    /// Everyone sees the calendar, not just admins.
    pub calendar_for_everyone: bool,
}

impl Default for RequestForm {
    fn default() -> Self {
        Self {
            auto_request_next_season: false,
            auto_request_next_movie: false,
            copy_arr_tags: false,
            tag_prefix: "arr: ".into(),
            calendar_for_everyone: true,
        }
    }
}

/// Everything of the plugin's configuration Lumara shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CompanionSettings {
    /// What opens at the server's address.
    pub web_mode: WebMode,
    /// The standard app shows a button that opens Lumara.
    pub show_stock_button: bool,
    /// The maintenance notice.
    pub maintenance: MaintenanceForm,
    /// The branding texts and color.
    pub branding: BrandForm,
    /// Requests, calendar and tags.
    pub requests: RequestForm,
}

impl Default for CompanionSettings {
    fn default() -> Self {
        Self {
            web_mode: WebMode::Off,
            show_stock_button: true,
            maintenance: MaintenanceForm::default(),
            branding: BrandForm::default(),
            requests: RequestForm::default(),
        }
    }
}

/// A service the plugin can link to (`GET /Lumara/Integrations`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Integration {
    /// Its id ("Radarr", "MdbList").
    pub kind: String,
    /// It has an address of its own.
    pub needs_url: bool,
    /// It signs in with a user name.
    pub needs_username: bool,
    /// An address is saved.
    pub url_configured: bool,
    /// A key (or password) is saved.
    pub api_key_configured: bool,
    /// A user name is saved.
    pub username_configured: bool,
    /// Where admins' browsers open it, if set. Not a secret.
    pub link_url: String,
}

impl Integration {
    /// Everything it needs is saved.
    pub fn linked(&self) -> bool {
        self.api_key_configured
            && (!self.needs_url || self.url_configured)
            && (!self.needs_username || self.username_configured)
    }
}

/// New values for a service. `None` keeps what's saved.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct IntegrationEdit {
    /// Address on the home network.
    pub url: Option<String>,
    /// Key or password (secret).
    pub api_key: Option<String>,
    /// User name.
    pub username: Option<String>,
    /// Where admins' browsers open it.
    pub link_url: Option<String>,
}

impl std::fmt::Debug for IntegrationEdit {
    /// Never prints what was typed: it holds a key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IntegrationEdit([redacted])")
    }
}

impl IntegrationEdit {
    /// Nothing typed.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether saving this over `now` leaves the service usable.
    pub fn completes(&self, now: &Integration) -> bool {
        (now.api_key_configured || self.api_key.is_some())
            && (!now.needs_url || now.url_configured || self.url.is_some())
            && (!now.needs_username || now.username_configured || self.username.is_some())
    }
}

/// Whether `text` can be a service's address: http or https with a host.
pub fn valid_address(text: &str) -> bool {
    url::Url::parse(text.trim())
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// The answer to a connection test.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TestResult {
    /// It works.
    pub ok: bool,
    /// What the plugin says about it.
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_plugin_s_configuration() {
        let s: CompanionSettings = serde_json::from_str(
            r##"{"WebMode":"Replace","ShowStockButton":false,"HouseholdNowPlaying":true,
              "Integrations":[{"Kind":"Radarr","ProtectedUrl":"CfDJ8"}],"DefaultSettingsJson":"{}",
              "Maintenance":{"Enabled":true,"Message":"Back soon","StartUtc":"2026-12-31T20:00:00Z",
                "EndUtc":null,"LockOut":true,"AnnounceMinutes":30},
              "Branding":{"Name":"Home","Message":"","Accent":"#F5A3C7","LogoVersion":2},
              "Requests":{"AutoRequestNextSeason":true,"TagPrefix":"arr: ","CalendarForEveryone":false}}"##,
        )
        .unwrap();
        assert_eq!(s.web_mode, WebMode::Replace);
        assert_eq!(s.maintenance.announce_minutes, 30);
        assert_eq!(s.maintenance.end_utc, None);
        assert_eq!(s.branding.accent, "#F5A3C7");
        assert!(s.requests.auto_request_next_season && !s.requests.calendar_for_everyone);
        // An older plugin without some parts still reads.
        let old: CompanionSettings = serde_json::from_str(r#"{"WebMode":"Off"}"#).unwrap();
        assert_eq!(old, CompanionSettings::default());
    }

    #[test]
    fn a_service_is_linked_when_nothing_is_missing() {
        let mut i = Integration {
            needs_url: true,
            api_key_configured: true,
            ..Integration::default()
        };
        assert!(!i.linked());
        let edit = IntegrationEdit {
            url: Some("http://radarr:7878".into()),
            ..IntegrationEdit::default()
        };
        assert!(edit.completes(&i) && !IntegrationEdit::default().completes(&i));
        i.url_configured = true;
        assert!(i.linked());
        i.needs_username = true;
        assert!(!i.linked());
    }

    #[test]
    fn a_typed_key_is_never_printed() {
        let edit = IntegrationEdit {
            api_key: Some("hunter2".into()),
            ..IntegrationEdit::default()
        };
        assert!(!format!("{edit:?}").contains("hunter2"));
        assert_eq!(
            serde_json::to_value(&edit).unwrap()["ApiKey"],
            serde_json::json!("hunter2")
        );
    }

    #[test]
    fn addresses_and_ids() {
        assert!(valid_address(" http://sonarr:8989/tv "));
        assert!(!valid_address("sonarr:8989") && !valid_address("javascript:alert(1)"));
        assert!(is_companion("F71150E9169E45DA87D068DEE97FD2E3") && !is_companion("x"));
    }
}
