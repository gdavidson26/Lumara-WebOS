//! [`JellyfinClient`]: Jellyfin 10.11+ / 12.x implementation of `MediaServer`.
//!
//! Authentication uses only the standard header, which Jellyfin 12 requires
//! (the legacy `X-Emby-*` headers and `api_key` query parameter were removed):
//!
//! ```text
//! Authorization: MediaBrowser Client="Lumara", Device="...", DeviceId="...", Version="...", Token="..."
//! ```
//!
//! Values are wrapped in double quotes and URL-encoded, per Jellyfin's client
//! guide: <https://gist.github.com/nielsvanvelzen/ea047d9028f676185832e51ffaf12a6f>
//!
//! Endpoints are the 10.9+ user-scoped forms (`/Items?userId=`, `/UserViews`,
//! `/UserItems/Resume`); the old `/Users/{id}/...` routes no longer exist in 12.

mod accounts;
mod admin;
mod browse;
mod companion;
mod config;
mod dashboard;
mod libraries;
mod livetv;
mod manage;
pub(crate) mod playback;
mod plugin_settings;
mod subtitles;
mod users;

use std::cell::{Cell, RefCell};

use lumara_core::admin::plugins::{CatalogPackage, InstalledPlugin, PluginPage, Repository};
use lumara_core::admin::system::{LogFile, StorageInfo, SystemOverview};
use lumara_core::admin::tasks::ScheduledTask;
use lumara_core::admin::{ActivityPage, LiveSession};
use lumara_core::companion::{CompanionInfo, Ratings, Review, UserList};
use lumara_core::http::{
    BoxFuture, EgressPolicy, GuardedClient, HttpRequest, Transport, Trim, join_api,
};
use lumara_core::livetv::{Channel, Program, Timer};
use lumara_core::manage::{MetadataEdit, PlaylistEntry, RemoteMatch, UserPolicy};
use lumara_core::model::{
    FilterOptions, ImageKind, ImageRef, ItemKind, ItemQuery, Library, MediaItem, Page, PublicUser,
    QuickConnectCode, ServerInfo, Session,
};
use lumara_core::playback::{
    Conversion, MediaSegment, MediaSource, PlaybackInfo, PlaybackRequest, ProgressReport,
    TrickplayInfo,
};
use lumara_core::server::{ImageSize, MediaServer};
use lumara_core::{CoreError, CoreResult};
use serde::de::DeserializeOwned;
use url::Url;

use crate::dto::{
    AuthenticateUserByName, AuthenticationResult, BaseItemDto, ItemsResult, PublicSystemInfo,
    QuickConnectDto, QuickConnectResult,
};
use crate::map;

/// Item fields requested for lists (cards and rows). Width and Height feed
/// the poster quality tag and cost a few bytes per item.
const LIST_FIELDS: &str = "Overview,Genres,ChildCount,PrimaryImageAspectRatio,Width,Height";
/// List fields when the HDR poster tag is on (see `set_list_streams`).
const LIST_FIELDS_STREAMS: &str =
    "Overview,Genres,ChildCount,PrimaryImageAspectRatio,Width,Height,MediaStreams";
/// Extra list fields for the taste engine's candidate pool
/// ([`ItemQuery::taste_fields`]): who's in it, who made it, and its tags.
const TASTE_FIELDS: &str = "People,Studios,Tags";
/// What nobody reads in those answers. The cast is two thirds of them: 413
/// titles were 3.2 MB, and a 2020 LG TV stood still for 20 s over it. The
/// engine looks at the first ten people who aren't guests.
const TASTE_TRIM: &[Trim] = &[
    Trim::First("Items.People", 16),
    Trim::Drop("Items.People.Role"),
    Trim::Drop("Items.People.PrimaryImageTag"),
    Trim::Drop("Items.People.ImageBlurHashes"),
    Trim::Drop("Items.GenreItems"),
    Trim::Drop("Items.Overview"),
    Trim::Drop("Items.Studios.Id"),
    Trim::Drop("Items.UserData.Key"),
    Trim::Drop("Items.UserData.ItemId"),
    Trim::Drop("Items.ServerId"),
    Trim::Drop("Items.PrimaryImageAspectRatio"),
    Trim::Drop("Items.LocationType"),
    Trim::Drop("Items.OriginalLanguage"),
    Trim::Drop("Items.MediaType"),
    Trim::Drop("Items.VideoType"),
    Trim::Drop("Items.Container"),
    Trim::Drop("Items.ChannelId"),
    Trim::Drop("Items.IsFolder"),
];
/// Item fields requested for detail pages.
const DETAIL_FIELDS: &str = "Overview,Genres,People,Taglines,Studios,ChildCount,ProviderIds,CanDelete,Tags,ProductionLocations,Chapters,MediaSources";
/// Image types to include with list results (one of each is enough for cards).
const IMAGE_TYPES: &str = "Primary,Backdrop,Logo,Thumb";

