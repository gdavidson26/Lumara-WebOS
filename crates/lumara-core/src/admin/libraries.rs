//! # Libraries: folders, per-library options and scanning (admins)
//!
//! The types and rules behind the Server screen's Libraries tab, and the
//! [`LibraryAdmin`] trait a server adapter implements to provide them. It's
//! reached through
//! [`MediaServer::library_admin`](crate::server::MediaServer::library_admin),
//! the same way as [`crate::admin::accounts`].
//!
//! **Options are saved whole.** Jellyfin replaces a library's whole
//! `LibraryOptions` on every save, so [`LibraryOptions`] (and each
//! [`TypeOptions`]) keeps every field Lumara doesn't edit in `extra` and
//! writes it back unchanged, like `AccountPolicy`.
//!
//! **Providers come from the server.** Which metadata downloaders, image
//! sources, NFO savers, subtitle and lyric downloaders and media segment
//! providers exist depends on the server's plugins, so the server lists them
//! (`/Libraries/AvailableOptions`, [`AvailableOptions`]) and the library's
//! options say which are on and in what order. [`ordered_choices`] merges the
//! two the way the standard dashboard does: the library's order first,
//! providers it doesn't mention after, in the server's order. Jellyfin stores
//! some lists as "these are on" (metadata and image fetchers, NFO savers) and
//! others as "these are off" (subtitle, lyric and segment providers); the
//! getters and setters here hide that difference.
//!
//! **Files are never touched.** Removing a library or one of its folders only
//! stops the server from showing it; the media files stay where they are.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::CoreResult;
use crate::http::BoxFuture;

/// What a library holds. Decides which kinds of titles the server looks for
/// and which options apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryKind {
    /// Films.
    Movies,
    /// Shows, seasons and episodes.
    Shows,
    /// Music (albums, artists, tracks).
    Music,
    /// Music videos.
    MusicVideos,
    /// Home videos and photos.
    HomeVideos,
    /// Books and audiobooks.
    Books,
    /// Films and shows mixed in the same folders.
    Mixed,
    /// Something else the server reports (e.g. its own collections folder),
    /// kept as the server's word for it. Not offered when adding a library.
    Other(String),
}

impl LibraryKind {
    /// The kinds an admin can choose when adding a library, in the order the
    /// UI offers them.
    pub const CREATABLE: [LibraryKind; 7] = [
        LibraryKind::Movies,
        LibraryKind::Shows,
        LibraryKind::Music,
        LibraryKind::MusicVideos,
        LibraryKind::HomeVideos,
        LibraryKind::Books,
        LibraryKind::Mixed,
    ];

    /// Jellyfin's `CollectionTypeOptions` word.
    pub fn api(&self) -> &str {
        match self {
            Self::Movies => "movies",
            Self::Shows => "tvshows",
            Self::Music => "music",
            Self::MusicVideos => "musicvideos",
            Self::HomeVideos => "homevideos",
            Self::Books => "books",
            Self::Mixed => "mixed",
            Self::Other(s) => s,
        }
    }

    /// From Jellyfin's word. Libraries created as "mixed" come back with no
    /// collection type at all.
    pub fn from_api(s: Option<&str>) -> Self {
        match s.unwrap_or("") {
            "movies" => Self::Movies,
            "tvshows" => Self::Shows,
            "music" => Self::Music,
            "musicvideos" => Self::MusicVideos,
            "homevideos" => Self::HomeVideos,
            "books" => Self::Books,
            "" | "mixed" => Self::Mixed,
            other => Self::Other(other.to_string()),
        }
    }

    /// The library can hold photos (Jellyfin's "Enable photos" option only
    /// does anything for these kinds).
    pub fn has_photos(&self) -> bool {
        matches!(self, Self::HomeVideos | Self::Mixed)
    }

    /// Video libraries (chapter images, trickplay, subtitles, embedded titles).
    pub fn is_video(&self) -> bool {
        matches!(
            self,
            Self::Movies | Self::Shows | Self::MusicVideos | Self::HomeVideos | Self::Mixed
        )
    }
}

