//! Core error type shared across Lumara crates.
//!
//! Errors are typed (via `thiserror`) and propagated with `?`, never swallowed
//! and never turned into panics, because a panic on a TV just closes the app
//! with no way for the viewer to report what happened (CLAUDE.md §5).
//!
//! Error messages must never contain secrets: no tokens, passwords, API keys or
//! full server URLs. The `Display` text is plain English for logs and tests;
//! screens show [`CoreError::message_key`] through the UI's string catalogue
//! instead, so every error a person reads can be translated.

use thiserror::Error;

/// Convenience alias for results that fail with [`CoreError`].
pub type CoreResult<T> = Result<T, CoreError>;

/// Errors that originate in the shared core or a server adapter.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CoreError {
    /// A request targeted a host that is not one of the user's servers.
    ///
    /// This is the privacy guarantee in action. The host is intentionally not
    /// included in the message to keep it out of logs.
    #[error("Blocked a request to an address that isn't one of your servers.")]
    EgressBlocked,

    /// The typed server address couldn't be understood.
    #[error(
        "That doesn't look like a server address. Try something like 192.168.1.20:8096 or jellyfin.example.com."
    )]
    InvalidAddress,

    /// Plain HTTP to a public address (passwords would cross the internet unencrypted).
    #[error(
        "This server isn't on your home network, so it needs an https:// address to keep your sign-in private."
    )]
    InsecureTransport,

    /// Couldn't reach the server at all (offline, DNS, TLS, refused).
    #[error("Couldn't reach the server. Check the address and that the server is running.")]
    Network(String),

    /// The server replied with an unexpected HTTP status.
    #[error("The server returned an error ({status}).")]
    Http {
        /// HTTP status code.
        status: u16,
    },

    /// Wrong user name or password (or no saved sign-in to use).
    #[error("Wrong user name or password.")]
    Unauthorized,

    /// The server no longer accepts this device's saved sign-in (signed out
    /// elsewhere, the device was removed, or the password changed).
    #[error("Your sign-in on this server has ended. Sign in again to carry on.")]
    SessionExpired,

    /// Signed in, but this account may not do that (HTTP 403: a permission,
    /// a parental limit or an access schedule).
    #[error("Your account isn't allowed to do that on this server.")]
    Forbidden,

    /// The server's reply couldn't be read.
    #[error("The server sent a reply Lumara couldn't read.")]
    Decode(String),

    /// The server doesn't look like a supported Jellyfin version.
    #[error("This server isn't a supported Jellyfin version (10.11 or newer).")]
    UnsupportedServer,

    /// Quick Connect is turned off on the server.
    #[error(
        "Quick Connect is turned off on this server. Ask the admin to enable it, or sign in with a password."
    )]
    QuickConnectDisabled,

    /// The server refused to start playback ("NoCompatibleStream",
    /// "RateLimitExceeded"...). The code is the server's, never user data.
    #[error("{}", playback_message(.0))]
    Playback(String),

    /// A setting value failed validation against the settings schema.
    #[error("invalid value for setting `{id}`")]
    InvalidSetting {
        /// The schema id of the setting (never a user secret).
        id: String,
    },

    /// The feature needs the Lumara Companion plugin, which this server
    /// doesn't have. Screens normally hide such features instead.
    #[error("This needs the Lumara Companion plugin on your server.")]
    NoCompanion,

    /// A feature was invoked on a platform that does not support it.
    #[error("this feature is not supported on {platform}")]
    Unsupported {
        /// Platform identifier from [`crate::Platform::id`].
        platform: &'static str,
    },
}

impl CoreError {
    /// The UI string catalogue key for this error's message. Placeholders:
    /// `{status}` for [`CoreError::Http`]. Keys never carry server text.
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::EgressBlocked => "error.egress_blocked",
            Self::InvalidAddress => "error.invalid_address",
            Self::InsecureTransport => "error.insecure_transport",
            Self::Network(_) => "error.network",
            Self::Http { .. } => "error.http",
            Self::Unauthorized => "error.unauthorized",
            Self::SessionExpired => "error.session_expired",
            Self::Forbidden => "error.forbidden",
            Self::Decode(_) => "error.decode",
            Self::UnsupportedServer => "error.unsupported_server",
            Self::QuickConnectDisabled => "error.quick_connect_disabled",
            Self::Playback(code) => match code.as_str() {
                "NoCompatibleStream" => "error.playback_no_stream",
                "RateLimitExceeded" => "error.playback_busy",
                _ => "error.playback",
            },
            Self::InvalidSetting { .. } => "error.invalid_setting",
            Self::NoCompanion => "error.no_companion",
            Self::Unsupported { .. } => "error.unsupported",
        }
    }
}

/// Plain-English text for the server's playback error codes.
fn playback_message(code: &str) -> &'static str {
    match code {
        "NoCompatibleStream" => "The server couldn't find a way to play this on this device.",
        "RateLimitExceeded" => "The server is busy converting other videos. Try again in a minute.",
        _ => "The server couldn't start playback.",
    }
}
