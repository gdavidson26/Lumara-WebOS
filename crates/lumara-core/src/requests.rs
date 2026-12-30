//! Requests, discovery, the watchlist, the calendar, downloads and the *arr
//! tools, as the **Lumara Companion** plugin serves them (`/Lumara/Requests`,
//! `/Lumara/Watchlist`, `/Lumara/Calendar`, `/Lumara/Downloads`, `/Lumara/Arr`).
//!
//! The plugin talks to Seerr, Sonarr, Radarr, Lidarr, Bazarr, Prowlarr, Shoko,
//! Jellystat, qBittorrent and SABnzbd on the server; Lumara apps only ever see
//! these shapes, never a service's address or key. Seerr calls run as the
//! viewer's own Seerr account, so Seerr's permissions and limits apply.
//!
//! The plugin's JSON leaves out null fields, so every optional field here
//! defaults. Image fields are addresses relative to the server
//! (`Lumara/Img/...`); [`crate::server::MediaServer::absolute_url`] makes them
//! loadable. They pass through the server, so devices never contact TMDB.

use serde::{Deserialize, Serialize};

/// What the signed-in person can use. Everything is `false` when the plugin
/// or the integration isn't there, so screens simply hide what's missing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RequestFeatures {
    /// Seerr is set up on the server.
    pub seerr: bool,
    /// This person has a Seerr account (requests work for them).
    pub linked: bool,
    /// May request films.
    pub request_movies: bool,
    /// May request shows.
    pub request_tv: bool,
    /// May request films in 4K.
    pub request4k_movies: bool,
    /// May request shows in 4K.
    pub request4k_tv: bool,
    /// May pick quality profile and folder.
    pub advanced: bool,
    /// May approve and decline others' requests.
    pub manage_requests: bool,
    /// May report problems.
    pub create_issues: bool,
    /// May resolve anyone's problem reports.
    pub manage_issues: bool,
    /// The calendar has something to show them.
    pub calendar: bool,
    /// There's a download list for them.
    pub downloads: bool,
    /// They're a Jellyfin admin (the *arr tools).
    pub admin: bool,
    /// Bazarr is set up (admins).
    pub bazarr: bool,
    /// A parental limit applies (search through Seerr is off).
    pub parental_limit: bool,
    /// The server requests next seasons automatically.
    pub auto_request_seasons: bool,
    /// The server requests the next film in a collection.
    pub auto_request_movies: bool,
    /// This person switched auto-requests off for themselves.
    pub auto_request_opt_out: bool,
}

impl RequestFeatures {
    /// Seerr works for this person: discovery and requesting.
    pub fn can_discover(&self) -> bool {
        self.seerr && self.linked
    }

    /// Whether the Requests screen has any tab for them.
    pub fn has_requests_screen(&self) -> bool {
        self.can_discover() || self.calendar || self.downloads
    }
}

/// A title's status in the library, as Seerr tracks it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaStatus {
    /// Not requested, not in the library.
    #[default]
    Unknown,
    /// Requested, waiting for approval.
    Pending,
    /// Approved: the download apps are looking for it or fetching it.
    Processing,
    /// Some seasons are in the library.
    Partial,
    /// In the library.
    Available,
    /// The admin blocked requests for it.
    Blocked,
    /// Was in the library and was removed.
    Deleted,
}

impl MediaStatus {
    /// Whether it can be requested (again).
    pub fn requestable(self) -> bool {
        matches!(self, MediaStatus::Unknown | MediaStatus::Deleted)
    }
}