/// How this app identifies itself to the server (shown in the admin dashboard).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
    /// App name, e.g. "Lumara".
    pub client: String,
    /// App version.
    pub version: String,
    /// Human device name, e.g. "LG TV" or "Chrome on Windows".
    pub device_name: String,
    /// Installation device id (see `lumara_platform::device`).
    pub device_id: String,
}

/// A Jellyfin server connection.
pub struct JellyfinClient<T: Transport> {
    base: Url,
    http: GuardedClient<T>,
    identity: ClientIdentity,
    session: RefCell<Option<Session>>,
    /// Ask for stream lists in list queries (HDR poster tag).
    list_streams: Cell<bool>,
}

impl<T: Transport> JellyfinClient<T> {
    /// Creates a client for `base` and adds it to the egress allowlist.
    ///
    /// Fails if the address breaks the transport policy (plain HTTP to a
    /// public host).
    pub fn new(base: Url, transport: T, identity: ClientIdentity) -> CoreResult<Self> {
        let mut policy = EgressPolicy::new();
        policy.allow(&base)?;
        Ok(Self {
            base,
            http: GuardedClient::new(transport, policy),
            identity,
            session: RefCell::new(None),
            list_streams: Cell::new(false),
        })
    }

    /// Restores a saved session (token from the vault).
    pub fn with_session(self, session: Session) -> Self {
        *self.session.borrow_mut() = Some(session);
        self
    }

    /// The current session, if signed in.
    pub fn session(&self) -> Option<Session> {
        self.session.borrow().clone()
    }

    /// The server base URL.
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    fn auth_header(&self, device_id_override: Option<&str>) -> String {
        let session = self.session.borrow();
        let device_id = device_id_override
            .map(str::to_string)
            .or_else(|| session.as_ref().map(|s| s.device_id.clone()))
            .unwrap_or_else(|| self.identity.device_id.clone());
        let mut h = format!(
            "MediaBrowser Client=\"{}\", Device=\"{}\", DeviceId=\"{}\", Version=\"{}\"",
            enc(&self.identity.client),
            enc(&self.identity.device_name),
            enc(&device_id),
            enc(&self.identity.version)
        );
        if let Some(s) = session.as_ref() {
            h.push_str(&format!(", Token=\"{}\"", enc(&s.token)));
        }
        h
    }

    fn user_id(&self) -> CoreResult<String> {
        self.session
            .borrow()
            .as_ref()
            .map(|s| s.user_id.clone())
            .ok_or(CoreError::Unauthorized)
    }

    /// The error for a 401 or 403. A 401 on a signed-in request means the
    /// server dropped this device's sign-in; without one it's a failed
    /// sign-in. A 403 is a permission the account doesn't have.
    pub(crate) fn refused(&self, status: u16) -> CoreError {
        if status == 403 {
            CoreError::Forbidden
        } else if self.session.borrow().is_some() {
            CoreError::SessionExpired
        } else {
            CoreError::Unauthorized
        }
    }

    /// Reports every request's outcome to `observer` (the app's connection
    /// health for the active account).
    pub fn with_observer(mut self, observer: lumara_core::http::Observer) -> Self {
        self.http.set_observer(observer);
        self
    }

    fn url(&self, path: &str, query: &[(&str, String)]) -> CoreResult<Url> {
        let mut u = join_api(&self.base, path)?;
        {
            let mut q = u.query_pairs_mut();
            for (k, v) in query {
                if !v.is_empty() {
                    q.append_pair(k, v);
                }
            }
        }
        if u.query() == Some("") {
            u.set_query(None);
        }
        Ok(u)
    }

