//! The [`MediaServer`] trait: the one interface screens use to talk to a
//! server, whichever kind it is. Jellyfin implements it in `lumara-jellyfin`
//! (Phase 2); Emby will in `lumara-emby` (Phase 11) with no UI changes.
//!
//! Methods return [`BoxFuture`]s (not `async fn`) so the trait can be used as
//! `dyn MediaServer` and works with browser futures, which aren't `Send`.

use crate::admin::plugins::{CatalogPackage, InstalledPlugin, PluginPage, Repository};
use crate::admin::system::{LogFile, StorageInfo, SystemOverview};
use crate::admin::tasks::ScheduledTask;
use crate::admin::{ActivityPage, LiveSession};
use crate::companion::{CompanionInfo, Ratings, Review, UserList};
use crate::http::BoxFuture;
use crate::livetv::{Channel, Program, Timer};
use crate::manage::{MetadataEdit, PlaylistEntry, RemoteMatch, UserPolicy};
use crate::model::{
    FilterOptions, ImageKind, ImageRef, ItemKind, ItemQuery, Library, MediaItem, Page, PublicUser,
    QuickConnectCode, ServerInfo, Session,
};
use crate::playback::{
    Conversion, MediaSegment, MediaSource, PlaybackInfo, PlaybackRequest, ProgressReport,
    TrickplayInfo,
};
use crate::{CoreError, CoreResult};

/// Size hint for an image request, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    /// Width the image will be drawn at × device pixel ratio.
    pub width: u32,
    /// JPEG/WebP quality 1–100.
    pub quality: u8,
}

/// Everything the UI needs from a media server.
pub trait MediaServer {
    /// Public server facts (works before sign-in).
    fn server_info(&self) -> BoxFuture<'_, CoreResult<ServerInfo>>;

    /// Signs in with a user name and password. The password is sent once and
    /// never stored.
    fn sign_in(&self, user: &str, password: &str) -> BoxFuture<'_, CoreResult<Session>>;

    /// Users the server shows on its sign-in screen, with their pictures.
    /// Works before sign-in; empty when the server lists nobody.
    fn public_users(&self) -> BoxFuture<'_, CoreResult<Vec<PublicUser>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// A user's profile picture at `width` pixels (public, no token).
    fn user_image_url(&self, _user: &PublicUser, _width: u32) -> Option<String> {
        None
    }

    /// Starts a Quick Connect sign-in and returns the code to show.
    fn quick_connect_start(&self) -> BoxFuture<'_, CoreResult<QuickConnectCode>>;

    /// Checks whether the code was approved; `Ok(Some(session))` once it is.
    fn quick_connect_poll(
        &self,
        code: &QuickConnectCode,
    ) -> BoxFuture<'_, CoreResult<Option<Session>>>;

    /// Ends the session on the server (best effort).
    fn sign_out(&self) -> BoxFuture<'_, CoreResult<()>>;

    /// The user's libraries.
    fn libraries(&self) -> BoxFuture<'_, CoreResult<Vec<Library>>>;

