//! # lumara-mock: a mock Jellyfin server for development and tests
//!
//! Implements the subset of the Jellyfin 12 API that Lumara uses, with
//! fixture libraries and generated artwork (with BlurHash), so UI work never
//! needs a real server and edge cases are reproducible. **Never shipped.**
//!
//! - `cargo xtask mock-server` serves it on the LAN for the dev build.
//! - Tests use [`InProcessTransport`], which calls the router directly with
//!   no sockets at all.
//!
//! Sign-in: user **demo** with password **demo**, or user **kids** with no
//! password (test-only fixtures, not real credentials). Quick Connect codes
//! approve themselves after [`QUICK_CONNECT_DELAY`], or immediately via
//! `POST /Mock/QuickConnect/Approve`.

#![allow(missing_docs)] // Test tool; handlers mirror the Jellyfin API.

mod art;
pub mod devlog;
mod fixtures;
mod playback;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lumara_core::http::{BoxFuture, HttpRequest, HttpResponse, Method, Transport};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use tower_http::cors::CorsLayer;

use fixtures::Fixture;

/// How long a Quick Connect code waits before approving itself.
pub const QUICK_CONNECT_DELAY: Duration = Duration::from_secs(4);
/// Mock server id.
pub const SERVER_ID: &str = "mock0000000000000000000000000000";

#[derive(Default)]
struct Inner {
    tokens: HashMap<String, (String, String)>, // token -> (user id, user name)
    signed_in: HashMap<(String, String), String>, // (device, user id) -> token
    // secret -> (code, created, who approved it: id and name)
    quick: HashMap<String, (String, Instant, Option<Who>)>,
    counter: u64,
}

/// Shared mock state.
#[derive(Clone)]
pub struct MockState {
    inner: Arc<Mutex<Inner>>,
    items: Arc<Vec<Fixture>>,
    latency: Duration,
}

impl MockState {
    fn next_id(&self, prefix: &str) -> String {
        let mut i = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        i.counter += 1;
        format!("{prefix}{:028x}", i.counter * 0x9e37_79b9)
    }

    fn user_for(&self, headers: &HeaderMap) -> Option<(String, String)> {
        let token = self.token_of(headers)?;
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .tokens
            .get(&token)
            .cloned()
    }

    /// The request's token, if it's one this server handed out.
    fn token_of(&self, headers: &HeaderMap) -> Option<String> {
        let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
        let token = auth.split("Token=\"").nth(1)?.split('"').next()?;
        self.knows_token(token).then(|| token.to_string())
    }

    /// Whether this server handed out `token` (media addresses carry it in
    /// the query instead of a header).
    fn knows_token(&self, token: &str) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .tokens
            .contains_key(token)
    }

    /// Signs someone in. Like Jellyfin, that ends the same person's earlier
    /// sign-in on the same device.
    fn issue(&self, headers: &HeaderMap, user_id: &str, user_name: &str) -> Value {
        let token = self.next_id("tok");
        let device = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split("DeviceId=\"").nth(1)?.split('"').next())
            .unwrap_or_default();
        let mut i = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        i.tokens
            .insert(token.clone(), (user_id.to_string(), user_name.to_string()));
        let place = (device.to_string(), user_id.to_string());
        if let Some(earlier) = i.signed_in.insert(place, token.clone()) {
            i.tokens.remove(&earlier);
        }
        json!({ "User": { "Id": user_id, "Name": user_name }, "AccessToken": token, "ServerId": SERVER_ID })
    }
}

/// Options for [`router`].
#[derive(Debug, Clone, Default)]
pub struct MockOptions {
    /// Extra delay added to every response, to test loading states.
    pub latency: Duration,
}