/// One library, as the Libraries tab lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryFolder {
    /// The library's name (also how Jellyfin addresses it in most calls).
    pub name: String,
    /// The library's item id (for scanning and its picture).
    pub item_id: String,
    /// What it holds.
    pub kind: LibraryKind,
    /// The folders on the server's disk it reads from.
    pub locations: Vec<String>,
    /// Its options. `None` while the server is still registering it (just
    /// after it was added or renamed): there's nothing safe to edit yet.
    pub options: Option<LibraryOptions>,
    /// Scan progress (0 to 100) while the server is scanning it.
    pub scanning: Option<f64>,
}

/// How a library's embedded subtitles are offered (Jellyfin's
/// `EmbeddedSubtitleOptions`).
pub const EMBEDDED_SUBTITLES: [&str; 4] = ["AllowAll", "AllowText", "AllowImage", "AllowNone"];

/// Automatic metadata refresh intervals the UI offers, in days (0 = never).
pub const REFRESH_DAYS: [i32; 6] = [0, 7, 14, 30, 60, 90];

/// Per-library options, as Jellyfin's `LibraryOptions`. Only the fields
/// Lumara's editor shows are typed; everything else rides along in `extra`
/// (see the module notes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LibraryOptions {
    /// Notice new and changed files straight away instead of at the next
    /// scheduled scan.
    #[serde(default)]
    pub enable_realtime_monitor: bool,
    /// Show photos (home videos and mixed libraries).
    #[serde(default)]
    pub enable_photos: bool,
    /// Metadata language for this library ("en"), `None` = server default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_metadata_language: Option<String>,
    /// Metadata country ("US"), `None` = server default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_country_code: Option<String>,
    /// Refresh metadata from the internet every this many days (0 = never).
    #[serde(default)]
    pub automatic_refresh_interval_days: i32,
    /// Save artwork into the media folders.
    #[serde(default)]
    pub save_local_metadata: bool,
    /// Metadata savers that are on (e.g. "Nfo").
    #[serde(default)]
    pub metadata_savers: Vec<String>,
    /// Make chapter images.
    #[serde(default)]
    pub enable_chapter_image_extraction: bool,
    /// ...during the library scan (otherwise in a nightly task).
    #[serde(default)]
    pub extract_chapter_images_during_library_scan: bool,
    /// Make trickplay (scrubbing preview) images.
    #[serde(default)]
    pub enable_trickplay_image_extraction: bool,
    /// ...during the library scan (otherwise in a nightly task).
    #[serde(default)]
    pub extract_trickplay_images_during_library_scan: bool,
    /// Keep trickplay images next to the media instead of in the server's
    /// own folders.
    #[serde(default)]
    pub save_trickplay_with_media: bool,
    /// Use the title stored inside the file when there's no other metadata.
    #[serde(default)]
    pub enable_embedded_titles: bool,
    /// Same, for extras.
    #[serde(default)]
    pub enable_embedded_extras_titles: bool,
    /// Use episode details stored inside the file.
    #[serde(default)]
    pub enable_embedded_episode_infos: bool,
    /// Merge a show spread over several folders into one.
    #[serde(default)]
    pub enable_automatic_series_grouping: bool,
    /// What season 0 is called ("Specials").
    #[serde(default)]
    pub season_zero_display_name: String,
    /// Put films into their collections automatically (movies).
    #[serde(default)]
    pub automatically_add_to_collection: bool,
    /// Which embedded subtitles are offered, one of [`EMBEDDED_SUBTITLES`].
    #[serde(default = "allow_all")]
    pub allow_embedded_subtitles: String,
    /// Languages to download subtitles in (three-letter codes).
    #[serde(default)]
    pub subtitle_download_languages: Vec<String>,
    /// Subtitle downloaders that are off.
    #[serde(default)]
    pub disabled_subtitle_fetchers: Vec<String>,
    /// Subtitle downloaders in order of preference.
    #[serde(default)]
    pub subtitle_fetcher_order: Vec<String>,
    /// Don't download when the file already has subtitles.
    #[serde(default)]
    pub skip_subtitles_if_embedded_subtitles_present: bool,
    /// Don't download when the audio is already in that language.
    #[serde(default)]
    pub skip_subtitles_if_audio_track_matches: bool,
    /// Only download subtitles made for this exact file.
    #[serde(default)]
    pub require_perfect_subtitle_match: bool,
    /// Save downloaded subtitles next to the media.
    #[serde(default)]
    pub save_subtitles_with_media: bool,
    /// Measure loudness so tracks play at the same volume (music).
    #[serde(rename = "EnableLUFSScan", default)]
    pub enable_lufs_scan: bool,
    /// Lyric downloaders that are off.
    #[serde(default)]
    pub disabled_lyric_fetchers: Vec<String>,
    /// Lyric downloaders in order of preference.
    #[serde(default)]
    pub lyric_fetcher_order: Vec<String>,
    /// Save downloaded lyrics next to the music.
    #[serde(default)]
    pub save_lyrics_with_media: bool,
    /// Media segment providers (intro/credits detection) that are off.
    #[serde(default)]
    pub disabled_media_segment_providers: Vec<String>,
    /// Media segment providers in order of preference.
    #[serde(default)]
    pub media_segment_provider_order: Vec<String>,
    /// Per item type: which metadata and image sources are on.
    #[serde(default)]
    pub type_options: Vec<TypeOptions>,
    /// Fields Lumara doesn't edit (PathInfos, readers, tag delimiters, ...).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn allow_all() -> String {
    "AllowAll".into()
}