/// One title in a discovery row or Seerr search.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DiscoverItem {
    /// "movie" or "tv".
    pub media_type: String,
    /// TMDB id.
    pub tmdb_id: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// Release or first-air year.
    #[serde(default)]
    pub year: Option<i32>,
    /// Synopsis.
    #[serde(default)]
    pub overview: String,
    /// Poster address (relative to the server).
    #[serde(default)]
    pub poster: Option<String>,
    /// Backdrop address (relative to the server).
    #[serde(default)]
    pub backdrop: Option<String>,
    /// Library status.
    #[serde(default)]
    pub status: MediaStatus,
    /// Status of the 4K copy.
    #[serde(default)]
    pub status4k: MediaStatus,
    /// Jellyfin item id when it's in the library (and visible to them).
    #[serde(default)]
    pub item_id: Option<String>,
    /// TMDB vote average, 0-10.
    #[serde(default)]
    pub vote: Option<f64>,
}

impl DiscoverItem {
    /// Whether this is a show.
    pub fn is_tv(&self) -> bool {
        self.media_type == "tv"
    }

    /// Whether the library already has it (fully or partly).
    pub fn in_library(&self) -> bool {
        self.item_id.is_some() || matches!(self.status, MediaStatus::Available)
    }
}

/// A page of discovery results.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DiscoverPage {
    /// Page number (1-based).
    pub page: u32,
    /// Total pages.
    pub total_pages: u32,
    /// The titles.
    pub results: Vec<DiscoverItem>,
}

/// A genre to browse, with a backdrop for its tile.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BrowseOption {
    /// TMDB id of the genre, network or studio.
    pub id: u64,
    /// Name.
    pub name: String,
    /// A genre's backdrop, or a network's or studio's logo (signed plugin address).
    #[serde(default)]
    pub backdrop: Option<String>,
}

/// A season of a show from Seerr.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SeasonInfo {
    /// Season number (0 = specials).
    pub number: u32,
    /// Name.
    #[serde(default)]
    pub name: String,
    /// Episode count.
    #[serde(default)]
    pub episodes: u32,
    /// First air date (yyyy-MM-dd).
    #[serde(default)]
    pub air_date: Option<String>,
    /// Library status.
    #[serde(default)]
    pub status: MediaStatus,
    /// 4K status.
    #[serde(default)]
    pub status4k: MediaStatus,
    /// An open request covers it.
    #[serde(default)]
    pub requested: bool,
}

impl SeasonInfo {
    /// Whether this season can be asked for now.
    pub fn requestable(&self) -> bool {
        self.number > 0 && self.episodes > 0 && !self.requested && self.status.requestable()
    }
}

/// Someone in a title's cast (from TMDB through Seerr).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CastMember {
    /// Name.
    pub name: String,
    /// Character.
    #[serde(default)]
    pub role: String,
    /// Photo address.
    #[serde(default)]
    pub photo: Option<String>,
}

/// A title page from Seerr: details, seasons, requests and what can be asked for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TitleDetails {
    /// The fields shared with discovery cards.
    pub item: DiscoverItem,
    /// Tagline.
    #[serde(default)]
    pub tagline: String,
    /// Genres.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Runtime in minutes (episode length for shows).
    #[serde(default)]
    pub runtime: Option<u32>,
    /// Release or first-air date (yyyy-MM-dd).
    #[serde(default)]
    pub date: Option<String>,
    /// US certification.
    #[serde(default)]
    pub certification: Option<String>,
    /// Studios or networks.
    #[serde(default)]
    pub companies: Vec<String>,
    /// The same studios or networks with ids and logos, for links to everything
    /// else from them (plugins before 1.1 leave this out).
    #[serde(default)]
    pub company_links: Vec<BrowseOption>,
    /// Seasons (shows).
    #[serde(default)]
    pub seasons: Vec<SeasonInfo>,
    /// Top-billed cast.
    #[serde(default)]
    pub cast: Vec<CastMember>,
    /// TMDB collection id (films).
    #[serde(default)]
    pub collection_id: Option<u64>,
    /// Collection name.
    #[serde(default)]
    pub collection_name: Option<String>,
    /// This person can request it now.
    #[serde(default)]
    pub can_request: bool,
    /// This person can request a 4K copy.
    #[serde(default)]
    pub can_request4k: bool,
    /// Open requests for it.
    #[serde(default)]
    pub requests: Vec<RequestInfo>,
    /// It's on their watchlist.
    #[serde(default)]
    pub on_watchlist: bool,
    /// Seerr's media id (problem reports need it).
    #[serde(default)]
    pub media_id: Option<u64>,
    /// Open problem reports.
    #[serde(default)]
    pub open_issues: u32,
    /// Download progress 0-1, while downloading.
    #[serde(default)]
    pub progress: Option<f64>,
}

