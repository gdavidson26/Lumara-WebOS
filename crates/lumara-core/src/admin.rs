//! Server administration views for admins: who is watching right now (and
//! whether it plays directly or the server is converting it, and why), the
//! server's activity log, and messages sent to a viewer's screen.
//!
//! The full admin dashboard adds the submodules: [`system`] (server facts,
//! storage, log files), [`tasks`] (scheduled tasks), [`plugins`]
//! (installed plugins, the catalogue and its repositories) and [`accounts`]
//! (users, devices and API keys), [`plugin_settings`] (other plugins' own
//! settings) and [`companion`] (the Companion plugin's).
//!
//! These come from the media server's own API; nothing here goes through
//! the Companion plugin, so they work on any server. The UI only offers them
//! when [`crate::server::MediaServer::is_admin`] says the signed-in user is
//! an administrator, and the server enforces that on every call anyway.

pub mod accounts;
pub mod companion;
pub mod config;
pub mod libraries;
pub mod plugin_settings;
pub mod plugins;
pub mod system;
pub mod tasks;

/// One playback or idle session on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveSession {
    /// Session id (used to send a message).
    pub id: String,
    /// Who is signed in (empty for unauthenticated sessions).
    pub user_name: String,
    /// App name, e.g. "Jellyfin Web" or "Lumara".
    pub client: String,
    /// Device name, e.g. "Living room TV".
    pub device: String,
    /// What's playing, if anything.
    pub now_playing: Option<NowPlaying>,
    /// The session's app can show a message on screen.
    pub can_message: bool,
}

/// What a session is playing.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlaying {
    /// Item id.
    pub item_id: String,
    /// Title line: "Severance · S1:E3 · Half Loop" or the film title.
    pub title: String,
    /// Position in seconds.
    pub position: f64,
    /// Length in seconds (0 when unknown).
    pub duration: f64,
    /// Paused right now.
    pub paused: bool,
    /// How it reaches the device.
    pub method: PlayMethod,
    /// Why the server converts it (server's reason codes), empty for direct play.
    pub reasons: Vec<String>,
    /// A picture of it: the episode's still, the film's wide picture, or the
    /// album cover.
    pub art: Option<crate::model::ImageRef>,
    /// The picture is square (music).
    pub square_art: bool,
}

/// How a session's media reaches the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMethod {
    /// The file as it is.
    DirectPlay,
    /// Repackaged without re-encoding.
    DirectStream,
    /// Converted by the server.
    Transcode,
    /// The server didn't say.
    Unknown,
}

impl PlayMethod {
    /// From the server's `PlayMethod` string.
    pub fn parse(s: &str) -> Self {
        match s {
            "DirectPlay" => Self::DirectPlay,
            "DirectStream" => Self::DirectStream,
            "Transcode" => Self::Transcode,
            _ => Self::Unknown,
        }
    }
}

/// One line of the server's activity log.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityEntry {
    /// Entry id.
    pub id: i64,
    /// What happened, e.g. "Sam started playing Alien".
    pub name: String,
    /// Extra detail, e.g. an IP address or error text (may be empty).
    pub detail: String,
    /// When, ISO 8601 UTC.
    pub date: String,
    /// How serious it is.
    pub severity: Severity,
}

/// Activity log severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Normal events.
    Info,
    /// Something to look at.
    Warning,
    /// Something failed.
    Error,
}

impl Severity {
    /// From the server's log level name ("Information", "Warning", "Error"...).
    pub fn parse(s: &str) -> Self {
        match s {
            "Warning" => Self::Warning,
            "Error" | "Critical" => Self::Error,
            _ => Self::Info,
        }
    }
}

/// A page of activity entries.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityPage {
    /// Entries, newest first.
    pub entries: Vec<ActivityEntry>,
    /// Total entries on the server.
    pub total: u32,
}

/// Longest message the UI lets an admin send to a screen.
pub const MAX_MESSAGE: usize = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(PlayMethod::parse("Transcode"), PlayMethod::Transcode);
        assert_eq!(PlayMethod::parse("?"), PlayMethod::Unknown);
        assert_eq!(Severity::parse("Critical"), Severity::Error);
        assert_eq!(Severity::parse("Information"), Severity::Info);
    }
}
