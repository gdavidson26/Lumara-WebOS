//! Server-neutral media model.
//!
//! Adapters (Jellyfin now, Emby in Phase 11) translate their API types into
//! these, so screens never see a server-specific DTO. Only fields the UI uses
//! live here; add a field when a screen needs it, not "just in case".

use serde::{Deserialize, Serialize};

/// What kind of item something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    /// A film.
    Movie,
    /// A TV show.
    Series,
    /// A season of a show.
    Season,
    /// An episode.
    Episode,
    /// A music album.
    Album,
    /// A music artist.
    Artist,
    /// A single track.
    Track,
    /// A collection / box set.
    Collection,
    /// A playlist (films, episodes or songs in the viewer's order).
    Playlist,
    /// A person (actor, director...).
    Person,
    /// A live TV channel (plays live).
    Channel,
    /// A programme in the TV guide.
    Program,
    /// A live TV recording.
    Recording,
    /// A folder or library view.
    Folder,
    /// Anything Lumara doesn't model specially yet.
    Other,
}

impl ItemKind {
    /// Whether the item can be played directly (vs. opened to browse).
    pub fn is_playable(self) -> bool {
        matches!(
            self,
            ItemKind::Movie
                | ItemKind::Episode
                | ItemKind::Track
                | ItemKind::Channel
                | ItemKind::Recording
        )
    }
}

/// What a library contains, which decides its icon and default layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryKind {
    /// Films.
    Movies,
    /// TV shows.
    Shows,
    /// Music.
    Music,
    /// Collections / box sets.
    Collections,
    /// Home videos and photos.
    HomeVideos,
    /// Live TV.
    LiveTv,
    /// Anything else (mixed folders, books, playlists).
    Other,
}

/// Which artwork slot an image fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageKind {
    /// Poster (2:3) or album cover / profile photo.
    Primary,
    /// Wide background art (16:9).
    Backdrop,
    /// Transparent title logo (the "clear logo" on hero banners).
    Logo,
    /// 16:9 thumbnail / episode still.
    Thumb,
    /// A chapter's still, by chapter number (from 0).
    Chapter(u32),
}

/// A reference to one image on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    /// Item that owns the image (may differ from the item shown, e.g. an
    /// episode borrowing its series' logo).
    pub item_id: String,
    /// Which slot.
    pub kind: ImageKind,
    /// Cache-busting tag from the server (changes when the image changes).
    pub tag: String,
    /// BlurHash for an instant placeholder, if the server computed one.
    pub blurhash: Option<String>,
}

/// The viewer's state for an item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UserState {
    /// Watched to the end.
    pub played: bool,
    /// Marked as a favorite.
    pub favorite: bool,
    /// Progress 0.0–100.0 for partly watched items.
    pub progress_percent: Option<f64>,
    /// Resume position in seconds.
    pub resume_seconds: Option<u64>,
    /// Unwatched episodes remaining (series/seasons).
    pub unplayed_count: Option<u32>,
}

impl UserState {
    /// Where to go on from, in seconds, if the title was stopped partway.
    ///
    /// `played` doesn't matter: finishing a title clears its place on the
    /// server, so a watched title with a place is one being watched again
    /// (seen on Jellyfin 12: `Played: true` with `PlaybackPositionTicks`).
    /// Every screen asks this one question here, so a card's progress bar and
    /// its page's Play button can't disagree.
    pub fn resume_point(&self) -> Option<u64> {
        self.resume_seconds.filter(|s| *s > 0)
    }
}

/// A user the server lists on its sign-in screen (Jellyfin's "show this user
/// on the login screen" setting). Public information: no token involved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicUser {
    /// User id.
    pub id: String,
    /// User name (what goes in the name field).
    pub name: String,
    /// Whether signing in needs a password.
    pub has_password: bool,
    /// Profile picture tag, if the user set one.
    pub image_tag: Option<String>,
}

/// A person credited on an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    /// Person id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Character name or job.
    pub role: Option<String>,
    /// Photo, if any.
    pub image: Option<ImageRef>,
    /// A guest star (episodes): Spoiler Guard hides these on episodes the
    /// viewer hasn't watched, since a surprise appearance is itself a spoiler.
    #[serde(default)]
    pub guest: bool,
}

/// Where an episode sits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeInfo {
    /// Series id.
    pub series_id: String,
    /// Series name.
    pub series_name: String,
    /// Season number.
    pub season: Option<u32>,
    /// Episode number.
    pub episode: Option<u32>,
    /// Its season's id, to open the right season on the show's page.
    #[serde(default)]
    pub season_id: Option<String>,
}