impl TitleDetails {
    /// Seasons that can be requested now.
    pub fn requestable_seasons(&self) -> Vec<u32> {
        self.seasons
            .iter()
            .filter(|s| s.requestable())
            .map(|s| s.number)
            .collect()
    }
}

/// The state of a request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestStatus {
    /// Waiting for approval.
    #[default]
    Pending,
    /// Approved; being found and downloaded.
    Approved,
    /// Declined.
    Declined,
    /// Sending it to Radarr/Sonarr failed.
    Failed,
    /// Done.
    Completed,
}

/// Which release a [`ReleaseDate`] is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseKind {
    /// In cinemas.
    Cinema,
    /// To buy, rent or stream: the copy a film request waits for.
    Digital,
    /// On disc, when no digital date is known.
    Disc,
    /// The next episode.
    Episode,
    /// Not said which. Also what a newer plugin may add.
    #[default]
    #[serde(other)]
    Release,
}

/// When a requested title comes out, from Radarr, Sonarr or Seerr.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ReleaseDate {
    /// "yyyy-MM-dd", or ISO 8601 UTC when the time is known (episodes).
    pub date: String,
    /// Which release.
    #[serde(default)]
    pub kind: ReleaseKind,
}

/// A Seerr request.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RequestInfo {
    /// Seerr request id.
    pub id: u64,
    /// Request state.
    #[serde(default)]
    pub status: RequestStatus,
    /// The title's library status.
    #[serde(default)]
    pub media_status: MediaStatus,
    /// A 4K request.
    #[serde(default)]
    pub is4k: bool,
    /// "movie" or "tv".
    #[serde(default)]
    pub media_type: String,
    /// TMDB id.
    #[serde(default)]
    pub tmdb_id: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// Year.
    #[serde(default)]
    pub year: Option<i32>,
    /// Poster address.
    #[serde(default)]
    pub poster: Option<String>,
    /// Requested seasons (shows).
    #[serde(default)]
    pub seasons: Vec<u32>,
    /// Who asked.
    #[serde(default)]
    pub requested_by: String,
    /// The signed-in person asked.
    #[serde(default)]
    pub mine: bool,
    /// When (ISO 8601 UTC).
    #[serde(default)]
    pub created: String,
    /// The signed-in person may approve or decline it.
    #[serde(default)]
    pub can_approve: bool,
    /// The signed-in person may withdraw it.
    #[serde(default)]
    pub can_cancel: bool,
    /// Library item once it's in.
    #[serde(default)]
    pub item_id: Option<String>,
    /// Download progress 0-1.
    #[serde(default)]
    pub progress: Option<f64>,
    /// Estimated completion (ISO 8601 UTC).
    #[serde(default)]
    pub eta: Option<String>,
    /// When it comes out, while it isn't in the library: a film's cinema and
    /// digital dates, or the next episode (plugin 1.3.0 and older don't say).
    #[serde(default)]
    pub releases: Vec<ReleaseDate>,
}

/// A page of requests.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RequestPage {
    /// Page (1-based).
    pub page: u32,
    /// Total pages.
    pub total_pages: u32,
    /// The requests.
    pub results: Vec<RequestInfo>,
}

