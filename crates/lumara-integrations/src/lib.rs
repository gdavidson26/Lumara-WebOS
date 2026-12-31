//! # lumara-integrations
//!
//! Client side of Lumara's integrations.
//!
//! - **Companion gateway** ([`Gateway`]): Seerr requests and discovery, the
//!   watchlist, the calendar, downloads and the *arr tools, all reached
//!   *through the Lumara Companion plugin* on the user's own server. Seerr,
//!   Radarr, Sonarr, Lidarr, Bazarr, Prowlarr, Shoko, Jellystat and the
//!   download clients keep their keys and internal addresses in the plugin
//!   (encrypted at rest); none of them reach this crate or the device. Seerr
//!   calls run as the viewer's own Seerr account (the plugin tells Seerr who
//!   is asking), so no one signs in to Seerr separately.
//! - **Trakt / Simkl / AniList** (Phase 13): strictly opt-in scrobbling with an
//!   explicit consent screen and a local log of everything sent. These will be
//!   the only features that send data to a third party.
//!
//! The gateway is a thin typed layer over
//! [`MediaServer::companion_call`](lumara_core::server::MediaServer::companion_call):
//! it builds paths and parses the shapes in [`lumara_core::requests`]. Paths
//! are built by small pure functions so they're unit-tested without a server.

use lumara_core::admin::companion::{Integration, IntegrationEdit, TestResult};
use lumara_core::http::Method;
use lumara_core::requests::{
    ArrItemInfo, BrowseOption, CalendarEntry, DiscoverPage, Downloads, IssuePage, NewIssue,
    NewRequest, QuotaInfo, RequestFeatures, RequestPage, SeerrUserAudit, ServerOption,
    ServiceHealth, TagSyncResult, TitleDetails, WatchlistItem, WriteResult,
};
use lumara_core::server::MediaServer;
use lumara_core::subtitles::{BazarrFetch, BazarrSearch, FetchState};
use lumara_core::watching::{NowWatching, WatchOverview};
use lumara_core::{CoreError, CoreResult};
use serde::de::DeserializeOwned;

/// A discovery row (Seerr's discover sliders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiscoverRow {
    /// Trending films and shows this week.
    Trending,
    /// Popular films.
    PopularMovies,
    /// Popular shows.
    PopularTv,
    /// Films coming out soon.
    UpcomingMovies,
    /// Shows starting soon.
    UpcomingTv,
    /// Films in a TMDB genre.
    MovieGenre(u64),
    /// Shows in a TMDB genre.
    TvGenre(u64),
    /// Shows from a TV network (TMDB network id).
    Network(u64),
    /// Films from a studio (TMDB company id).
    Studio(u64),
}

impl DiscoverRow {
    /// The plugin path for one page of this row.
    pub fn path(self, page: u32) -> String {
        let page = page.max(1);
        let (slider, id) = match self {
            DiscoverRow::Trending => ("trending", None),
            DiscoverRow::PopularMovies => ("movies", None),
            DiscoverRow::PopularTv => ("tv", None),
            DiscoverRow::UpcomingMovies => ("movies-upcoming", None),
            DiscoverRow::UpcomingTv => ("tv-upcoming", None),
            DiscoverRow::MovieGenre(id) => ("movie-genre", Some(id)),
            DiscoverRow::TvGenre(id) => ("tv-genre", Some(id)),
            DiscoverRow::Network(id) => ("tv-network", Some(id)),
            DiscoverRow::Studio(id) => ("movie-studio", Some(id)),
        };
        match id {
            Some(id) => format!("Requests/Discover/{slider}?id={id}&page={page}"),
            None => format!("Requests/Discover/{slider}?page={page}"),
        }
    }

    /// For network and studio rows: the plugin's company kind and the id.
    pub fn company(self) -> Option<(&'static str, u64)> {
        match self {
            DiscoverRow::Network(id) => Some(("network", id)),
            DiscoverRow::Studio(id) => Some(("studio", id)),
            _ => None,
        }
    }