/// One media item, as screens see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    /// Server-assigned id.
    pub id: String,
    /// Kind.
    pub kind: ItemKind,
    /// Title.
    pub title: String,
    /// Release year (or first-air year).
    pub year: Option<i32>,
    /// Plot / description.
    pub overview: Option<String>,
    /// One-line tagline.
    pub tagline: Option<String>,
    /// Content rating (e.g. "PG-13").
    pub official_rating: Option<String>,
    /// Community rating 0–10.
    pub community_rating: Option<f32>,
    /// Critic rating 0–100.
    pub critic_rating: Option<f32>,
    /// Running time in minutes.
    pub runtime_minutes: Option<u32>,
    /// Genres.
    pub genres: Vec<String>,
    /// Poster / cover.
    pub primary: Option<ImageRef>,
    /// Backdrop.
    pub backdrop: Option<ImageRef>,
    /// Clear logo.
    pub logo: Option<ImageRef>,
    /// Wide thumbnail.
    pub thumb: Option<ImageRef>,
    /// The series poster, for episodes (poster-style cards show this).
    pub series_primary: Option<ImageRef>,
    /// Episode placement, for episodes.
    pub episode: Option<EpisodeInfo>,
    /// Viewer state.
    pub user: UserState,
    /// Cast and crew (detail views only).
    pub people: Vec<Credit>,
    /// Number of children (seasons, episodes, tracks), if known.
    pub child_count: Option<u32>,
    /// Video, audio and subtitle streams of the default version (detail
    /// views of films and episodes only), for format badges.
    #[serde(default)]
    pub streams: Vec<crate::playback::MediaStream>,
    /// Picture width of a film or episode in pixels, for the quality tag on
    /// posters (cheap to ask for in lists, unlike the full stream list).
    #[serde(default)]
    pub width: Option<u32>,
    /// Picture height in pixels.
    #[serde(default)]
    pub height: Option<u32>,
    /// Ids on other sites, for links from the details page (detail views).
    #[serde(default)]
    pub external: ExternalIds,
    /// First release or air date, `YYYY-MM-DD` (detail views).
    #[serde(default)]
    pub premiere: Option<String>,
    /// Studios or networks (detail views, and lists that ask for
    /// [`ItemQuery::taste_fields`]).
    #[serde(default)]
    pub studios: Vec<String>,
    /// Free-form tags. Jellyfin fills these with TMDB keywords ("heist",
    /// "time travel", "based on novel"), which is the closest thing a server
    /// has to moods and themes; the taste engine learns from them (detail
    /// views, and lists that ask for [`ItemQuery::taste_fields`]).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Size of the default version's file in bytes (detail views).
    #[serde(default)]
    pub file_size: Option<u64>,
    /// The server allows this account to delete it (detail views).
    #[serde(default)]
    pub can_delete: bool,
    /// End date, `YYYY-MM-DD`: when a show ended, or a person's date of
    /// death (detail views; a person's birth date is `premiere`).
    #[serde(default)]
    pub end_date: Option<String>,
    /// Places: a person's birthplace, or where a title was made (detail
    /// views).
    #[serde(default)]
    pub places: Vec<String>,
    /// Album, artists and track number, for albums and tracks.
    #[serde(default)]
    pub music: Option<MusicInfo>,
    /// Named points in a film or episode (detail views).
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    /// The files a title comes in when there's more than one (a 4K and a
    /// 1080p copy, a director's cut), in the server's order (detail views).
    #[serde(default)]
    pub versions: Vec<Version>,
}

/// A chapter: a named start point, with a still when the server made one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    /// Start, in seconds from the beginning.
    pub start: f64,
    /// Name ("Chapter 3" when the file doesn't name it).
    pub name: String,
    /// The server's still for it, if chapter images are on for the library.
    pub image: Option<ImageRef>,
}

/// One file of a title that has several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// Media source id, passed back when playing this version.
    pub id: String,
    /// The server's name for it ("1080p", "Director's Cut", "4K HDR").
    pub name: String,
    /// File size in bytes.
    pub size: Option<u64>,
    /// Picture height in pixels, when the server reports the video stream.
    pub height: Option<u32>,
}

/// Where a track or album sits in the music library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicInfo {
    /// The album a track is on.
    pub album_id: Option<String>,
    /// That album's name.
    pub album: Option<String>,
    /// Artists as (id, name): the album artists for an album, the track's
    /// own artists for a track. Ids open the artist's page.
    pub artists: Vec<(String, String)>,
    /// Track number on its disc.
    pub track: Option<u32>,
    /// Disc number, for albums on more than one disc.
    pub disc: Option<u32>,
    /// Length in whole seconds (tracks are too short for minutes).
    pub seconds: Option<u32>,
}

/// An item's ids on public databases.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalIds {
    /// IMDb id, e.g. `tt0468569`.
    pub imdb: Option<String>,
    /// TMDB id (a number).
    pub tmdb: Option<String>,
    /// TVDB id (a number).
    pub tvdb: Option<String>,
}

/// A library (top-level view).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    /// Id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// What it contains.
    pub kind: LibraryKind,
    /// Cover image.
    pub image: Option<ImageRef>,
}

/// A page of results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    /// Items on this page.
    pub items: Vec<T>,
    /// Total across all pages, if the server reported it.
    pub total: Option<u32>,
}