/// One half of a request quota.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct QuotaPart {
    /// Requests allowed per period; 0 = unlimited.
    pub limit: u32,
    /// Period length in days.
    pub days: u32,
    /// Used in the current period.
    pub used: u32,
    /// Left, when limited.
    pub remaining: Option<u32>,
    /// None left.
    pub restricted: bool,
}

impl QuotaPart {
    /// Whether a limit applies at all.
    pub fn limited(&self) -> bool {
        self.limit > 0
    }
}

/// Film and show request quotas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct QuotaInfo {
    /// Films.
    pub movie: QuotaPart,
    /// Shows (counted in seasons).
    pub tv: QuotaPart,
}

/// A quality profile for an advanced request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ProfileOption {
    /// Profile id.
    pub id: u64,
    /// Name.
    pub name: String,
}

/// A Radarr/Sonarr server an advanced request can go to.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ServerOption {
    /// Seerr's id for the server.
    pub id: u64,
    /// Name.
    pub name: String,
    /// The 4K server.
    #[serde(default)]
    pub is4k: bool,
    /// Seerr's default.
    #[serde(default)]
    pub is_default: bool,
    /// Quality profiles.
    #[serde(default)]
    pub profiles: Vec<ProfileOption>,
    /// Folders.
    #[serde(default)]
    pub root_folders: Vec<String>,
    /// Default profile.
    #[serde(default)]
    pub default_profile_id: Option<u64>,
    /// Default folder.
    #[serde(default)]
    pub default_root_folder: Option<String>,
}

/// A new request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct NewRequest {
    /// "movie" or "tv".
    pub media_type: String,
    /// TMDB id.
    pub tmdb_id: u64,
    /// Seasons to request; empty = all.
    pub seasons: Vec<u32>,
    /// The 4K copy.
    pub is4k: bool,
    /// Advanced: server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_id: Option<u64>,
    /// Advanced: profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<u64>,
    /// Advanced: folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_folder: Option<String>,
}

/// The outcome of a write, with a message for the person.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WriteResult {
    /// It worked.
    pub ok: bool,
    /// What happened, in plain English (from the plugin).
    #[serde(default)]
    pub message: String,
}

/// Kinds of problem a person can report.
pub const ISSUE_TYPES: [&str; 4] = ["video", "audio", "subtitles", "other"];

/// Longest problem report or comment the plugin accepts.
pub const MAX_ISSUE_TEXT: usize = 1000;

/// A problem report.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct IssueInfo {
    /// Seerr issue id.
    pub id: u64,
    /// "video", "audio", "subtitles" or "other".
    #[serde(rename = "Type", default)]
    pub kind: String,
    /// "open" or "resolved".
    #[serde(default)]
    pub status: String,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// "movie" or "tv".
    #[serde(default)]
    pub media_type: String,
    /// TMDB id.
    #[serde(default)]
    pub tmdb_id: u64,
    /// Poster address.
    #[serde(default)]
    pub poster: Option<String>,
    /// Season (0 = whole show).
    #[serde(default)]
    pub season: u32,
    /// Episode (0 = whole season).
    #[serde(default)]
    pub episode: u32,
    /// Who reported it.
    #[serde(default)]
    pub created_by: String,
    /// When (ISO 8601 UTC).
    #[serde(default)]
    pub created: String,
    /// Comments, oldest first (the first is the report itself).
    #[serde(default)]
    pub comments: Vec<IssueComment>,
    /// The signed-in person can resolve or reopen it.
    #[serde(default)]
    pub can_manage: bool,
    /// Library item.
    #[serde(default)]
    pub item_id: Option<String>,
}

impl IssueInfo {
    /// Whether it's still open.
    pub fn is_open(&self) -> bool {
        self.status != "resolved"
    }
}

/// A comment on a problem report.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct IssueComment {
    /// Who wrote it.
    #[serde(default)]
    pub user: String,
    /// Text.
    #[serde(default)]
    pub message: String,
    /// When (ISO 8601 UTC).
    #[serde(default)]
    pub created: String,
}