/// One item type's sources inside a library (Jellyfin's `TypeOptions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TypeOptions {
    /// Item type, e.g. "Movie", "Series", "Episode", "MusicAlbum".
    #[serde(rename = "Type", default)]
    pub type_name: String,
    /// Metadata downloaders that are on, in order.
    #[serde(default)]
    pub metadata_fetchers: Vec<String>,
    /// Every metadata downloader, in order.
    #[serde(default)]
    pub metadata_fetcher_order: Vec<String>,
    /// Image sources that are on, in order.
    #[serde(default)]
    pub image_fetchers: Vec<String>,
    /// Every image source, in order.
    #[serde(default)]
    pub image_fetcher_order: Vec<String>,
    /// Fields Lumara doesn't edit (image limits, similar-item providers).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One provider the server offers, and whether it's on for new libraries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    /// The provider's name ("TheMovieDb", "Nfo", "Open Subtitles").
    pub name: String,
    /// On by default in a new library.
    pub default_enabled: bool,
}

/// The sources the server offers for one item type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableType {
    /// Item type, e.g. "Movie".
    pub type_name: String,
    /// Metadata downloaders.
    pub metadata: Vec<ProviderInfo>,
    /// Image sources.
    pub images: Vec<ProviderInfo>,
}

/// Every provider the server offers for one kind of library.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AvailableOptions {
    /// Metadata savers (NFO files).
    pub savers: Vec<ProviderInfo>,
    /// Subtitle downloaders (from plugins).
    pub subtitles: Vec<ProviderInfo>,
    /// Lyric downloaders.
    pub lyrics: Vec<ProviderInfo>,
    /// Media segment providers (intro and credits detection plugins).
    pub segments: Vec<ProviderInfo>,
    /// Per item type.
    pub types: Vec<AvailableType>,
}

/// One row of an ordered on/off list: a provider and whether it's on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Provider name.
    pub name: String,
    /// On.
    pub on: bool,
}

/// The rows for `available`, in the library's `order` (providers it doesn't
/// mention follow in the server's order), each on when `on` says so. This is
/// how the standard dashboard orders them too.
pub fn ordered_choices(
    available: &[ProviderInfo],
    order: &[String],
    on: impl Fn(&ProviderInfo) -> bool,
) -> Vec<Choice> {
    let rank = |name: &str| order.iter().position(|o| o == name).unwrap_or(usize::MAX);
    let mut list: Vec<(usize, usize, &ProviderInfo)> = available
        .iter()
        .enumerate()
        .map(|(i, p)| (rank(&p.name), i, p))
        .collect();
    list.sort_by_key(|(r, i, _)| (*r, *i));
    list.into_iter()
        .map(|(_, _, p)| Choice {
            name: p.name.clone(),
            on: on(p),
        })
        .collect()
}

fn names(list: &[Choice]) -> Vec<String> {
    list.iter().map(|c| c.name.clone()).collect()
}

fn names_on(list: &[Choice], on: bool) -> Vec<String> {
    list.iter()
        .filter(|c| c.on == on)
        .map(|c| c.name.clone())
        .collect()
}