/// Public facts about a server (no sign-in needed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// Stable server id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Version string, e.g. "12.2.0".
    pub version: String,
    /// Product, e.g. "Jellyfin Server".
    pub product: String,
}

/// A signed-in session. The token is secret: it's stored only in the
/// encrypted vault and must never be logged or shown.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Server id.
    pub server_id: String,
    /// User id.
    pub user_id: String,
    /// User display name.
    pub user_name: String,
    /// Device id the token was issued to (sent with every request).
    pub device_id: String,
    /// Access token (secret).
    pub token: String,
}

impl std::fmt::Debug for Session {
    /// Never prints the token, even in debug output.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("server_id", &self.server_id)
            .field("user_id", &self.user_id)
            .field("user_name", &self.user_name)
            .field("device_id", &self.device_id)
            .field("token", &"[redacted]")
            .finish()
    }
}

/// Progress of a Quick Connect sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickConnectCode {
    /// Code the user types into another signed-in device.
    pub code: String,
    /// Secret used to poll and finish sign-in (never shown).
    pub secret: String,
}

/// Search or browse filters for listing items.
///
/// Every filter is optional and they combine (all must match): a library
/// grid sorted by rating, showing only unwatched dramas from the 1990s, is
/// `parent_id` + `sort` + `played: Some(false)` + `genres` + `years`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemQuery {
    /// Restrict to a library or folder.
    pub parent_id: Option<String>,
    /// Restrict to these kinds.
    pub kinds: Vec<ItemKind>,
    /// Free-text search.
    pub search: Option<String>,
    /// Only items marked as favorites.
    pub favorites: bool,
    /// Sort order.
    pub sort: SortOrder,
    /// Flip the sort's natural direction (Z–A, oldest first...).
    pub reverse: bool,
    /// `Some(false)`: only unwatched; `Some(true)`: only watched.
    pub played: Option<bool>,
    /// Only titles with a saved position (started, not finished).
    pub resumable: bool,
    /// Only titles in any of these genres (names, as the server lists them).
    pub genres: Vec<String>,
    /// Only titles released in one of these years.
    pub years: Vec<i32>,
    /// Only titles from any of these studios or networks (names).
    pub studios: Vec<String>,
    /// Only titles this person (actor, director...) worked on.
    pub person_id: Option<String>,
    /// Only albums and tracks by this artist.
    pub artist_id: Option<String>,
    /// Only titles whose sort name starts with this letter; `'#'` means
    /// "starts with a digit or symbol" (the alphabet bar's first entry).
    pub starts_with: Option<char>,
    /// Page offset.
    pub start: u32,
    /// Page size.
    pub limit: u32,
    /// Only these items (e.g. the titles behind the viewer's bookmarks).
    pub ids: Vec<String>,
    /// Also return people, studios and tags for every item. Lists normally
    /// leave them out (people are the bulk of a response); the on-device
    /// taste engine needs them to score its candidate titles.
    pub taste_fields: bool,
}

/// Sort orders the UI offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    /// A–Z by title.
    #[default]
    Title,
    /// Newest additions first.
    DateAdded,
    /// Newest releases first.
    ReleaseDate,
    /// Highest community rating first.
    Rating,
    /// Longest first.
    Runtime,
    /// Most recently watched first.
    DatePlayed,
    /// A different shuffle each time the list loads.
    Random,
}

impl SortOrder {
    /// Every order, in the order the sort menu lists them.
    pub const ALL: [SortOrder; 7] = [
        SortOrder::Title,
        SortOrder::DateAdded,
        SortOrder::ReleaseDate,
        SortOrder::Rating,
        SortOrder::Runtime,
        SortOrder::DatePlayed,
        SortOrder::Random,
    ];
}

/// Values a library's filters can offer, as the server reports them for
/// that library (so the genre list only shows genres it actually has).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterOptions {
    /// Genre names, A–Z.
    pub genres: Vec<String>,
    /// Release years present, newest first.
    pub years: Vec<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watched_title_being_watched_again_can_be_resumed() {
        let at = |played, resume_seconds| {
            UserState {
                played,
                resume_seconds,
                ..UserState::default()
            }
            .resume_point()
        };
        assert_eq!(at(false, Some(600)), Some(600));
        assert_eq!(at(true, Some(600)), Some(600));
        assert_eq!(at(true, None), None);
        assert_eq!(at(false, Some(0)), None);
    }

    #[test]
    fn session_debug_hides_token() {
        let s = Session {
            server_id: "s".into(),
            user_id: "u".into(),
            user_name: "n".into(),
            device_id: "d".into(),
            token: "SECRET".into(),
        };
        assert!(!format!("{s:?}").contains("SECRET"));
    }

    #[test]
    fn playable_kinds() {
        assert!(ItemKind::Movie.is_playable());
        assert!(!ItemKind::Series.is_playable());
    }
}