/// A page of problem reports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct IssuePage {
    /// Page (1-based).
    pub page: u32,
    /// Total pages.
    pub total_pages: u32,
    /// The reports.
    pub results: Vec<IssueInfo>,
}

/// A new problem report: for a library item, or a TMDB title.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct NewIssue {
    /// Library item (film, show, season or episode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// "movie" or "tv" (without an item).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    /// TMDB id (without an item).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tmdb_id: Option<u64>,
    /// One of [`ISSUE_TYPES`].
    #[serde(rename = "Type")]
    pub kind: String,
    /// What's wrong.
    pub message: String,
    /// Season (0 = all).
    pub season: u32,
    /// Episode (0 = all).
    pub episode: u32,
}

/// A watchlist title.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WatchlistItem {
    /// "movie" or "tv".
    pub media_type: String,
    /// TMDB id.
    pub tmdb_id: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// Year.
    #[serde(default)]
    pub year: Option<i32>,
    /// Poster address (titles not in the library).
    #[serde(default)]
    pub poster: Option<String>,
    /// Library item when it's in the library.
    #[serde(default)]
    pub item_id: Option<String>,
    /// Seerr status.
    #[serde(default)]
    pub status: MediaStatus,
    /// When it was added (ISO 8601 UTC).
    #[serde(default)]
    pub added: String,
}

/// One thing coming out on a day.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CalendarEntry {
    /// Stable id.
    pub id: String,
    /// When (ISO 8601 UTC); midnight UTC for date-only entries.
    pub date: String,
    /// Only the date is known (film releases, albums, anime).
    #[serde(default)]
    pub all_day: bool,
    /// "episode", "movie" or "album".
    #[serde(default)]
    pub kind: String,
    /// "sonarr", "radarr", "lidarr" or "shoko".
    #[serde(default)]
    pub source: String,
    /// Show, film or artist.
    #[serde(default)]
    pub title: String,
    /// Episode or album title.
    #[serde(default)]
    pub subtitle: String,
    /// Season.
    #[serde(default)]
    pub season: Option<u32>,
    /// Episode.
    #[serde(default)]
    pub episode: Option<u32>,
    /// "airing", "cinema", "digital", "physical" or "album".
    #[serde(default)]
    pub release: String,
    /// Already downloaded.
    #[serde(default)]
    pub has_file: bool,
    /// Poster address.
    #[serde(default)]
    pub poster: Option<String>,
    /// Library item (show or film).
    #[serde(default)]
    pub item_id: Option<String>,
}

/// One download.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DownloadItem {
    /// Stable id.
    pub id: String,
    /// "sonarr", "radarr", "lidarr", "qbittorrent" or "sabnzbd".
    #[serde(default)]
    pub source: String,
    /// Show, film, artist or file name.
    #[serde(default)]
    pub title: String,
    /// What exactly ("S2 E4", album).
    #[serde(default)]
    pub detail: String,
    /// 0-1.
    #[serde(default)]
    pub progress: f64,
    /// Bytes.
    #[serde(default)]
    pub size: u64,
    /// Bytes left.
    #[serde(default)]
    pub size_left: u64,
    /// Seconds left.
    #[serde(default)]
    pub seconds_left: Option<u64>,
    /// "downloading", "queued", "paused", "importing", "warning", "failed", "completed".
    #[serde(default)]
    pub status: String,
    /// Why it's stuck (admins).
    #[serde(default)]
    pub message: Option<String>,
    /// Bytes per second (download clients).
    #[serde(default)]
    pub speed: Option<u64>,
    /// Poster address.
    #[serde(default)]
    pub poster: Option<String>,
    /// "movie", "tv", "music" or "other".
    #[serde(default)]
    pub media_type: String,
    /// Library item.
    #[serde(default)]
    pub item_id: Option<String>,
}