    async fn send_json<R: DeserializeOwned>(&self, req: HttpRequest) -> CoreResult<R> {
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => {
                serde_json::from_str(&resp.body).map_err(|e| CoreError::Decode(e.to_string()))
            }
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    async fn get<R: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> CoreResult<R> {
        let req = HttpRequest::get(self.url(path, query)?)
            .header("Authorization", &self.auth_header(None));
        self.send_json(req).await
    }

    async fn list(&self, path: &str, query: &[(&str, String)]) -> CoreResult<Vec<MediaItem>> {
        let r: ItemsResult = self.get(path, query).await?;
        Ok(r.items.iter().map(map::media_item).collect())
    }

    fn session_from(&self, r: AuthenticationResult, device_id: String) -> CoreResult<Session> {
        let user = r
            .user
            .ok_or_else(|| CoreError::Decode("missing user".into()))?;
        let token = r
            .access_token
            .filter(|t| !t.is_empty())
            .ok_or(CoreError::Unauthorized)?;
        let session = Session {
            server_id: r.server_id.unwrap_or_default(),
            user_id: user.id,
            user_name: user.name,
            device_id,
            token,
        };
        *self.session.borrow_mut() = Some(session.clone());
        Ok(session)
    }

    fn common_list_query(&self, user_id: String) -> Vec<(&'static str, String)> {
        vec![
            ("userId", user_id),
            (
                "fields",
                if self.list_streams.get() {
                    LIST_FIELDS_STREAMS
                } else {
                    LIST_FIELDS
                }
                .into(),
            ),
            ("enableImageTypes", IMAGE_TYPES.into()),
            ("imageTypeLimit", "1".into()),
            ("enableUserData", "true".into()),
        ]
    }
}

/// URL-encodes a header value (Jellyfin requires encoded, quoted values).
fn enc(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b' ' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl<T: Transport> MediaServer for JellyfinClient<T> {
    fn server_info(&self) -> BoxFuture<'_, CoreResult<ServerInfo>> {
        Box::pin(async move {
            let req = HttpRequest::get(self.url("/System/Info/Public", &[])?);
            let info: PublicSystemInfo = self.send_json(req).await?;
            if info.id.is_empty() || !map::version_supported(&info.version) {
                return Err(CoreError::UnsupportedServer);
            }
            Ok(ServerInfo {
                id: info.id,
                name: info.server_name,
                version: info.version,
                product: info.product_name,
            })
        })
    }

    fn sign_in(&self, user: &str, password: &str) -> BoxFuture<'_, CoreResult<Session>> {
        let user = user.trim().to_string();
        let password = password.to_string();
        Box::pin(async move {
            // One token per device id, so each user gets their own derived id.
            let device_id = format!(
                "{}-{:016x}",
                self.identity.device_id,
                fnv(&user.to_lowercase())
            );
            *self.session.borrow_mut() = None;
            let body = serde_json::to_string(&AuthenticateUserByName {
                username: &user,
                pw: &password,
            })
            .map_err(|e| CoreError::Decode(e.to_string()))?;
            let req = HttpRequest::post_json(self.url("/Users/AuthenticateByName", &[])?, body)
                .header("Authorization", &self.auth_header(Some(&device_id)));
            let r: AuthenticationResult = self.send_json(req).await?;
            self.session_from(r, device_id)
        })
    }