    /// Stable id for focus groups and keys ("trending", "movie-genre-28").
    pub fn key(self) -> String {
        match self {
            DiscoverRow::Trending => "trending".into(),
            DiscoverRow::PopularMovies => "movies".into(),
            DiscoverRow::PopularTv => "tv".into(),
            DiscoverRow::UpcomingMovies => "movies-upcoming".into(),
            DiscoverRow::UpcomingTv => "tv-upcoming".into(),
            DiscoverRow::MovieGenre(id) => format!("movie-genre-{id}"),
            DiscoverRow::TvGenre(id) => format!("tv-genre-{id}"),
            DiscoverRow::Network(id) => format!("tv-network-{id}"),
            DiscoverRow::Studio(id) => format!("movie-studio-{id}"),
        }
    }

    /// Parses [`DiscoverRow::key`] (used in routes).
    pub fn from_key(key: &str) -> Option<Self> {
        let fixed = match key {
            "trending" => Some(DiscoverRow::Trending),
            "movies" => Some(DiscoverRow::PopularMovies),
            "tv" => Some(DiscoverRow::PopularTv),
            "movies-upcoming" => Some(DiscoverRow::UpcomingMovies),
            "tv-upcoming" => Some(DiscoverRow::UpcomingTv),
            _ => None,
        };
        if fixed.is_some() {
            return fixed;
        }
        let (kind, id) = key.rsplit_once('-')?;
        let id: u64 = id.parse().ok()?;
        match kind {
            "movie-genre" => Some(DiscoverRow::MovieGenre(id)),
            "tv-genre" => Some(DiscoverRow::TvGenre(id)),
            "tv-network" => Some(DiscoverRow::Network(id)),
            "movie-studio" => Some(DiscoverRow::Studio(id)),
            _ => None,
        }
    }
}

/// What to do with a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestAction {
    /// Approve (managers).
    Approve,
    /// Decline (managers).
    Decline,
    /// Withdraw (the requester while pending, or a manager).
    Cancel,
}

impl RequestAction {
    fn verb(self) -> &'static str {
        match self {
            RequestAction::Approve => "approve",
            RequestAction::Decline => "decline",
            RequestAction::Cancel => "cancel",
        }
    }
}

/// Percent-encodes a query value.
fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// Path for a Seerr search.
pub fn search_path(query: &str, page: u32) -> String {
    format!(
        "Requests/Search?query={}&page={}",
        enc(query.trim()),
        page.max(1)
    )
}

/// Path for a request list.
pub fn requests_path(everyone: bool, filter: &str, page: u32) -> String {
    format!(
        "Requests?scope={}&filter={}&page={}",
        if everyone { "all" } else { "mine" },
        enc(filter),
        page.max(1)
    )
}

/// Path for the calendar between two `yyyy-mm-dd` dates (end exclusive).
pub fn calendar_path(start: &str, end: &str) -> String {
    format!("Calendar?start={}&end={}", enc(start), enc(end))
}

/// Typed access to the plugin's request, calendar, download and *arr endpoints.
pub struct Gateway<'a> {
    server: &'a dyn MediaServer,
}