    /// Partly watched items.
    fn continue_watching(&self, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>>;

    /// Next episode to watch for each show in progress.
    fn next_up(&self, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>>;

    /// The episode to watch next in one show: the one in progress, else the
    /// first not watched, also for a show nobody started. `None` once
    /// everything is watched.
    fn next_in_show(&self, _series_id: &str) -> BoxFuture<'_, CoreResult<Option<MediaItem>>> {
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    /// Recently added items in a library.
    fn latest(&self, library_id: &str, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>>;

    /// Recently added films, shows or music across every library of that kind
    /// the person can see, newest first (shows and albums grouped from their
    /// episodes and tracks). Home's "Recently added" rows use it so a server
    /// with several film libraries (4K and HD, say) isn't limited to the first.
    /// Servers without it answer `Unsupported`; callers fall back to
    /// [`MediaServer::latest`] on one library.
    fn latest_of_kind(
        &self,
        _kind: crate::model::LibraryKind,
        _limit: u32,
    ) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    /// Lists or searches items.
    fn items(&self, query: &ItemQuery) -> BoxFuture<'_, CoreResult<Page<MediaItem>>>;

    /// Full details for one item (with cast).
    fn item(&self, id: &str) -> BoxFuture<'_, CoreResult<MediaItem>>;

    /// Seasons of a series.
    fn seasons(&self, series_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>>;

    /// Episodes of a season.
    fn episodes(
        &self,
        series_id: &str,
        season_id: &str,
    ) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>>;

    /// Also fetch each item's stream list in lists and rows (for the HDR and
    /// Dolby Vision poster tags). Off by default: it more than doubles the
    /// size of list responses, so it's only on when that tag is shown.
    fn set_list_streams(&self, _on: bool) {}

    /// URL for an image at a given size. Images are fetched by the browser
    /// directly (no auth header), so this must be cheap and synchronous.
    fn image_url(&self, image: &ImageRef, size: ImageSize) -> String;

    /// Same as [`MediaServer::image_url`] but asks the server to blur it, for
    /// the glass "tier B" backdrop on 2020 TVs.
    fn blurred_image_url(&self, image: &ImageRef, size: ImageSize, blur: u8) -> String;

    // --- Playback -----------------------------------------------------------

    /// Asks the server how this device can play an item (direct play, remux
    /// or conversion), given the device profile in `request`.
    fn playback_info(&self, request: &PlaybackRequest) -> BoxFuture<'_, CoreResult<PlaybackInfo>>;

    /// Address of the original file, for direct play. Carries the access
    /// token as a query parameter because `<video src>` can't send headers;
    /// never log it unredacted.
    fn file_stream_url(&self, item_id: &str, source: &MediaSource, play_session_id: &str)
    -> String;

    /// Turns a server-relative address from [`PlaybackInfo`] (HLS playlist,
    /// subtitle file) into a full URL the player can load, adding the token
    /// if the server left it out. Same logging caveat as above.
    fn absolute_url(&self, relative: &str) -> String;

    /// Downloads a text subtitle file (address from
    /// [`crate::playback::MediaStream::delivery_url`]) through the guarded
    /// client, so it obeys the same egress rules as every other request.
    fn subtitle_text(&self, relative: &str) -> BoxFuture<'_, CoreResult<String>>;

    /// Reports playback start, progress or stop. This is what saves resume
    /// points and marks items watched.
    fn report_playback(&self, report: &ProgressReport) -> BoxFuture<'_, CoreResult<()>>;

    /// Tells the server to stop converting for this playback (frees its CPU).
    fn stop_encoding(&self, play_session_id: &str) -> BoxFuture<'_, CoreResult<()>>;

    /// Downloads `bytes` of nothing in particular, so the caller can time the
    /// connection.
    fn speed_test(&self, bytes: u32) -> BoxFuture<'_, CoreResult<()>> {
        let _ = bytes;
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    /// What the server is converting for this device right now, for the
    /// player's info. `None` when it converts nothing or can't say.
    fn conversion(&self) -> BoxFuture<'_, CoreResult<Option<Conversion>>> {
        Box::pin(async { Ok(None) })
    }

    /// Marks an item (or a whole series or season) watched or unwatched for
    /// the signed-in user. Unwatched also clears its resume point.
    fn set_played(&self, item_id: &str, played: bool) -> BoxFuture<'_, CoreResult<()>>;

    /// Skippable parts (intro, credits, recap...), in time order. Empty when
    /// the server has none.
    fn media_segments(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaSegment>>>;

    /// Seek-preview thumbnails for a source, smallest resolution at least
    /// `min_width` wide (or the largest available), if the server made them.
    fn trickplay(
        &self,
        item_id: &str,
        source_id: &str,
        min_width: u32,
    ) -> BoxFuture<'_, CoreResult<Option<TrickplayInfo>>>;

    /// Address of one trickplay tile sheet.
    fn trickplay_sheet_url(
        &self,
        item_id: &str,
        source_id: &str,
        info: &TrickplayInfo,
        sheet: u32,
    ) -> String;

    /// Tells the server what this app can play, which is what makes it show
    /// up as a session in the server's dashboard (and on Lumara's Server
    /// screen) before anything plays. No remote-control commands are
    /// claimed, since Lumara doesn't take them yet.
    fn report_capabilities(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Ok(()) })
    }

    // ----- Managing items (see `crate::manage`) -----
    // Defaults refuse, so an adapter without these simply hides the actions.

    /// What the signed-in account may manage.
    fn user_policy(&self) -> BoxFuture<'_, CoreResult<UserPolicy>> {
        Box::pin(async { Ok(UserPolicy::default()) })
    }

    /// Adds or removes a favorite.
    fn set_favorite(&self, _item_id: &str, _favorite: bool) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// All collections the user can see, A to Z.
    fn collections(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Collections a title is in.
    fn item_collections(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// The titles in a collection.
    fn collection_items(&self, _collection_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Creates a collection holding `item_ids`; returns its id.
    fn create_collection(
        &self,
        _name: &str,
        _item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Adds titles to a collection.
    fn add_to_collection(
        &self,
        _collection_id: &str,
        _item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Removes titles from a collection (the titles stay in the library).
    fn remove_from_collection(
        &self,
        _collection_id: &str,
        _item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The user's playlists, A to Z.
    fn playlists(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Creates a playlist holding `item_ids`; returns its id.
    fn create_playlist(
        &self,
        _name: &str,
        _item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Adds titles to the end of a playlist.
    fn add_to_playlist(
        &self,
        _playlist_id: &str,
        _item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// A playlist's entries, in order.
    fn playlist_entries(
        &self,
        _playlist_id: &str,
    ) -> BoxFuture<'_, CoreResult<Vec<PlaylistEntry>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Removes entries from a playlist.
    fn remove_from_playlist(
        &self,
        _playlist_id: &str,
        _entry_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Moves a playlist entry to a new position (0 = first).
    fn move_playlist_entry(
        &self,
        _playlist_id: &str,
        _entry_id: &str,
        _index: u32,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The genres and years a library (or, with `None`, every library) can
    /// be filtered by, limited to `kinds`.
    fn filter_options(
        &self,
        _parent_id: Option<&str>,
        _kinds: &[ItemKind],
    ) -> BoxFuture<'_, CoreResult<FilterOptions>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Approves a Quick Connect code another device is showing, signing it
    /// in as the current account (like the stock web app's Quick Connect
    /// page).
    fn quick_connect_authorize(&self, _code: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Live TV channels, with what's on now.
    fn live_channels(&self) -> BoxFuture<'_, CoreResult<Vec<Channel>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Guide programmes on `channel_ids` that overlap `from`..`to` (Unix
    /// seconds), sorted by start.
    fn guide(
        &self,
        _channel_ids: &[String],
        _from: i64,
        _to: i64,
    ) -> BoxFuture<'_, CoreResult<Vec<Program>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// One programme, fresh (recording state included).
    fn program(&self, _program_id: &str) -> BoxFuture<'_, CoreResult<Program>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Finished live TV recordings.
    fn recordings(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Scheduled and running recordings, soonest first.
    fn timers(&self) -> BoxFuture<'_, CoreResult<Vec<Timer>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Records a programme, or every airing of its series.
    fn record(&self, _program_id: &str, _series: bool) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Cancels a scheduled recording (`series`: the whole series recording).
    fn cancel_timer(&self, _timer_id: &str, _series: bool) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// An album's tracks, in disc and track order.
    fn album_tracks(&self, _album_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// A title's extras: behind-the-scenes, deleted scenes, interviews and
    /// local trailers, in the server's order.
    fn extras(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Titles similar to this one ("More like this").
    fn similar(&self, _item_id: &str, _limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Admin: possible matches from the metadata providers (Identify).
    fn identify_search(
        &self,
        _item: &MediaItem,
        _name: &str,
        _year: Option<i32>,
    ) -> BoxFuture<'_, CoreResult<Vec<RemoteMatch>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Subtitles the server's providers have for a title, best first.
    /// `language` is a three-letter code. Needs the account's permission to
    /// manage subtitles ([`UserPolicy::manage_subtitles`]).
    fn find_subtitles(
        &self,
        _item_id: &str,
        _language: &str,
    ) -> BoxFuture<'_, CoreResult<Vec<crate::subtitles::RemoteSubtitle>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Has the server download one of them and add it to the title. Success
    /// only means it was asked: the new track appears a little later, and the
    /// server doesn't say when a download failed.
    fn download_subtitle(
        &self,
        _item_id: &str,
        _subtitle_id: &str,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Admin: applies a match, replacing the title's details and artwork.
    fn identify_apply(
        &self,
        _item_id: &str,
        _choice: &RemoteMatch,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Admin: asks the server to fetch details and artwork again.
    /// `replace_all` overwrites what's there instead of only filling gaps.
    fn refresh_metadata(
        &self,
        _item_id: &str,
        _replace_all: bool,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Admin: the editable details of a title.
    fn metadata(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<MetadataEdit>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Admin: saves edited details.
    fn save_metadata(&self, _item_id: &str, _edit: &MetadataEdit) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Deletes a title from the server, files included. Irreversible; the UI
    /// asks first and only offers it when `MediaItem::can_delete` is true.
    fn delete_item(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    // ----- Administration (see `crate::admin`) -----
    // Defaults say "not an admin" / unsupported, so the UI hides the screen.

    /// Whether the signed-in user is a server administrator.
    fn is_admin(&self) -> BoxFuture<'_, CoreResult<bool>> {
        Box::pin(async { Ok(false) })
    }

    /// Sessions active in the last 15 minutes, playing ones first.
    fn live_sessions(&self) -> BoxFuture<'_, CoreResult<Vec<LiveSession>>> {
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    /// A page of the activity log, newest first.
    fn activity(&self, _start: u32, _limit: u32) -> BoxFuture<'_, CoreResult<ActivityPage>> {
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    /// Shows a message on a session's screen for a few seconds.
    fn send_message(&self, _session_id: &str, _text: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) })
    }

    // ----- Admin dashboard (see `crate::admin::{system, tasks, plugins}`) -----
    // Every default is "unsupported", so a server type without these simply
    // doesn't show the matching tab.

    /// Server name, version, OS and whether a restart is waiting.
    fn system_overview(&self) -> BoxFuture<'_, CoreResult<SystemOverview>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The server's folders and library folders with free space.
    fn storage(&self) -> BoxFuture<'_, CoreResult<StorageInfo>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Restarts the server. Everyone watching is cut off; the UI asks first.
    fn restart_server(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Shuts the server down. It stays off until someone starts it on the
    /// machine itself; the UI asks first and says so.
    fn shutdown_server(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Every visible scheduled task, with its state, last run and triggers.
    fn scheduled_tasks(&self) -> BoxFuture<'_, CoreResult<Vec<ScheduledTask>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Starts a scheduled task now.
    fn start_task(&self, _task_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Asks a running task to stop.
    fn stop_task(&self, _task_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The server's log files, newest first.
    fn log_files(&self) -> BoxFuture<'_, CoreResult<Vec<LogFile>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// One log file's text, unredacted. Callers must pass it through
    /// `lumara_secure::redact` before showing or storing it.
    fn log_file(&self, _name: &str) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// User, device and API key management (admins), or `None` when the
    /// server type doesn't offer it. A separate trait keeps this one from
    /// growing by a dozen methods; see [`crate::admin::accounts`].
    fn accounts(&self) -> Option<&dyn crate::admin::accounts::AccountAdmin> {
        None
    }

    /// Library management (admins): folders, per-library options, scans and
    /// the server's folder browser. See [`crate::admin::libraries`].
    fn library_admin(&self) -> Option<&dyn crate::admin::libraries::LibraryAdmin> {
        None
    }

    /// Server configuration (admins): playback and transcoding, networking
    /// and backups. See [`crate::admin::config`].
    fn config_admin(&self) -> Option<&dyn crate::admin::config::ConfigAdmin> {
        None
    }

    /// Settings of installed plugins (admins). See
    /// [`crate::admin::plugin_settings`].
    fn plugin_settings(&self) -> Option<&dyn crate::admin::plugin_settings::PluginSettingsAdmin> {
        None
    }

    /// Names of the server's user accounts (admin only), so log text can
    /// mask them.
    fn user_names(&self) -> BoxFuture<'_, CoreResult<Vec<String>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Installed plugins.
    fn plugins(&self) -> BoxFuture<'_, CoreResult<Vec<InstalledPlugin>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Turns an installed plugin on or off (takes effect after a restart).
    fn set_plugin_enabled(
        &self,
        _plugin_id: &str,
        _version: &str,
        _enabled: bool,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Removes a plugin (gone after a restart).
    fn uninstall_plugin(&self, _plugin_id: &str, _version: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Address of an installed plugin's image. Served without sign-in, so no
    /// token is added.
    fn plugin_image_url(&self, _plugin_id: &str, _version: &str) -> Option<String> {
        None
    }

    /// The settings pages plugins add to the standard dashboard.
    fn plugin_pages(&self) -> BoxFuture<'_, CoreResult<Vec<PluginPage>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The catalogue from every enabled repository. The server fetches the
    /// manifests, so this can take a few seconds.
    fn catalog(&self) -> BoxFuture<'_, CoreResult<Vec<CatalogPackage>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Asks the server to install (or update to) the newest version of a
    /// catalogue plugin it can run, from the given repository.
    fn install_package(
        &self,
        _name: &str,
        _guid: &str,
        _repository_url: &str,
    ) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// The plugin repositories.
    fn repositories(&self) -> BoxFuture<'_, CoreResult<Vec<Repository>>> {
        Box::pin(async { Err(unsupported()) })
    }

    /// Replaces the whole repository list (the server has no add/remove call).
    fn save_repositories(&self, _list: Vec<Repository>) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(unsupported()) })
    }

    // ----- Lumara Companion plugin (see `crate::companion`) -----
    // Defaults answer "no plugin" so adapters for servers without one need
    // no code, and screens simply hide the features.

    /// The Companion plugin's facts, or `None` when the server doesn't have it.
    fn companion_info(&self) -> BoxFuture<'_, CoreResult<Option<CompanionInfo>>> {
        Box::pin(async { Ok(None) })
    }

    /// The signed-in user's list as the plugin stores it (JSON object text;
    /// parse with [`crate::companion::ListDoc::parse`]).
    fn user_list(&self, _list: UserList) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Replaces the signed-in user's list.
    fn save_user_list(&self, _list: UserList, _json: String) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Reviews of a title by people on this server, newest first.
    fn reviews(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<Vec<Review>>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Adds or replaces the signed-in user's review of a title.
    fn save_review(
        &self,
        _item_id: &str,
        _rating: u8,
        _text: &str,
    ) -> BoxFuture<'_, CoreResult<Review>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Deletes the signed-in user's review of a title.
    fn delete_review(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Scores and where to watch for a title, through the plugin's MDBList/
    /// TMDB gateway (the keys never leave the server).
    fn ratings(&self, _item_id: &str) -> BoxFuture<'_, CoreResult<Ratings>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// The server's push socket (`ws://` or `wss://` on the signed-in
    /// server's own host), with the token in its query because browsers
    /// can't set headers on a WebSocket. Never log it. `None` when signed out
    /// or for servers without one.
    fn socket_url(&self) -> Option<String> {
        None
    }

    /// Address of the server's branding logo or sign-in banner (public, no
    /// token), or `None` when there's none (`version` 0).
    fn branding_image_url(
        &self,
        _image: crate::companion::BrandImage,
        _version: u32,
    ) -> Option<String> {
        None
    }

    /// Calls one of the plugin's request, calendar, download or *arr
    /// endpoints (`path` under `/Lumara/`, e.g. `"Requests/Features"`) with the
    /// signed-in user's session and returns the response body.
    ///
    /// One generic call instead of a trait method per endpoint: the typed API
    /// lives in `lumara-integrations` (`Gateway`), which builds paths and
    /// parses the shapes in [`crate::requests`]. `NoCompanion` means the plugin
    /// (or that endpoint, or the integration behind it) isn't there.
    fn companion_call(
        &self,
        _method: crate::http::Method,
        _path: &str,
        _body: Option<String>,
    ) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(async { Err(CoreError::NoCompanion) })
    }

    /// Makes a plugin image address (`Lumara/Img/...` from a
    /// [`crate::requests`] shape) loadable. Never adds a token: the plugin
    /// signs these addresses and serves them without one.
    fn companion_asset_url(&self, _relative: &str) -> Option<String> {
        None
    }

    /// Convenience: picks the best image of `kind` for an item, if any.
    fn pick_image<'i>(&self, item: &'i MediaItem, kind: ImageKind) -> Option<&'i ImageRef> {
        match kind {
            ImageKind::Primary => item.primary.as_ref(),
            ImageKind::Backdrop => item.backdrop.as_ref(),
            ImageKind::Logo => item.logo.as_ref(),
            ImageKind::Thumb => item.thumb.as_ref().or(item.backdrop.as_ref()),
            ImageKind::Chapter(i) => item.chapters.get(i as usize).and_then(|c| c.image.as_ref()),
        }
    }
}

/// The error the management defaults return: this server type can't do it.
fn unsupported() -> CoreError {
    CoreError::Unsupported { platform: "server" }
}