/// Builds the mock server.
pub fn router(options: MockOptions) -> Router {
    let state = MockState {
        inner: Arc::default(),
        items: Arc::new(fixtures::all()),
        latency: options.latency,
    };
    Router::new()
        .route("/System/Info/Public", get(public_info))
        .route("/Users/AuthenticateByName", post(auth_by_name))
        .route("/Users/Public", get(public_users))
        .route("/QuickConnect/Enabled", get(|| async { Json(true) }))
        .route("/QuickConnect/Initiate", post(qc_initiate))
        .route("/QuickConnect/Connect", get(qc_connect))
        .route("/QuickConnect/Authorize", post(qc_authorize))
        .route("/Users/AuthenticateWithQuickConnect", post(qc_auth))
        .route("/Mock/QuickConnect/Approve", post(qc_approve))
        .route("/Sessions/Logout", post(logout))
        .route("/UserViews", get(user_views))
        .route("/UserItems/Resume", get(resume))
        .route("/Shows/NextUp", get(next_up))
        .route("/Items/Latest", get(latest))
        .route("/Items", get(items))
        .route("/Items/Filters", get(filters))
        .route("/Genres", get(genres))
        .route("/Years", get(years))
        .route("/Items/{id}", get(item))
        .route("/Shows/{id}/Seasons", get(seasons))
        .route("/Shows/{id}/Episodes", get(episodes))
        .route("/Items/{id}/Images/{kind}", get(image))
        .merge(playback::routes())
        // The dev web build runs on another port, so allow cross-origin calls.
        .layer(CorsLayer::very_permissive())
        .with_state(state)
}

async fn delay(s: &MockState) {
    if !s.latency.is_zero() {
        tokio::time::sleep(s.latency).await;
    }
}

fn unauthorized() -> Response {
    StatusCode::UNAUTHORIZED.into_response()
}