impl LibraryOptions {
    /// Options for a new library: every provider the server turns on by
    /// default, the given metadata language and country (empty = the
    /// server's), and the standard dashboard's other defaults for that kind.
    pub fn new_for(
        kind: &LibraryKind,
        available: &AvailableOptions,
        lang: &str,
        country: &str,
    ) -> Self {
        let mut o = LibraryOptions::default();
        let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
        o.preferred_metadata_language = opt(lang);
        o.metadata_country_code = opt(country);
        o.enable_photos = kind.has_photos();
        o.enable_realtime_monitor = true;
        o.enable_automatic_series_grouping = true;
        o.season_zero_display_name = "Specials".into();
        o.skip_subtitles_if_audio_track_matches = true;
        o.require_perfect_subtitle_match = true;
        o.save_subtitles_with_media = true;
        o.extract_chapter_images_during_library_scan = false;
        o.enable_trickplay_image_extraction = kind.is_video();
        o.metadata_savers = available
            .savers
            .iter()
            .filter(|p| p.default_enabled)
            .map(|p| p.name.clone())
            .collect();
        let off = |list: &[ProviderInfo]| -> Vec<String> {
            list.iter()
                .filter(|p| !p.default_enabled)
                .map(|p| p.name.clone())
                .collect()
        };
        o.disabled_subtitle_fetchers = off(&available.subtitles);
        o.disabled_lyric_fetchers = off(&available.lyrics);
        o.disabled_media_segment_providers = off(&available.segments);
        for t in &available.types {
            let defaults =
                |list: &[ProviderInfo]| ordered_choices(list, &[], |p| p.default_enabled);
            o.set_fetchers(&t.type_name, &defaults(&t.metadata), &defaults(&t.images));
        }
        o
    }

    fn type_options(&self, type_name: &str) -> Option<&TypeOptions> {
        self.type_options.iter().find(|t| t.type_name == type_name)
    }

    /// Metadata downloaders and image sources for one item type, as ordered
    /// on/off rows. A type the library has no options for yet uses the
    /// server's defaults.
    pub fn fetchers(&self, available: &AvailableType) -> (Vec<Choice>, Vec<Choice>) {
        match self.type_options(&available.type_name) {
            Some(t) => (
                ordered_choices(&available.metadata, &t.metadata_fetcher_order, |p| {
                    t.metadata_fetchers.contains(&p.name)
                }),
                ordered_choices(&available.images, &t.image_fetcher_order, |p| {
                    t.image_fetchers.contains(&p.name)
                }),
            ),
            None => (
                ordered_choices(&available.metadata, &[], |p| p.default_enabled),
                ordered_choices(&available.images, &[], |p| p.default_enabled),
            ),
        }
    }

    /// Stores one item type's rows (creating its entry when needed).
    pub fn set_fetchers(&mut self, type_name: &str, metadata: &[Choice], images: &[Choice]) {
        let i = match self
            .type_options
            .iter()
            .position(|t| t.type_name == type_name)
        {
            Some(i) => i,
            None => {
                self.type_options.push(TypeOptions {
                    type_name: type_name.to_string(),
                    metadata_fetchers: Vec::new(),
                    metadata_fetcher_order: Vec::new(),
                    image_fetchers: Vec::new(),
                    image_fetcher_order: Vec::new(),
                    extra: Map::new(),
                });
                self.type_options.len() - 1
            }
        };
        let t = &mut self.type_options[i];
        t.metadata_fetchers = names_on(metadata, true);
        t.metadata_fetcher_order = names(metadata);
        t.image_fetchers = names_on(images, true);
        t.image_fetcher_order = names(images);
    }

    /// NFO savers as on/off rows (no order: they all run).
    pub fn savers(&self, available: &AvailableOptions) -> Vec<Choice> {
        ordered_choices(&available.savers, &[], |p| {
            self.metadata_savers.contains(&p.name)
        })
    }

    /// Stores the savers.
    pub fn set_savers(&mut self, rows: &[Choice]) {
        self.metadata_savers = names_on(rows, true);
    }

    /// Subtitle downloaders as ordered rows.
    pub fn subtitle_fetchers(&self, available: &AvailableOptions) -> Vec<Choice> {
        ordered_choices(&available.subtitles, &self.subtitle_fetcher_order, |p| {
            !self.disabled_subtitle_fetchers.contains(&p.name)
        })
    }