/// The download list.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Downloads {
    /// Downloads, active first.
    pub items: Vec<DownloadItem>,
    /// Combined speed, bytes per second (admins).
    pub speed: Option<u64>,
    /// The whole queue (admins), not just the viewer's requests.
    pub everything: bool,
}

/// A link to one of the apps (admins).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AppLink {
    /// App name.
    pub name: String,
    /// Address.
    pub url: String,
}

/// Bazarr's view of a title.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BazarrInfo {
    /// Missing subtitle languages.
    pub missing: Vec<String>,
    /// Link to the title in Bazarr.
    pub link: Option<String>,
}

/// What Radarr or Sonarr (and Bazarr) know about a library title. Admins only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ArrItemInfo {
    /// "radarr" or "sonarr".
    pub service: String,
    /// Monitored.
    pub monitored: bool,
    /// Quality profile.
    pub profile: String,
    /// Size on disk, bytes.
    pub size_on_disk: u64,
    /// File status ("Bluray-1080p", "12 of 20 episodes", "Missing").
    pub files: String,
    /// Tags.
    pub tags: Vec<String>,
    /// Links to the apps.
    pub links: Vec<AppLink>,
    /// Bazarr's status.
    pub bazarr: Option<BazarrInfo>,
}

/// A problem an app reports.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HealthIssue {
    /// "error", "warning" or "notice".
    pub level: String,
    /// The app's message.
    pub message: String,
}

/// One app's health.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ServiceHealth {
    /// App name.
    pub service: String,
    /// Answered.
    pub reachable: bool,
    /// Version.
    pub version: String,
    /// Problems.
    pub issues: Vec<HealthIssue>,
    /// Indexer count (Prowlarr).
    pub indexers: Option<u32>,
    /// Failing indexers (Prowlarr).
    pub failing_indexers: Vec<String>,
}

/// A play count.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayCount {
    /// Title or person.
    pub name: String,
    /// Plays.
    pub plays: u64,
}

/// Jellystat's most-watched lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WatchStats {
    /// Period length in days.
    pub days: u32,
    /// Films.
    pub movies: Vec<PlayCount>,
    /// Shows.
    pub series: Vec<PlayCount>,
    /// Music.
    pub music: Vec<PlayCount>,
    /// People.
    pub users: Vec<PlayCount>,
}

/// A Jellyfin user next to their Seerr account (admins).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SeerrUserAudit {
    /// Jellyfin user id.
    pub user_id: String,
    /// Jellyfin name.
    pub name: String,
    /// Jellyfin admin.
    pub jellyfin_admin: bool,
    /// Disabled in Jellyfin.
    pub disabled: bool,
    /// Has a parental limit.
    pub parental_limit: bool,
    /// Has a Seerr account.
    pub linked: bool,
    /// Seerr display name.
    pub seerr_name: Option<String>,
    /// Number of Seerr requests.
    pub requests: u32,
    /// Seerr permissions in plain English.
    pub permissions: Vec<String>,
    /// Things worth an admin's attention.
    pub warnings: Vec<String>,
}

/// The result of copying *arr tags.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TagSyncResult {
    /// The run finished.
    pub ok: bool,
    /// Titles matched.
    pub matched: u32,
    /// Titles changed.
    pub changed: u32,
    /// Summary.
    pub message: String,
}