async fn public_info() -> Json<Value> {
    Json(json!({
        "Id": SERVER_ID, "ServerName": "Lumara Mock Server", "Version": "12.2.0",
        "ProductName": "Jellyfin Server", "StartupWizardCompleted": true
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthBody {
    username: String,
    #[serde(default)]
    pw: String,
}

/// The people shown on the sign-in screen. Like Jellyfin 12, it says everyone
/// has a password; only trying shows that "kids" doesn't.
async fn public_users(State(s): State<MockState>) -> Json<Value> {
    delay(&s).await;
    Json(json!([
        { "Id": "user-demo", "Name": "demo", "HasPassword": true },
        { "Id": "user-kids", "Name": "kids", "HasPassword": true },
    ]))
}

async fn auth_by_name(
    State(s): State<MockState>,
    headers: HeaderMap,
    Json(b): Json<AuthBody>,
) -> Response {
    delay(&s).await;
    match (b.username.to_lowercase().as_str(), b.pw.as_str()) {
        ("demo", "demo") => Json(s.issue(&headers, "user-demo", "demo")).into_response(),
        ("kids", "") => Json(s.issue(&headers, "user-kids", "kids")).into_response(),
        _ => unauthorized(),
    }
}

async fn qc_initiate(State(s): State<MockState>) -> Json<Value> {
    let secret = s.next_id("sec");
    let code = format!(
        "{:06}",
        (secret.len() as u64 * 7919
            + s.inner.lock().unwrap_or_else(|p| p.into_inner()).counter * 104_729)
            % 1_000_000
    );
    s.inner
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .quick
        .insert(secret.clone(), (code.clone(), Instant::now(), None));
    Json(json!({ "Secret": secret, "Code": code, "Authenticated": false }))
}

/// A user's id and name.
type Who = (String, String);

#[derive(Deserialize)]
struct SecretQuery {
    secret: String,
}

/// Who approved the code; `None` inside while nobody has. By itself it's demo.
fn qc_approved(s: &MockState, secret: &str) -> Option<Option<Who>> {
    let i = s.inner.lock().unwrap_or_else(|p| p.into_inner());
    i.quick.get(secret).map(|(_, created, approved)| {
        let late = created.elapsed() >= QUICK_CONNECT_DELAY;
        approved
            .clone()
            .or_else(|| late.then(|| ("user-demo".into(), "demo".into())))
    })
}

async fn qc_connect(State(s): State<MockState>, Query(q): Query<SecretQuery>) -> Response {
    match qc_approved(&s, &q.secret) {
        Some(ok) => {
            Json(json!({ "Secret": q.secret, "Authenticated": ok.is_some() })).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SecretBody {
    secret: String,
}

async fn qc_auth(
    State(s): State<MockState>,
    headers: HeaderMap,
    Json(b): Json<SecretBody>,
) -> Response {
    match qc_approved(&s, &b.secret) {
        Some(Some((id, name))) => Json(s.issue(&headers, &id, &name)).into_response(),
        _ => unauthorized(),
    }
}

#[derive(Deserialize)]
struct CodeQuery {
    code: String,
}

async fn qc_approve(State(s): State<MockState>, Query(q): Query<CodeQuery>) -> StatusCode {
    let mut i = s.inner.lock().unwrap_or_else(|p| p.into_inner());
    for (code, _, approved) in i.quick.values_mut() {
        if *code == q.code {
            *approved = Some(("user-demo".into(), "demo".into()));
            return StatusCode::NO_CONTENT;
        }
    }
    StatusCode::NOT_FOUND
}

/// Jellyfin's own approval: the code signs in the person it names.
async fn qc_authorize(State(s): State<MockState>, Query(q): Query<AuthorizeQuery>) -> Response {
    let name = q.user_id.trim_start_matches("user-").to_string();
    let mut i = s.inner.lock().unwrap_or_else(|p| p.into_inner());
    for (code, _, approved) in i.quick.values_mut() {
        if *code == q.code {
            *approved = Some((q.user_id, name));
            return Json(true).into_response();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthorizeQuery {
    code: String,
    user_id: String,
}

async fn logout(State(s): State<MockState>, headers: HeaderMap) -> StatusCode {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(token) = auth
            .split("Token=\"")
            .nth(1)
            .and_then(|t| t.split('"').next())
    {
        s.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .tokens
            .remove(token);
    }
    StatusCode::NO_CONTENT
}

/// Renders a fixture as a BaseItemDto.
fn dto(s: &MockState, f: &Fixture) -> Value {
    let mut image_tags = serde_json::Map::new();
    let mut hashes = serde_json::Map::new();
    let mut add = |kind: &str| {
        let t = art::tag(&f.id, kind);
        image_tags.insert(kind.into(), json!(t));
        if let Some(h) = art::blurhash(&f.id, kind) {
            hashes.insert(kind.into(), json!({ t: h }));
        }
    };
    add("Primary");
    // Like real Jellyfin libraries: films and shows have logos and thumbs;
    // seasons and episodes don't (episodes borrow the series' logo).
    if matches!(f.kind, "Movie" | "Series") {
        add("Logo");
        add("Thumb");
    }
    let backdrop_tag = art::tag(&f.id, "Backdrop");
    if let Some(h) = art::blurhash(&f.id, "Backdrop") {
        hashes.insert("Backdrop".into(), json!({ backdrop_tag.clone(): h }));
    }
    let mut v = json!({
        "Id": f.id, "Name": f.name, "Type": f.kind, "ServerId": SERVER_ID,
        "ProductionYear": f.year, "Overview": f.overview, "Genres": f.genres,
        "CommunityRating": f.rating, "OfficialRating": f.official_rating,
        "RunTimeTicks": f.runtime_minutes.map(|m| m as i64 * 60 * 10_000_000),
        "ImageTags": image_tags, "BackdropImageTags": [backdrop_tag], "ImageBlurHashes": hashes,
        "UserData": {
            "Played": f.played, "IsFavorite": f.favorite,
            "PlaybackPositionTicks": f.resume_seconds.map(|r| r as i64 * 10_000_000).unwrap_or(0),
            "PlayedPercentage": match (f.resume_seconds, f.runtime_minutes) {
                (Some(r), Some(m)) if m > 0 => Some(r as f64 / (m as f64 * 60.0) * 100.0),
                _ => None,
            },
        },
    });
    if let (Some(series_id), Some(obj)) = (&f.series_id, v.as_object_mut()) {
        let series = s.items.iter().find(|x| &x.id == series_id);
        obj.insert("SeriesId".into(), json!(series_id));
        if let Some(season) = &f.season_id {
            obj.insert("SeasonId".into(), json!(season));
        }
        obj.insert("SeriesName".into(), json!(series.map(|x| x.name.clone())));
        obj.insert(
            "SeriesPrimaryImageTag".into(),
            json!(art::tag(series_id, "Primary")),
        );
        obj.insert("ParentLogoItemId".into(), json!(series_id));
        obj.insert(
            "ParentLogoImageTag".into(),
            json!(art::tag(series_id, "Logo")),
        );
        obj.insert("ParentBackdropItemId".into(), json!(series_id));
        obj.insert(
            "ParentBackdropImageTags".into(),
            json!([art::tag(series_id, "Backdrop")]),
        );
        obj.insert("IndexNumber".into(), json!(f.index));
        obj.insert("ParentIndexNumber".into(), json!(f.parent_index));
        // Series-level blurhashes under the parent's tags.
        let hashes = obj
            .get_mut("ImageBlurHashes")
            .and_then(Value::as_object_mut);
        if let Some(h) = hashes {
            for kind in ["Primary", "Backdrop"] {
                if let Some(bh) = art::blurhash(series_id, kind) {
                    let entry = h.entry(kind).or_insert_with(|| json!({}));
                    if let Some(m) = entry.as_object_mut() {
                        m.insert(art::tag(series_id, kind), json!(bh));
                    }
                }
            }
        }
    } else if f.kind == "Season"
        && let Some(obj) = v.as_object_mut()
    {
        obj.insert("IndexNumber".into(), json!(f.index));
    }
    if f.kind == "Series"
        && let Some(obj) = v.as_object_mut()
    {
        obj.insert("ChildCount".into(), json!(1));
        obj.insert(
            "People".into(),
            json!([
                { "Id": "p-koro", "Name": "Koro", "Role": "The llama", "Type": "Actor" },
            ]),
        );
    } else if f.kind == "Movie"
        && let Some(obj) = v.as_object_mut()
    {
        obj.insert(
            "People".into(),
            json!([
                { "Id": "p-dir", "Name": "Blender Studio", "Role": "Director", "Type": "Director" },
            ]),
        );
    }
    v
}

fn page(s: &MockState, list: Vec<&Fixture>, start: usize, limit: usize) -> Json<Value> {
    let total = list.len();
    let items: Vec<Value> = list
        .into_iter()
        .skip(start)
        .take(limit)
        .map(|f| dto(s, f))
        .collect();
    Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ListQuery {
    parent_id: Option<String>,
    search_term: Option<String>,
    include_item_types: Option<String>,
    sort_by: Option<String>,
    sort_order: Option<String>,
    start_index: Option<usize>,
    limit: Option<usize>,
    ids: Option<String>,
    season_id: Option<String>,
    filters: Option<String>,
}

async fn user_views(State(s): State<MockState>, headers: HeaderMap) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let items: Vec<Value> = fixtures::LIBRARIES
        .iter()
        .map(|(id, name, ct)| {
            let t = art::tag(id, "Primary");
            json!({ "Id": id, "Name": name, "Type": "CollectionFolder", "CollectionType": ct,
                    "ImageTags": { "Primary": t }, "ImageBlurHashes": { "Primary": { t: art::blurhash(id, "Primary") } } })
        })
        .collect();
    Json(json!({ "Items": items, "TotalRecordCount": items.len() })).into_response()
}

async fn resume(State(s): State<MockState>, headers: HeaderMap) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let list: Vec<&Fixture> = s
        .items
        .iter()
        .filter(|f| f.resume_seconds.is_some())
        .collect();
    page(&s, list, 0, 50).into_response()
}

/// What `/Shows/NextUp` is asked about.
#[derive(serde::Deserialize)]
struct NextUpQuery {
    #[serde(rename = "seriesId")]
    series_id: Option<String>,
}

async fn next_up(
    State(s): State<MockState>,
    headers: HeaderMap,
    Query(q): Query<NextUpQuery>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    // First unplayed episode of each series that has a played episode; for one
    // series, also when none was played yet, as Jellyfin does.
    let mut out = Vec::new();
    let wanted = |f: &&Fixture| q.series_id.as_ref().is_none_or(|id| *id == f.id);
    for series in s.items.iter().filter(|f| f.kind == "Series").filter(wanted) {
        let eps: Vec<&Fixture> = s
            .items
            .iter()
            .filter(|f| f.kind == "Episode" && f.series_id.as_deref() == Some(&series.id))
            .collect();
        if (q.series_id.is_some() || eps.iter().any(|e| e.played))
            && let Some(next) = eps.iter().find(|e| !e.played)
        {
            out.push(*next);
        }
    }
    page(&s, out, 0, 50).into_response()
}

async fn latest(
    State(s): State<MockState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let mut list: Vec<&Fixture> = s
        .items
        .iter()
        .filter(|f| match q.parent_id.as_deref() {
            Some(lib) => f.library == lib && matches!(f.kind, "Movie" | "Series"),
            // No library: across all of them, by type (Jellyfin groups episodes
            // into their show, which the mock's Series fixtures stand in for).
            None => match q.include_item_types.as_deref() {
                Some("Movie") => f.kind == "Movie",
                Some("Episode") => f.kind == "Series",
                _ => false,
            },
        })
        .collect();
    list.sort_by_key(|f| f.added_days_ago);
    let items: Vec<Value> = list
        .into_iter()
        .take(q.limit.unwrap_or(16))
        .map(|f| dto(&s, f))
        .collect();
    Json(Value::Array(items)).into_response()
}

async fn items(
    State(s): State<MockState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let types: Option<HashSet<String>> = q
        .include_item_types
        .as_ref()
        .filter(|t| !t.is_empty())
        .map(|t| t.split(',').map(str::to_string).collect());
    let ids: Option<HashSet<String>> = q
        .ids
        .as_ref()
        .map(|t| t.split(',').map(str::to_string).collect());
    let search = q
        .search_term
        .as_ref()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty());
    let mut list: Vec<&Fixture> = s
        .items
        .iter()
        .filter(|f| ids.as_ref().is_none_or(|ids| ids.contains(&f.id)))
        .filter(|f| q.parent_id.as_ref().is_none_or(|p| f.library == p.as_str()))
        .filter(|f| match &types {
            Some(t) => t.contains(f.kind),
            None => matches!(f.kind, "Movie" | "Series") || ids.is_some(),
        })
        .filter(|f| {
            search
                .as_ref()
                .is_none_or(|s| f.name.to_lowercase().contains(s))
        })
        .filter(|f| q.filters.as_deref() != Some("IsFavorite") || f.favorite)
        .collect();
    match q
        .sort_by
        .as_deref()
        .unwrap_or("SortName")
        .split(',')
        .next()
        .unwrap_or("SortName")
    {
        "DateCreated" => list.sort_by_key(|f| f.added_days_ago),
        "PremiereDate" => list.sort_by_key(|f| std::cmp::Reverse(f.year)),
        "CommunityRating" => list.sort_by(|a, b| {
            b.rating
                .partial_cmp(&a.rating)
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        _ => list.sort_by(|a, b| a.name.cmp(&b.name)),
    }
    if q.sort_order.as_deref() == Some("Descending")
        && q.sort_by
            .as_deref()
            .unwrap_or("SortName")
            .starts_with("SortName")
    {
        list.reverse();
    }
    page(&s, list, q.start_index.unwrap_or(0), q.limit.unwrap_or(100)).into_response()
}

async fn item(State(s): State<MockState>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    match s.items.iter().find(|f| f.id == id) {
        Some(f) => Json(dto(&s, f)).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn seasons(
    State(s): State<MockState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let list: Vec<&Fixture> = s
        .items
        .iter()
        .filter(|f| f.kind == "Season" && f.series_id.as_deref() == Some(&id))
        .collect();
    page(&s, list, 0, 100).into_response()
}

/// The genres and years films and shows can be filtered by.
async fn genres(State(s): State<MockState>, headers: HeaderMap) -> Response {
    let names: BTreeSet<_> = s.items.iter().flat_map(|f| f.genres.clone()).collect();
    named_list(&s, &headers, names.into_iter().map(|n| n.to_string())).await
}

async fn years(State(s): State<MockState>, headers: HeaderMap) -> Response {
    let years: BTreeSet<_> = s.items.iter().filter_map(|f| f.year).collect();
    named_list(&s, &headers, years.into_iter().map(|y| y.to_string())).await
}

async fn named_list(
    s: &MockState,
    headers: &HeaderMap,
    names: impl Iterator<Item = String>,
) -> Response {
    let items: Vec<_> = names.map(|n| json!({ "Name": n })).collect();
    delay(s).await;
    if s.user_for(headers).is_none() {
        return unauthorized();
    }
    Json(json!({ "Items": items })).into_response()
}

async fn filters(
    State(s): State<MockState>,
    headers: HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    // Like Jellyfin 12.4: nothing without a library.
    if !q.keys().any(|k| k.eq_ignore_ascii_case("parentId")) {
        return Json(json!({ "Genres": [], "Years": [] })).into_response();
    }
    let genres: BTreeSet<&str> = s.items.iter().flat_map(|f| f.genres.clone()).collect();
    let years: BTreeSet<_> = s.items.iter().filter_map(|f| f.year).collect();
    Json(json!({ "Genres": genres, "Years": years })).into_response()
}

async fn episodes(
    State(s): State<MockState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<ListQuery>,
) -> Response {
    delay(&s).await;
    if s.user_for(&headers).is_none() {
        return unauthorized();
    }
    let list: Vec<&Fixture> = s
        .items
        .iter()
        .filter(|f| f.kind == "Episode" && f.series_id.as_deref() == Some(&id))
        .filter(|f| {
            q.season_id
                .as_ref()
                .is_none_or(|sid| f.season_id.as_deref() == Some(sid))
        })
        .collect();
    page(&s, list, 0, 500).into_response()
}

async fn image(State(s): State<MockState>, Path((id, kind)): Path<(String, String)>) -> Response {
    let title = s
        .items
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.name.clone())
        .or_else(|| {
            fixtures::LIBRARIES
                .iter()
                .find(|l| l.0 == id)
                .map(|l| l.1.to_string())
        })
        .unwrap_or_default();
    let svg = art::svg(&id, &title, &kind);
    Response::builder()
        .header(header::CONTENT_TYPE, "image/svg+xml")
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(svg))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// A [`Transport`] that calls the mock router in-process (no sockets), for tests.
pub struct InProcessTransport {
    router: Router,
}

impl InProcessTransport {
    /// Wraps a mock router.
    pub fn new(router: Router) -> Self {
        Self { router }
    }
}

impl Transport for InProcessTransport {
    fn send(&self, req: HttpRequest) -> BoxFuture<'_, CoreResult<HttpResponse>> {
        let router = self.router.clone();
        Box::pin(async move {
            let path_and_query = match req.url.query() {
                Some(q) => format!("{}?{q}", req.url.path()),
                None => req.url.path().to_string(),
            };
            let mut b = axum::http::Request::builder()
                .method(match req.method {
                    Method::Get => "GET",
                    Method::Post => "POST",
                    Method::Delete => "DELETE",
                    Method::Put => "PUT",
                })
                .uri(path_and_query);
            for (k, v) in &req.headers {
                b = b.header(k, v);
            }
            if req.body.is_some()
                && !req
                    .headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            {
                b = b.header("Content-Type", "application/json");
            }
            let request = b
                .body(Body::from(req.body.unwrap_or_default()))
                .map_err(|e| CoreError::Network(e.to_string()))?;
            let resp = router
                .oneshot(request)
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            let status = resp.status().as_u16();
            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            Ok(HttpResponse {
                status,
                body: String::from_utf8_lossy(&bytes).into_owned(),
            })
        })
    }
}