    /// Stores the subtitle downloaders.
    pub fn set_subtitle_fetchers(&mut self, rows: &[Choice]) {
        self.disabled_subtitle_fetchers = names_on(rows, false);
        self.subtitle_fetcher_order = names(rows);
    }

    /// Lyric downloaders as ordered rows.
    pub fn lyric_fetchers(&self, available: &AvailableOptions) -> Vec<Choice> {
        ordered_choices(&available.lyrics, &self.lyric_fetcher_order, |p| {
            !self.disabled_lyric_fetchers.contains(&p.name)
        })
    }

    /// Stores the lyric downloaders.
    pub fn set_lyric_fetchers(&mut self, rows: &[Choice]) {
        self.disabled_lyric_fetchers = names_on(rows, false);
        self.lyric_fetcher_order = names(rows);
    }

    /// Media segment providers as ordered rows.
    pub fn segment_providers(&self, available: &AvailableOptions) -> Vec<Choice> {
        ordered_choices(
            &available.segments,
            &self.media_segment_provider_order,
            |p| !self.disabled_media_segment_providers.contains(&p.name),
        )
    }

    /// Stores the media segment providers.
    pub fn set_segment_providers(&mut self, rows: &[Choice]) {
        self.disabled_media_segment_providers = names_on(rows, false);
        self.media_segment_provider_order = names(rows);
    }
}

/// Everything off and empty, like a library whose options JSON is `{}`.
impl Default for LibraryOptions {
    fn default() -> Self {
        Self {
            enable_realtime_monitor: false,
            enable_photos: false,
            preferred_metadata_language: None,
            metadata_country_code: None,
            automatic_refresh_interval_days: 0,
            save_local_metadata: false,
            metadata_savers: Vec::new(),
            enable_chapter_image_extraction: false,
            extract_chapter_images_during_library_scan: false,
            enable_trickplay_image_extraction: false,
            extract_trickplay_images_during_library_scan: false,
            save_trickplay_with_media: false,
            enable_embedded_titles: false,
            enable_embedded_extras_titles: false,
            enable_embedded_episode_infos: false,
            enable_automatic_series_grouping: false,
            season_zero_display_name: String::new(),
            automatically_add_to_collection: false,
            allow_embedded_subtitles: allow_all(),
            subtitle_download_languages: Vec::new(),
            disabled_subtitle_fetchers: Vec::new(),
            subtitle_fetcher_order: Vec::new(),
            skip_subtitles_if_embedded_subtitles_present: false,
            skip_subtitles_if_audio_track_matches: false,
            require_perfect_subtitle_match: false,
            save_subtitles_with_media: false,
            enable_lufs_scan: false,
            disabled_lyric_fetchers: Vec::new(),
            lyric_fetcher_order: Vec::new(),
            save_lyrics_with_media: false,
            disabled_media_segment_providers: Vec::new(),
            media_segment_provider_order: Vec::new(),
            type_options: Vec::new(),
            extra: Map::new(),
        }
    }
}

/// Longest library name the UI accepts.
pub const MAX_LIBRARY_NAME: usize = 100;

/// A library name the server can use. Jellyfin makes a folder with this name
/// under its root folder, so characters Windows forbids in file names (and
/// names that are only dots) are refused here rather than by a 500.
pub fn valid_library_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && n.len() <= MAX_LIBRARY_NAME
        && n == name
        && !n.chars().all(|c| c == '.')
        && !n.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// One entry of a folder listing on the server's disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsEntry {
    /// What to show ("Movies", "D:\").
    pub name: String,
    /// The full path on the server.
    pub path: String,
}

/// A language or country the server knows, for metadata choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCode {
    /// The code Jellyfin stores ("en", "US").
    pub code: String,
    /// Its English name.
    pub name: String,
}