    fn quick_connect_start(&self) -> BoxFuture<'_, CoreResult<QuickConnectCode>> {
        Box::pin(async move {
            *self.session.borrow_mut() = None;
            let enabled: bool = self.get("/QuickConnect/Enabled", &[]).await?;
            if !enabled {
                return Err(CoreError::QuickConnectDisabled);
            }
            let req =
                HttpRequest::post_json(self.url("/QuickConnect/Initiate", &[])?, String::new())
                    .header("Authorization", &self.auth_header(None));
            let r: QuickConnectResult = self.send_json(req).await?;
            Ok(QuickConnectCode {
                code: r.code,
                secret: r.secret,
            })
        })
    }

    fn quick_connect_poll(
        &self,
        code: &QuickConnectCode,
    ) -> BoxFuture<'_, CoreResult<Option<Session>>> {
        let secret = code.secret.clone();
        Box::pin(async move {
            let state: QuickConnectResult = self
                .get("/QuickConnect/Connect", &[("secret", secret.clone())])
                .await?;
            if !state.authenticated {
                return Ok(None);
            }
            let body = serde_json::to_string(&QuickConnectDto { secret: &secret })
                .map_err(|e| CoreError::Decode(e.to_string()))?;
            let req =
                HttpRequest::post_json(self.url("/Users/AuthenticateWithQuickConnect", &[])?, body)
                    .header("Authorization", &self.auth_header(None));
            let r: AuthenticationResult = self.send_json(req).await?;
            self.session_from(r, self.identity.device_id.clone())
                .map(Some)
        })
    }

    fn sign_out(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async move {
            if self.session.borrow().is_some() {
                let req = HttpRequest::post_json(self.url("/Sessions/Logout", &[])?, String::new())
                    .header("Authorization", &self.auth_header(None));
                // Best effort: even if the server is unreachable, forget locally.
                let _ = self.http.send(req).await;
            }
            *self.session.borrow_mut() = None;
            Ok(())
        })
    }

    fn libraries(&self) -> BoxFuture<'_, CoreResult<Vec<Library>>> {
        Box::pin(async move {
            let r: ItemsResult = self
                .get("/UserViews", &[("userId", self.user_id()?)])
                .await?;
            Ok(r.items.iter().map(map::library).collect())
        })
    }

    fn continue_watching(&self, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("limit", limit.to_string()));
            q.push(("mediaTypes", "Video".into()));
            self.list("/UserItems/Resume", &q).await
        })
    }

    fn next_up(&self, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("limit", limit.to_string()));
            self.list("/Shows/NextUp", &q).await
        })
    }

    fn next_in_show(&self, series_id: &str) -> BoxFuture<'_, CoreResult<Option<MediaItem>>> {
        let series_id = series_id.to_string();
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("seriesId", series_id));
            q.push(("limit", "1".into()));
            // Both are the server's defaults; said here because the answer
            // depends on them: a show nobody started gives its first episode,
            // and an episode stopped halfway comes before the one after it.
            q.push(("disableFirstEpisode", "false".into()));
            q.push(("enableResumable", "true".into()));
            Ok(self.list("/Shows/NextUp", &q).await?.into_iter().next())
        })
    }

    fn latest(&self, library_id: &str, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let library_id = library_id.to_string();
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("parentId", library_id));
            q.push(("limit", limit.to_string()));
            // /Items/Latest returns a bare JSON array, not an ItemsResult.
            let items: Vec<BaseItemDto> = self.get("/Items/Latest", &q).await?;
            Ok(items.iter().map(map::media_item).collect())
        })
    }

    fn latest_of_kind(
        &self,
        kind: lumara_core::model::LibraryKind,
        limit: u32,
    ) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        use lumara_core::model::LibraryKind;
        // Without parentId, /Items/Latest looks across every library the user
        // can see; groupItems folds episodes into their show and tracks into
        // their album, as the per-library call does.
        let types = match kind {
            LibraryKind::Movies => "Movie",
            LibraryKind::Shows => "Episode",
            LibraryKind::Music => "Audio",
            _ => return Box::pin(async { Err(CoreError::Unsupported { platform: "server" }) }),
        };
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("includeItemTypes", types.to_string()));
            q.push(("groupItems", "true".to_string()));
            q.push(("limit", limit.to_string()));
            let items: Vec<BaseItemDto> = self.get("/Items/Latest", &q).await?;
            Ok(items.iter().map(map::media_item).collect())
        })
    }

    fn items(&self, query: &ItemQuery) -> BoxFuture<'_, CoreResult<Page<MediaItem>>> {
        let query = query.clone();
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            if query.taste_fields
                && let Some((_, fields)) = q.iter_mut().find(|(k, _)| *k == "fields")
            {
                fields.push(',');
                fields.push_str(TASTE_FIELDS);
            }
            q.extend(browse::items_query(&query));
            let mut req = HttpRequest::get(self.url("/Items", &q)?)
                .header("Authorization", &self.auth_header(None));
            if query.taste_fields {
                req = req.trimmed(TASTE_TRIM);
            }
            let r: ItemsResult = self.send_json(req).await?;
            Ok(Page {
                items: r.items.iter().map(map::media_item).collect(),
                total: r.total_record_count,
            })
        })
    }

    fn item(&self, id: &str) -> BoxFuture<'_, CoreResult<MediaItem>> {
        let id = id.to_string();
        Box::pin(async move {
            let d: BaseItemDto = self
                .get(&format!("/Items/{id}"), &[("userId", self.user_id()?)])
                .await?;
            let mut item = map::media_item(&d);
            // /Items/{id} ignores `fields`; fetch people separately only if missing.
            if item.people.is_empty() {
                let q = vec![
                    ("userId", self.user_id()?),
                    ("ids", id.clone()),
                    ("fields", DETAIL_FIELDS.into()),
                ];
                if let Ok(r) = self.get::<ItemsResult>("/Items", &q).await
                    && let Some(full) = r.items.first()
                {
                    item.people = map::media_item(full).people;
                }
            }
            Ok(item)
        })
    }

    fn seasons(&self, series_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let series_id = series_id.to_string();
        Box::pin(async move {
            let q = self.common_list_query(self.user_id()?);
            self.list(&format!("/Shows/{series_id}/Seasons"), &q).await
        })
    }

    fn episodes(
        &self,
        series_id: &str,
        season_id: &str,
    ) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let series_id = series_id.to_string();
        let season_id = season_id.to_string();
        Box::pin(async move {
            let mut q = self.common_list_query(self.user_id()?);
            q.push(("seasonId", season_id));
            self.list(&format!("/Shows/{series_id}/Episodes"), &q).await
        })
    }

    fn set_list_streams(&self, on: bool) {
        self.list_streams.set(on);
    }

    fn image_url(&self, image: &ImageRef, size: ImageSize) -> String {
        self.image(image, size, None)
    }

    fn blurred_image_url(&self, image: &ImageRef, size: ImageSize, blur: u8) -> String {
        self.image(image, size, Some(blur))
    }

    fn playback_info(&self, request: &PlaybackRequest) -> BoxFuture<'_, CoreResult<PlaybackInfo>> {
        let request = request.clone();
        Box::pin(async move { self.playback_info_impl(&request).await })
    }

    fn file_stream_url(
        &self,
        item_id: &str,
        source: &MediaSource,
        play_session_id: &str,
    ) -> String {
        self.file_stream_url_impl(item_id, source, play_session_id)
    }

    fn absolute_url(&self, relative: &str) -> String {
        self.absolute_url_impl(relative)
    }

    fn socket_url(&self) -> Option<String> {
        self.socket_url_impl()
    }

    fn subtitle_text(&self, relative: &str) -> BoxFuture<'_, CoreResult<String>> {
        let relative = relative.to_string();
        Box::pin(async move { self.subtitle_text_impl(&relative).await })
    }

    fn report_playback(&self, report: &ProgressReport) -> BoxFuture<'_, CoreResult<()>> {
        let report = report.clone();
        Box::pin(async move { self.report_impl(&report).await })
    }

    fn stop_encoding(&self, play_session_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let id = play_session_id.to_string();
        Box::pin(async move { self.stop_encoding_impl(&id).await })
    }

    fn speed_test(&self, bytes: u32) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.speed_test_impl(bytes))
    }

    fn conversion(&self) -> BoxFuture<'_, CoreResult<Option<Conversion>>> {
        Box::pin(self.conversion_impl())
    }

    fn set_played(&self, item_id: &str, played: bool) -> BoxFuture<'_, CoreResult<()>> {
        let id = item_id.to_string();
        Box::pin(async move { self.set_played_impl(&id, played).await })
    }

    fn media_segments(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaSegment>>> {
        let id = item_id.to_string();
        Box::pin(async move { self.segments_impl(&id).await })
    }

    fn trickplay(
        &self,
        item_id: &str,
        source_id: &str,
        min_width: u32,
    ) -> BoxFuture<'_, CoreResult<Option<TrickplayInfo>>> {
        let (item, source) = (item_id.to_string(), source_id.to_string());
        Box::pin(async move { self.trickplay_impl(&item, &source, min_width).await })
    }

    fn public_users(&self) -> BoxFuture<'_, CoreResult<Vec<PublicUser>>> {
        Box::pin(self.public_users_impl())
    }

    fn user_image_url(&self, user: &PublicUser, width: u32) -> Option<String> {
        self.user_image_url_impl(user, width)
    }

    fn user_policy(&self) -> BoxFuture<'_, CoreResult<UserPolicy>> {
        Box::pin(self.user_policy_impl())
    }

    fn set_favorite(&self, item_id: &str, favorite: bool) -> BoxFuture<'_, CoreResult<()>> {
        let id = item_id.to_string();
        Box::pin(async move { self.set_favorite_impl(&id, favorite).await })
    }

    fn collections(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(self.collections_impl())
    }

    fn item_collections(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let id = item_id.to_string();
        Box::pin(async move { self.item_collections_impl(&id).await })
    }

    fn collection_items(&self, collection_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let id = collection_id.to_string();
        Box::pin(async move { self.collection_items_impl(&id).await })
    }

    fn create_collection(
        &self,
        name: &str,
        item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<String>> {
        let (name, ids) = (name.to_string(), item_ids.to_vec());
        Box::pin(async move { self.create_collection_impl(&name, &ids).await })
    }

    fn add_to_collection(
        &self,
        collection_id: &str,
        item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (c, ids) = (collection_id.to_string(), item_ids.to_vec());
        Box::pin(async move { self.collection_change_impl(&c, &ids, true).await })
    }

    fn remove_from_collection(
        &self,
        collection_id: &str,
        item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (c, ids) = (collection_id.to_string(), item_ids.to_vec());
        Box::pin(async move { self.collection_change_impl(&c, &ids, false).await })
    }

    fn playlists(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(self.playlists_impl())
    }

    fn create_playlist(
        &self,
        name: &str,
        item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<String>> {
        let (name, ids) = (name.to_string(), item_ids.to_vec());
        Box::pin(async move { self.create_playlist_impl(&name, &ids).await })
    }

    fn add_to_playlist(
        &self,
        playlist_id: &str,
        item_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (p, ids) = (playlist_id.to_string(), item_ids.to_vec());
        Box::pin(async move { self.add_to_playlist_impl(&p, &ids).await })
    }

    fn playlist_entries(&self, playlist_id: &str) -> BoxFuture<'_, CoreResult<Vec<PlaylistEntry>>> {
        let p = playlist_id.to_string();
        Box::pin(async move { self.playlist_entries_impl(&p).await })
    }

    fn remove_from_playlist(
        &self,
        playlist_id: &str,
        entry_ids: &[String],
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (p, ids) = (playlist_id.to_string(), entry_ids.to_vec());
        Box::pin(async move { self.remove_from_playlist_impl(&p, &ids).await })
    }

    fn move_playlist_entry(
        &self,
        playlist_id: &str,
        entry_id: &str,
        index: u32,
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (p, e) = (playlist_id.to_string(), entry_id.to_string());
        Box::pin(async move { self.move_playlist_entry_impl(&p, &e, index).await })
    }

    fn filter_options(
        &self,
        parent_id: Option<&str>,
        kinds: &[ItemKind],
    ) -> BoxFuture<'_, CoreResult<FilterOptions>> {
        let (parent, kinds) = (parent_id.map(str::to_string), kinds.to_vec());
        Box::pin(async move { self.filter_options_impl(parent.as_deref(), &kinds).await })
    }

    fn live_channels(&self) -> BoxFuture<'_, CoreResult<Vec<Channel>>> {
        Box::pin(async move { self.live_channels_impl().await })
    }

    fn guide(
        &self,
        channel_ids: &[String],
        from: i64,
        to: i64,
    ) -> BoxFuture<'_, CoreResult<Vec<Program>>> {
        let ids = channel_ids.to_vec();
        Box::pin(async move { self.guide_impl(&ids, from, to).await })
    }

    fn program(&self, program_id: &str) -> BoxFuture<'_, CoreResult<Program>> {
        let id = program_id.to_string();
        Box::pin(async move { self.program_impl(&id).await })
    }

    fn recordings(&self) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        Box::pin(async move { self.recordings_impl().await })
    }

    fn timers(&self) -> BoxFuture<'_, CoreResult<Vec<Timer>>> {
        Box::pin(async move { self.timers_impl().await })
    }

    fn record(&self, program_id: &str, series: bool) -> BoxFuture<'_, CoreResult<()>> {
        let id = program_id.to_string();
        Box::pin(async move { self.record_impl(&id, series).await })
    }

    fn cancel_timer(&self, timer_id: &str, series: bool) -> BoxFuture<'_, CoreResult<()>> {
        let id = timer_id.to_string();
        Box::pin(async move { self.cancel_timer_impl(&id, series).await })
    }

    fn quick_connect_authorize(&self, code: &str) -> BoxFuture<'_, CoreResult<()>> {
        let code = code.to_string();
        Box::pin(async move { self.quick_connect_authorize_impl(&code).await })
    }

    fn album_tracks(&self, album_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let id = album_id.to_string();
        Box::pin(async move { self.album_tracks_impl(&id).await })
    }

    fn extras(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let id = item_id.to_string();
        Box::pin(async move { self.extras_impl(&id).await })
    }

    fn similar(&self, item_id: &str, limit: u32) -> BoxFuture<'_, CoreResult<Vec<MediaItem>>> {
        let id = item_id.to_string();
        Box::pin(async move { self.similar_impl(&id, limit).await })
    }

    fn identify_search(
        &self,
        item: &MediaItem,
        name: &str,
        year: Option<i32>,
    ) -> BoxFuture<'_, CoreResult<Vec<RemoteMatch>>> {
        let (item, name) = (item.clone(), name.to_string());
        Box::pin(async move { self.identify_search_impl(&item, &name, year).await })
    }

    fn find_subtitles(
        &self,
        item_id: &str,
        language: &str,
    ) -> BoxFuture<'_, CoreResult<Vec<lumara_core::subtitles::RemoteSubtitle>>> {
        let (id, language) = (item_id.to_string(), language.to_string());
        Box::pin(async move { self.find_subtitles_impl(&id, &language).await })
    }

    fn download_subtitle(&self, item_id: &str, subtitle_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let (id, subtitle) = (item_id.to_string(), subtitle_id.to_string());
        Box::pin(async move { self.download_subtitle_impl(&id, &subtitle).await })
    }

    fn identify_apply(&self, item_id: &str, choice: &RemoteMatch) -> BoxFuture<'_, CoreResult<()>> {
        let (id, choice) = (item_id.to_string(), choice.clone());
        Box::pin(async move { self.identify_apply_impl(&id, &choice).await })
    }

    fn refresh_metadata(&self, item_id: &str, replace_all: bool) -> BoxFuture<'_, CoreResult<()>> {
        let id = item_id.to_string();
        Box::pin(async move { self.refresh_metadata_impl(&id, replace_all).await })
    }

    fn metadata(&self, item_id: &str) -> BoxFuture<'_, CoreResult<MetadataEdit>> {
        let id = item_id.to_string();
        Box::pin(async move { self.metadata_impl(&id).await })
    }

    fn save_metadata(&self, item_id: &str, edit: &MetadataEdit) -> BoxFuture<'_, CoreResult<()>> {
        let (id, edit) = (item_id.to_string(), edit.clone());
        Box::pin(async move { self.save_metadata_impl(&id, &edit).await })
    }

    fn delete_item(&self, item_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let id = item_id.to_string();
        Box::pin(async move { self.delete_item_impl(&id).await })
    }

    fn report_capabilities(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.report_capabilities_impl())
    }

    fn is_admin(&self) -> BoxFuture<'_, CoreResult<bool>> {
        Box::pin(self.is_admin_impl())
    }

    fn live_sessions(&self) -> BoxFuture<'_, CoreResult<Vec<LiveSession>>> {
        Box::pin(self.live_sessions_impl())
    }

    fn activity(&self, start: u32, limit: u32) -> BoxFuture<'_, CoreResult<ActivityPage>> {
        Box::pin(self.activity_impl(start, limit))
    }

    fn send_message(&self, session_id: &str, text: &str) -> BoxFuture<'_, CoreResult<()>> {
        let (id, text) = (session_id.to_string(), text.to_string());
        Box::pin(async move { self.send_message_impl(&id, &text).await })
    }

    fn system_overview(&self) -> BoxFuture<'_, CoreResult<SystemOverview>> {
        Box::pin(self.system_overview_impl())
    }

    fn storage(&self) -> BoxFuture<'_, CoreResult<StorageInfo>> {
        Box::pin(self.storage_impl())
    }

    fn restart_server(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.restart_impl())
    }

    fn shutdown_server(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.shutdown_impl())
    }

    fn scheduled_tasks(&self) -> BoxFuture<'_, CoreResult<Vec<ScheduledTask>>> {
        Box::pin(self.scheduled_tasks_impl())
    }

    fn start_task(&self, task_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let id = task_id.to_string();
        Box::pin(async move { self.start_task_impl(&id).await })
    }

    fn stop_task(&self, task_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let id = task_id.to_string();
        Box::pin(async move { self.stop_task_impl(&id).await })
    }

    fn log_files(&self) -> BoxFuture<'_, CoreResult<Vec<LogFile>>> {
        Box::pin(self.log_files_impl())
    }

    fn log_file(&self, name: &str) -> BoxFuture<'_, CoreResult<String>> {
        let name = name.to_string();
        Box::pin(async move { self.log_file_impl(&name).await })
    }

    fn accounts(&self) -> Option<&dyn lumara_core::admin::accounts::AccountAdmin> {
        Some(self)
    }

    fn library_admin(&self) -> Option<&dyn lumara_core::admin::libraries::LibraryAdmin> {
        Some(self)
    }

    fn config_admin(&self) -> Option<&dyn lumara_core::admin::config::ConfigAdmin> {
        Some(self)
    }

    fn plugin_settings(
        &self,
    ) -> Option<&dyn lumara_core::admin::plugin_settings::PluginSettingsAdmin> {
        Some(self)
    }

    fn user_names(&self) -> BoxFuture<'_, CoreResult<Vec<String>>> {
        Box::pin(self.user_names_impl())
    }

    fn plugins(&self) -> BoxFuture<'_, CoreResult<Vec<InstalledPlugin>>> {
        Box::pin(self.plugins_impl())
    }

    fn set_plugin_enabled(
        &self,
        plugin_id: &str,
        version: &str,
        enabled: bool,
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (id, v) = (plugin_id.to_string(), version.to_string());
        Box::pin(async move { self.set_plugin_enabled_impl(&id, &v, enabled).await })
    }

    fn uninstall_plugin(&self, plugin_id: &str, version: &str) -> BoxFuture<'_, CoreResult<()>> {
        let (id, v) = (plugin_id.to_string(), version.to_string());
        Box::pin(async move { self.uninstall_plugin_impl(&id, &v).await })
    }

    fn plugin_image_url(&self, plugin_id: &str, version: &str) -> Option<String> {
        self.plugin_image_url_impl(plugin_id, version)
    }

    fn plugin_pages(&self) -> BoxFuture<'_, CoreResult<Vec<PluginPage>>> {
        Box::pin(self.plugin_pages_impl())
    }

    fn catalog(&self) -> BoxFuture<'_, CoreResult<Vec<CatalogPackage>>> {
        Box::pin(self.catalog_impl())
    }

    fn install_package(
        &self,
        name: &str,
        guid: &str,
        repository_url: &str,
    ) -> BoxFuture<'_, CoreResult<()>> {
        let (n, g, r) = (
            name.to_string(),
            guid.to_string(),
            repository_url.to_string(),
        );
        Box::pin(async move { self.install_package_impl(&n, &g, &r).await })
    }

    fn repositories(&self) -> BoxFuture<'_, CoreResult<Vec<Repository>>> {
        Box::pin(self.repositories_impl())
    }

    fn save_repositories(&self, list: Vec<Repository>) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.save_repositories_impl(list))
    }

    fn companion_info(&self) -> BoxFuture<'_, CoreResult<Option<CompanionInfo>>> {
        Box::pin(self.companion_info_impl())
    }

    fn user_list(&self, list: UserList) -> BoxFuture<'_, CoreResult<String>> {
        Box::pin(self.user_list_impl(list))
    }

    fn save_user_list(&self, list: UserList, json: String) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(self.save_user_list_impl(list, json))
    }

    fn reviews(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Vec<Review>>> {
        let item_id = item_id.to_string();
        Box::pin(async move { self.reviews_impl(&item_id).await })
    }

    fn save_review(
        &self,
        item_id: &str,
        rating: u8,
        text: &str,
    ) -> BoxFuture<'_, CoreResult<Review>> {
        let (item_id, text) = (item_id.to_string(), text.to_string());
        Box::pin(async move { self.save_review_impl(&item_id, rating, &text).await })
    }

    fn ratings(&self, item_id: &str) -> BoxFuture<'_, CoreResult<Ratings>> {
        let item_id = item_id.to_string();
        Box::pin(async move { self.ratings_impl(&item_id).await })
    }

    fn branding_image_url(
        &self,
        image: lumara_core::companion::BrandImage,
        version: u32,
    ) -> Option<String> {
        self.branding_image_url_impl(image, version)
    }

    fn companion_call(
        &self,
        method: lumara_core::http::Method,
        path: &str,
        body: Option<String>,
    ) -> BoxFuture<'_, CoreResult<String>> {
        let path = path.to_string();
        Box::pin(async move { self.companion_call_impl(method, &path, body).await })
    }

    fn companion_asset_url(&self, relative: &str) -> Option<String> {
        self.companion_asset_url_impl(relative)
    }

    fn delete_review(&self, item_id: &str) -> BoxFuture<'_, CoreResult<()>> {
        let item_id = item_id.to_string();
        Box::pin(async move { self.delete_review_impl(&item_id).await })
    }

    fn trickplay_sheet_url(
        &self,
        item_id: &str,
        source_id: &str,
        info: &TrickplayInfo,
        sheet: u32,
    ) -> String {
        self.trickplay_sheet_url_impl(item_id, source_id, info, sheet)
    }
}