impl<'a> Gateway<'a> {
    /// Wraps a signed-in server.
    pub fn new(server: &'a dyn MediaServer) -> Self {
        Self { server }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> CoreResult<T> {
        let text = self.server.companion_call(method, path, body).await?;
        serde_json::from_str(&text).map_err(|e| CoreError::Decode(e.to_string()))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> CoreResult<T> {
        self.call(Method::Get, path, None).await
    }

    fn json<T: serde::Serialize>(body: &T) -> Option<String> {
        // Serializing these plain structs can't fail; send nothing rather than unwrap.
        serde_json::to_string(body).ok()
    }

    /// What the signed-in person can use. A server without the plugin, or a
    /// plugin from before Phase 6, gives the empty set.
    pub async fn features(&self) -> CoreResult<RequestFeatures> {
        match self.get("Requests/Features").await {
            Err(CoreError::NoCompanion) => Ok(RequestFeatures::default()),
            other => other,
        }
    }

    /// Searches Seerr (a trailing year narrows it).
    pub async fn search(&self, query: &str, page: u32) -> CoreResult<DiscoverPage> {
        self.get(&search_path(query, page)).await
    }

    /// One page of a discovery row.
    pub async fn discover(&self, row: DiscoverRow, page: u32) -> CoreResult<DiscoverPage> {
        self.get(&row.path(page)).await
    }

    /// Genres to browse ("movie" or "tv").
    pub async fn genres(&self, media_type: &str) -> CoreResult<Vec<BrowseOption>> {
        self.get(&format!("Requests/Genres/{}", enc(media_type)))
            .await
    }

    /// TV networks (`network`) or film studios (`studio`) to browse, with
    /// logos: the Discover set, or just `id`.
    pub async fn companies(&self, kind: &str, id: Option<u64>) -> CoreResult<Vec<BrowseOption>> {
        let path = match id {
            Some(id) => format!("Requests/Companies/{}?id={id}", enc(kind)),
            None => format!("Requests/Companies/{}", enc(kind)),
        };
        self.get(&path).await
    }

    /// A title page.
    pub async fn title(&self, media_type: &str, tmdb_id: u64) -> CoreResult<TitleDetails> {
        self.get(&format!("Requests/Title/{}/{tmdb_id}", enc(media_type)))
            .await
    }

    /// The Seerr page for a library item (film, show, season or episode).
    pub async fn title_for_item(&self, item_id: &str) -> CoreResult<TitleDetails> {
        self.get(&format!("Requests/ForItem/{}", enc(item_id)))
            .await
    }

    /// Recommendations (`similar` false) or similar titles.
    pub async fn related(
        &self,
        media_type: &str,
        tmdb_id: u64,
        similar: bool,
        page: u32,
    ) -> CoreResult<DiscoverPage> {
        let kind = if similar {
            "similar"
        } else {
            "recommendations"
        };
        self.get(&format!(
            "Requests/Title/{}/{tmdb_id}/{kind}?page={}",
            enc(media_type),
            page.max(1)
        ))
        .await
    }

    /// Servers, profiles and folders for an advanced request.
    pub async fn options(&self, media_type: &str, is4k: bool) -> CoreResult<Vec<ServerOption>> {
        self.get(&format!("Requests/Options/{}?is4k={is4k}", enc(media_type)))
            .await
    }

    /// Makes a request.
    pub async fn request(&self, request: &NewRequest) -> CoreResult<WriteResult> {
        self.call(Method::Post, "Requests", Self::json(request))
            .await
    }

    /// The person's requests, or everyone's (for people who manage them).
    pub async fn requests(
        &self,
        everyone: bool,
        filter: &str,
        page: u32,
    ) -> CoreResult<RequestPage> {
        self.get(&requests_path(everyone, filter, page)).await
    }

    /// Approves, declines or withdraws a request.
    pub async fn request_action(&self, id: u64, action: RequestAction) -> CoreResult<WriteResult> {
        self.call(
            Method::Post,
            &format!("Requests/{id}/{}", action.verb()),
            None,
        )
        .await
    }

    /// The person's request quotas.
    pub async fn quota(&self) -> CoreResult<QuotaInfo> {
        self.get("Requests/Quota").await
    }

    /// Problem reports ("open", "resolved" or "all").
    pub async fn issues(&self, filter: &str, page: u32) -> CoreResult<IssuePage> {
        self.get(&format!(
            "Requests/Issues?filter={}&page={}",
            enc(filter),
            page.max(1)
        ))
        .await
    }

    /// One problem report with its whole conversation.
    pub async fn issue(&self, issue_id: u64) -> CoreResult<lumara_core::requests::IssueInfo> {
        self.get(&format!("Requests/Issues/{issue_id}")).await
    }

    /// Reports a problem.
    pub async fn report(&self, issue: &NewIssue) -> CoreResult<WriteResult> {
        self.call(Method::Post, "Requests/Issues", Self::json(issue))
            .await
    }

    /// Comments on a problem report.
    pub async fn comment(&self, issue_id: u64, message: &str) -> CoreResult<WriteResult> {
        let body = serde_json::json!({ "Message": message }).to_string();
        self.call(
            Method::Post,
            &format!("Requests/Issues/{issue_id}/Comment"),
            Some(body),
        )
        .await
    }

    /// Marks a report fixed (`resolved` true) or opens it again.
    pub async fn issue_status(&self, issue_id: u64, resolved: bool) -> CoreResult<WriteResult> {
        let status = if resolved { "resolved" } else { "open" };
        self.call(
            Method::Post,
            &format!("Requests/Issues/{issue_id}/{status}"),
            None,
        )
        .await
    }

    /// Lets the server request what comes next for this person (or not).
    pub async fn set_auto_request(&self, on: bool) -> CoreResult<()> {
        let body = serde_json::json!({ "AutoRequest": on }).to_string();
        self.server
            .companion_call(Method::Put, "Requests/Preferences", Some(body))
            .await
            .map(|_| ())
    }

    /// The watchlist, newest first (synced with Seerr by the plugin).
    pub async fn watchlist(&self) -> CoreResult<Vec<WatchlistItem>> {
        self.get("Watchlist").await
    }

    /// Adds a library item to the watchlist.
    pub async fn watch_item(&self, item_id: &str) -> CoreResult<WriteResult> {
        let body = serde_json::json!({ "ItemId": item_id }).to_string();
        self.call(Method::Post, "Watchlist", Some(body)).await
    }

    /// Adds a title that may not be in the library yet.
    pub async fn watch_title(
        &self,
        media_type: &str,
        tmdb_id: u64,
        title: &str,
    ) -> CoreResult<WriteResult> {
        let body =
            serde_json::json!({ "MediaType": media_type, "TmdbId": tmdb_id, "Title": title })
                .to_string();
        self.call(Method::Post, "Watchlist", Some(body)).await
    }

    /// Removes a title from the watchlist.
    pub async fn unwatch(&self, media_type: &str, tmdb_id: u64) -> CoreResult<WriteResult> {
        self.call(
            Method::Delete,
            &format!("Watchlist/{}/{tmdb_id}", enc(media_type)),
            None,
        )
        .await
    }

    /// Calendar entries between two `yyyy-mm-dd` dates (end exclusive, at most 62 days).
    pub async fn calendar(&self, start: &str, end: &str) -> CoreResult<Vec<CalendarEntry>> {
        self.get(&calendar_path(start, end)).await
    }

    /// The download list.
    pub async fn downloads(&self) -> CoreResult<Downloads> {
        self.get("Downloads").await
    }

    /// What Radarr/Sonarr/Bazarr know about a library item (admins).
    pub async fn arr_item(&self, item_id: &str) -> CoreResult<ArrItemInfo> {
        self.get(&format!("Arr/Item/{}", enc(item_id))).await
    }

    /// Starts a release search, or a Bazarr subtitle search (admins).
    pub async fn arr_search(&self, item_id: &str, subtitles: bool) -> CoreResult<WriteResult> {
        let what = if subtitles { "Subtitles" } else { "Search" };
        self.call(
            Method::Post,
            &format!("Arr/Item/{}/{what}", enc(item_id)),
            None,
        )
        .await
    }

    /// What Bazarr has for a film or episode. It may still be searching: ask
    /// again then. [`CoreError::NoCompanion`] without Bazarr (or with a plugin
    /// from before this).
    pub async fn bazarr_subtitles(&self, item_id: &str) -> CoreResult<BazarrSearch> {
        self.get(&format!("Subtitles/{}", enc(item_id))).await
    }

    /// Has Bazarr download one of its results.
    pub async fn bazarr_download(&self, item_id: &str, hit: &str) -> CoreResult<FetchState> {
        let path = format!("Subtitles/{}/{}", enc(item_id), enc(hit));
        let f: BazarrFetch = self.call(Method::Post, &path, None).await?;
        Ok(f.state)
    }

    /// How that download is going.
    pub async fn bazarr_progress(&self, item_id: &str, hit: &str) -> CoreResult<FetchState> {
        let path = format!("Subtitles/{}/{}", enc(item_id), enc(hit));
        Ok(self.get::<BazarrFetch>(&path).await?.state)
    }

    /// The apps' health (admins).
    pub async fn health(&self) -> CoreResult<Vec<ServiceHealth>> {
        self.get("Arr/Health").await
    }

    /// Jellystat's numbers for everything playing right now (admins). A plugin
    /// from before 1.5 counts as "not linked".
    pub async fn now_watching(&self) -> CoreResult<NowWatching> {
        match self.get("Jellystat/NowPlaying").await {
            Err(CoreError::NoCompanion) => Ok(NowWatching::default()),
            other => other,
        }
    }

    /// The watch history of the last 7, 30 or 90 days from Jellystat (admins).
    pub async fn watch_overview(&self, days: u32) -> CoreResult<WatchOverview> {
        match self.get(&format!("Jellystat/Overview?days={days}")).await {
            Err(CoreError::NoCompanion) => Ok(WatchOverview::default()),
            other => other,
        }
    }

    /// The services the plugin can link to, and which are (admins).
    pub async fn integrations(&self) -> CoreResult<Vec<Integration>> {
        self.get("Integrations").await
    }

    /// Saves a service's address or key; what's `None` stays as it is (admins).
    pub async fn save_integration(
        &self,
        kind: &str,
        edit: &IntegrationEdit,
    ) -> CoreResult<Integration> {
        self.call(
            Method::Put,
            &format!("Integrations/{}", enc(kind)),
            Self::json(edit),
        )
        .await
    }

    /// Forgets a service (admins).
    pub async fn remove_integration(&self, kind: &str) -> CoreResult<()> {
        let path = format!("Integrations/{}", enc(kind));
        self.server
            .companion_call(Method::Delete, &path, None)
            .await
            .map(|_| ())
    }

    /// Asks the plugin to reach a service with what's saved (admins).
    pub async fn test_integration(&self, kind: &str) -> CoreResult<TestResult> {
        let path = format!("Integrations/{}/Test", enc(kind));
        self.call(Method::Post, &path, None).await
    }

    /// Copies the *arr tags now (admins).
    pub async fn tag_sync(&self) -> CoreResult<TagSyncResult> {
        self.call(Method::Post, "Arr/TagSync", None).await
    }

    /// Every Jellyfin user next to their Seerr account (admins).
    pub async fn seerr_users(&self) -> CoreResult<Vec<SeerrUserAudit>> {
        self.get("Requests/Users").await
    }

    /// Adds Jellyfin users to Seerr (admins).
    pub async fn import_users(&self, user_ids: &[String]) -> CoreResult<WriteResult> {
        let body = serde_json::json!({ "UserIds": user_ids }).to_string();
        self.call(Method::Post, "Requests/Users/Import", Some(body))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_paths_and_keys_round_trip() {
        assert_eq!(
            DiscoverRow::Trending.path(0),
            "Requests/Discover/trending?page=1"
        );
        assert_eq!(
            DiscoverRow::MovieGenre(28).path(2),
            "Requests/Discover/movie-genre?id=28&page=2"
        );
        for row in [
            DiscoverRow::Trending,
            DiscoverRow::PopularMovies,
            DiscoverRow::PopularTv,
            DiscoverRow::UpcomingMovies,
            DiscoverRow::UpcomingTv,
            DiscoverRow::MovieGenre(28),
            DiscoverRow::TvGenre(18),
            DiscoverRow::Network(49),
            DiscoverRow::Studio(2),
        ] {
            assert_eq!(DiscoverRow::from_key(&row.key()), Some(row));
        }
        assert_eq!(DiscoverRow::from_key("movie-genre-x"), None);
        assert_eq!(DiscoverRow::from_key("nope"), None);
        assert_eq!(DiscoverRow::Network(49).company(), Some(("network", 49)));
        assert_eq!(DiscoverRow::Studio(2).company(), Some(("studio", 2)));
        assert_eq!(DiscoverRow::TvGenre(18).company(), None);
    }

    #[test]
    fn queries_are_encoded() {
        assert_eq!(
            search_path(" Amélie & co ", 1),
            "Requests/Search?query=Am%C3%A9lie+%26+co&page=1"
        );
        assert_eq!(
            requests_path(true, "pending", 3),
            "Requests?scope=all&filter=pending&page=3"
        );
        assert_eq!(
            calendar_path("2026-10-19", "2026-10-26"),
            "Calendar?start=2026-10-19&end=2026-10-26"
        );
    }
}