/// Splits "Dune 1984" / "Dune (1984)" into the text and year, the way the
/// plugin's search does. Used to explain results ("Showing 1984 titles").
pub fn split_year(query: &str) -> (String, Option<i32>) {
    let q = query.trim();
    if let Some((text, last)) = q.rsplit_once(' ') {
        let digits = last.trim_start_matches('(').trim_end_matches(')');
        if digits.len() == 4
            && let Ok(year) = digits.parse::<i32>()
            && (1900..2100).contains(&year)
            && !text.trim().is_empty()
        {
            return (text.trim().to_string(), Some(year));
        }
    }
    (q.to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_parse_and_default() {
        let f: RequestFeatures = serde_json::from_str(
            r#"{"Seerr":true,"Linked":true,"RequestMovies":true,"Calendar":true,"Request4kMovies":true}"#,
        )
        .unwrap();
        assert!(f.can_discover() && f.has_requests_screen() && f.request4k_movies);
        let none: RequestFeatures = serde_json::from_str("{}").unwrap();
        assert!(!none.has_requests_screen());
    }

    #[test]
    fn title_details_parse_with_nulls_left_out() {
        let d: TitleDetails = serde_json::from_str(
            r#"{"Item":{"MediaType":"tv","TmdbId":95396,"Title":"Severance","Year":2022,"Overview":"","Status":"partial","Status4k":"unknown","ItemId":"abc"},
                "Seasons":[{"Number":0,"Name":"Specials","Episodes":2,"Status":"unknown","Status4k":"unknown","Requested":false},
                           {"Number":1,"Name":"Season 1","Episodes":9,"Status":"available","Status4k":"unknown","Requested":false},
                           {"Number":2,"Name":"Season 2","Episodes":10,"Status":"unknown","Status4k":"unknown","Requested":true},
                           {"Number":3,"Name":"Season 3","Episodes":8,"Status":"unknown","Status4k":"unknown","Requested":false}],
                "CanRequest":true,"Requests":[]}"#,
        )
        .unwrap();
        assert_eq!(d.item.status, MediaStatus::Partial);
        assert!(d.item.in_library());
        assert_eq!(d.requestable_seasons(), vec![3]);
    }

    #[test]
    fn a_request_may_come_with_its_release_dates() {
        let r: RequestInfo = serde_json::from_str(
            r#"{"Id":1,"Status":"approved","Releases":[{"Date":"2026-12-04","Kind":"cinema"},{"Date":"2027-02-09","Kind":"digital"}]}"#,
        )
        .unwrap();
        let kinds: Vec<_> = r.releases.iter().map(|d| d.kind).collect();
        assert_eq!(kinds, [ReleaseKind::Cinema, ReleaseKind::Digital]);
        assert_eq!(r.releases[1].date, "2027-02-09");
        // An older plugin, one that knows no date, and a kind from a newer one.
        for none in [r#"{"Id":1}"#, r#"{"Id":1,"Releases":[]}"#] {
            let r: RequestInfo = serde_json::from_str(none).unwrap();
            assert!(r.releases.is_empty());
        }
        let r: ReleaseDate =
            serde_json::from_str(r#"{"Date":"2027-02-09","Kind":"hologram"}"#).unwrap();
        assert_eq!(r.kind, ReleaseKind::Release);
    }

    #[test]
    fn new_request_skips_unset_advanced_fields() {
        let r = NewRequest {
            media_type: "movie".into(),
            tmdb_id: 1,
            ..Default::default()
        };
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"TmdbId\":1") && !json.contains("ProfileId"));
    }

    #[test]
    fn issue_kind_uses_type_field() {
        let i: IssueInfo = serde_json::from_str(r#"{"Id":2,"Type":"audio","Status":"open","Comments":[{"User":"Sam","Message":"x","Created":""}]}"#).unwrap();
        assert_eq!(i.kind, "audio");
        assert!(i.is_open());
        let n = serde_json::to_string(&NewIssue {
            kind: "video".into(),
            message: "m".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(n.contains("\"Type\":\"video\"") && !n.contains("ItemId"));
    }

    #[test]
    fn year_split_matches_plugin() {
        assert_eq!(split_year("Dune 1984"), ("Dune".into(), Some(1984)));
        assert_eq!(split_year("Dune (2021)"), ("Dune".into(), Some(2021)));
        assert_eq!(split_year("1917"), ("1917".into(), None));
        assert_eq!(split_year("Alien"), ("Alien".into(), None));
    }
}