impl<T: Transport> JellyfinClient<T> {
    /// Image endpoint: anonymous, so `<img src>` can load it without a header.
    fn image(&self, image: &ImageRef, size: ImageSize, blur: Option<u8>) -> String {
        let kind = match image.kind {
            ImageKind::Primary => "Primary",
            ImageKind::Backdrop => "Backdrop",
            ImageKind::Logo => "Logo",
            ImageKind::Thumb => "Thumb",
            ImageKind::Chapter(i) => {
                return self
                    .url(
                        &format!("/Items/{}/Images/Chapter/{i}", image.item_id),
                        &[
                            ("maxWidth", size.width.to_string()),
                            ("quality", size.quality.clamp(1, 100).to_string()),
                            ("tag", image.tag.clone()),
                        ],
                    )
                    .map(|u| u.to_string())
                    .unwrap_or_default();
            }
        };
        let mut q: Vec<(&str, String)> = vec![
            ("maxWidth", size.width.to_string()),
            ("quality", size.quality.clamp(1, 100).to_string()),
            ("tag", image.tag.clone()),
        ];
        if let Some(b) = blur {
            q.push(("blur", b.to_string()));
        }
        self.url(&format!("/Items/{}/Images/{kind}", image.item_id), &q)
            .map(|u| u.to_string())
            .unwrap_or_default()
    }
}

/// FNV-1a 64 (same derivation as `lumara_platform::device::user_device_id`).
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