/// What an adapter provides for the Libraries tab. Reached through
/// `MediaServer::library_admin`; every call needs an admin session.
pub trait LibraryAdmin {
    /// Every library, in the server's order.
    fn library_folders(&self) -> BoxFuture<'_, CoreResult<Vec<LibraryFolder>>>;
    /// The providers the server offers for a kind of library. `new_library`
    /// asks for the defaults of a library being added (the server turns on
    /// more by default then, e.g. NFO files for some kinds).
    fn available_options<'a>(
        &'a self,
        kind: &'a LibraryKind,
        new_library: bool,
    ) -> BoxFuture<'a, CoreResult<AvailableOptions>>;
    /// Adds a library and starts scanning it.
    fn create_library<'a>(
        &'a self,
        name: &'a str,
        kind: &'a LibraryKind,
        paths: &'a [String],
        options: &'a LibraryOptions,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Renames a library.
    fn rename_library<'a>(
        &'a self,
        name: &'a str,
        new_name: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Removes a library (the files stay on disk).
    fn delete_library<'a>(&'a self, name: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// Adds a folder to a library.
    fn add_library_path<'a>(
        &'a self,
        name: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Removes a folder from a library (the files stay on disk).
    fn remove_library_path<'a>(
        &'a self,
        name: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Saves a library's whole options.
    fn save_library_options<'a>(
        &'a self,
        item_id: &'a str,
        options: &'a LibraryOptions,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// Scans every library for new and changed files.
    fn scan_all_libraries(&self) -> BoxFuture<'_, CoreResult<()>>;
    /// Scans one library.
    fn scan_library<'a>(&'a self, item_id: &'a str) -> BoxFuture<'a, CoreResult<()>>;
    /// The server's drives (the folder picker's top level).
    fn drives(&self) -> BoxFuture<'_, CoreResult<Vec<FsEntry>>>;
    /// The folders inside a folder on the server, sorted by name.
    fn folders_in<'a>(&'a self, path: &'a str) -> BoxFuture<'a, CoreResult<Vec<FsEntry>>>;
    /// The folder above `path`, `None` at a drive's top.
    fn parent_folder<'a>(&'a self, path: &'a str) -> BoxFuture<'a, CoreResult<Option<String>>>;
    /// The folder exists on the server (and, with `writable`, the server can
    /// write to it).
    fn folder_ok<'a>(&'a self, path: &'a str, writable: bool) -> BoxFuture<'a, CoreResult<bool>>;
    /// Metadata languages, sorted by name.
    fn metadata_languages(&self) -> BoxFuture<'_, CoreResult<Vec<NamedCode>>>;
    /// Metadata countries, sorted by name.
    fn metadata_countries(&self) -> BoxFuture<'_, CoreResult<Vec<NamedCode>>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, on: bool) -> ProviderInfo {
        ProviderInfo {
            name: name.into(),
            default_enabled: on,
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn kinds_round_trip_and_mixed_has_no_type() {
        for k in LibraryKind::CREATABLE {
            assert_eq!(LibraryKind::from_api(Some(k.api())), k);
        }
        assert_eq!(LibraryKind::from_api(None), LibraryKind::Mixed);
        assert_eq!(
            LibraryKind::from_api(Some("boxsets")),
            LibraryKind::Other("boxsets".into())
        );
        assert!(LibraryKind::HomeVideos.has_photos());
        assert!(!LibraryKind::Music.is_video());
    }

    #[test]
    fn order_puts_known_first_then_server_order() {
        let avail = [p("A", true), p("B", false), p("C", true)];
        let rows = ordered_choices(&avail, &s(&["C", "A"]), |x| x.name != "A");
        assert_eq!(
            rows,
            vec![
                Choice {
                    name: "C".into(),
                    on: true
                },
                Choice {
                    name: "A".into(),
                    on: false
                },
                Choice {
                    name: "B".into(),
                    on: true
                },
            ]
        );
    }

    fn movie_avail() -> AvailableOptions {
        AvailableOptions {
            savers: vec![p("Nfo", false)],
            subtitles: vec![p("Open Subtitles", true), p("Podnapisi", false)],
            lyrics: vec![],
            segments: vec![p("Intro Skipper", true)],
            types: vec![AvailableType {
                type_name: "Movie".into(),
                metadata: vec![p("TheMovieDb", true), p("The Open Movie Database", false)],
                images: vec![p("TheMovieDb", true), p("Screen Grabber", true)],
            }],
        }
    }

    #[test]
    fn new_library_uses_server_defaults() {
        let o = LibraryOptions::new_for(&LibraryKind::Movies, &movie_avail(), "de", "");
        assert_eq!(o.preferred_metadata_language.as_deref(), Some("de"));
        assert_eq!(o.metadata_country_code, None);
        assert!(o.metadata_savers.is_empty());
        assert_eq!(o.disabled_subtitle_fetchers, s(&["Podnapisi"]));
        let t = &o.type_options[0];
        assert_eq!(t.type_name, "Movie");
        assert_eq!(t.metadata_fetchers, s(&["TheMovieDb"]));
        assert_eq!(
            t.metadata_fetcher_order,
            s(&["TheMovieDb", "The Open Movie Database"])
        );
        assert_eq!(t.image_fetchers, s(&["TheMovieDb", "Screen Grabber"]));
        assert!(!o.enable_photos);
        // The JSON leaves the unset country out instead of sending null.
        let j = serde_json::to_value(&o).unwrap_or_default();
        assert!(j.get("MetadataCountryCode").is_none());
        assert_eq!(j["EnableLUFSScan"], Value::Bool(false));
    }

    #[test]
    fn fetchers_round_trip_and_keep_unknown_fields() {
        let json = serde_json::json!({
            "EnableRealtimeMonitor": true,
            "PathInfos": [{"Path": "D:\\Films"}],
            "TypeOptions": [{
                "Type": "Movie",
                "MetadataFetchers": ["The Open Movie Database"],
                "MetadataFetcherOrder": ["The Open Movie Database", "TheMovieDb"],
                "ImageFetchers": [], "ImageFetcherOrder": [],
                "ImageOptions": [{"Type": "Backdrop", "Limit": 3, "MinWidth": 1280}]
            }],
            "SomethingNew": 7
        });
        let mut o: LibraryOptions = serde_json::from_value(json).unwrap_or_default();
        let avail = movie_avail();
        let (meta, images) = o.fetchers(&avail.types[0]);
        assert_eq!(
            meta[0],
            Choice {
                name: "The Open Movie Database".into(),
                on: true
            }
        );
        assert_eq!(
            meta[1],
            Choice {
                name: "TheMovieDb".into(),
                on: false
            }
        );
        assert!(images.iter().all(|c| !c.on));
        let mut meta = meta;
        meta.swap(0, 1);
        meta[0].on = true;
        o.set_fetchers("Movie", &meta, &images);
        let back = serde_json::to_value(&o).unwrap_or_default();
        assert_eq!(back["SomethingNew"], 7);
        assert_eq!(back["PathInfos"][0]["Path"], "D:\\Films");
        let t = &back["TypeOptions"][0];
        assert_eq!(t["ImageOptions"][0]["Limit"], 3);
        assert_eq!(
            t["MetadataFetchers"],
            serde_json::json!(["TheMovieDb", "The Open Movie Database"])
        );
    }

    #[test]
    fn disabled_lists_invert() {
        let avail = movie_avail();
        let mut o = LibraryOptions::new_for(&LibraryKind::Movies, &avail, "", "");
        let mut rows = o.subtitle_fetchers(&avail);
        assert_eq!(rows.iter().filter(|r| r.on).count(), 1);
        rows[0].on = false;
        o.set_subtitle_fetchers(&rows);
        assert_eq!(
            o.disabled_subtitle_fetchers,
            s(&["Open Subtitles", "Podnapisi"])
        );
        let mut seg = o.segment_providers(&avail);
        assert!(seg[0].on);
        seg[0].on = false;
        o.set_segment_providers(&seg);
        assert_eq!(o.disabled_media_segment_providers, s(&["Intro Skipper"]));
        let mut savers = o.savers(&avail);
        savers[0].on = true;
        o.set_savers(&savers);
        assert_eq!(o.metadata_savers, s(&["Nfo"]));
    }

    #[test]
    fn library_names() {
        assert!(valid_library_name("Films"));
        assert!(valid_library_name("Kids' shows (4K)"));
        for bad in [
            "", " Films", "Films ", "a/b", "a\\b", "x:y", "..", "what?", "a|b",
        ] {
            assert!(!valid_library_name(bad), "{bad:?}");
        }
        assert!(!valid_library_name(&"x".repeat(MAX_LIBRARY_NAME + 1)));
    }
}
