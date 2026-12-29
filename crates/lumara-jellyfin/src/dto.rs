//! Jellyfin API types (the subset Lumara reads).
//!
//! Field names follow Jellyfin's PascalCase JSON. Every field is optional or
//! defaulted, and unknown fields are ignored, so a newer server adding or
//! dropping a field never breaks parsing. Checked against the 12.2.0 OpenAPI
//! spec: <https://api.jellyfin.org/openapi/jellyfin-openapi-stable.json>

// BTreeMap, not HashMap: std's hash works in 64 bits, which the JavaScript build
// for older TVs has to emulate, and maps this small don't need hashing.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// `GET /System/Info/Public`
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PublicSystemInfo {
    pub id: String,
    pub server_name: String,
    pub version: String,
    pub product_name: String,
    pub startup_wizard_completed: Option<bool>,
}

/// Body of `POST /Users/AuthenticateByName`
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct AuthenticateUserByName<'a> {
    pub username: &'a str,
    pub pw: &'a str,
}

/// Body of `POST /Users/AuthenticateWithQuickConnect`
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct QuickConnectDto<'a> {
    pub secret: &'a str,
}

/// Reply of the Quick Connect endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct QuickConnectResult {
    pub authenticated: bool,
    pub secret: String,
    pub code: String,
}

/// Reply of both sign-in endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthenticationResult {
    pub user: Option<UserDto>,
    pub access_token: Option<String>,
    pub server_id: Option<String>,
}

/// A Jellyfin user.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct UserDto {
    pub id: String,
    pub name: String,
}

/// Wrapper for list endpoints.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ItemsResult {
    pub items: Vec<BaseItemDto>,
    pub total_record_count: Option<u32>,
}

/// Per-user playback state.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct UserItemDataDto {
    pub played: bool,
    pub is_favorite: bool,
    pub played_percentage: Option<f64>,
    pub playback_position_ticks: Option<i64>,
    pub unplayed_item_count: Option<u32>,
}

/// A `{ "Name": ... }` pair (studios, networks).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NameDto {
    pub name: String,
}

/// A name with its item id (artists on albums and tracks).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NameIdDto {
    pub name: String,
    pub id: String,
}

/// Just the size of a media source, from item details.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SourceSizeDto {
    pub id: String,
    pub name: Option<String>,
    pub size: Option<u64>,
    /// Only the fields needed for a version's resolution.
    pub media_streams: Vec<SourceStreamDto>,
}

/// The bit of a stream a version picker needs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SourceStreamDto {
    #[serde(rename = "Type")]
    pub kind: String,
    pub height: Option<u32>,
}

/// A chapter marker.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ChapterDto {
    pub start_position_ticks: i64,
    pub name: Option<String>,
    pub image_tag: Option<String>,
}

/// A credited person.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BaseItemPerson {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub primary_image_tag: Option<String>,
    pub image_blur_hashes: BTreeMap<String, BTreeMap<String, Option<String>>>,
}

/// The main item type.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BaseItemDto {
    pub id: String,
    pub name: String,
    #[serde(rename = "Type")]
    pub kind: String,
    pub collection_type: Option<String>,
    pub production_year: Option<i32>,
    pub overview: Option<String>,
    pub taglines: Vec<String>,
    pub official_rating: Option<String>,
    pub community_rating: Option<f32>,
    pub critic_rating: Option<f32>,
    pub run_time_ticks: Option<i64>,
    pub genres: Vec<String>,
    pub image_tags: BTreeMap<String, String>,
    pub backdrop_image_tags: Vec<String>,
    /// image type → (tag → blurhash)
    pub image_blur_hashes: BTreeMap<String, BTreeMap<String, Option<String>>>,
    pub series_id: Option<String>,
    pub season_id: Option<String>,
    pub series_name: Option<String>,
    pub series_primary_image_tag: Option<String>,
    pub chapters: Vec<ChapterDto>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    pub album_primary_image_tag: Option<String>,
    pub artist_items: Vec<NameIdDto>,
    pub album_artists: Vec<NameIdDto>,
    pub index_number: Option<u32>,
    pub parent_index_number: Option<u32>,
    pub parent_backdrop_item_id: Option<String>,
    pub parent_backdrop_image_tags: Vec<String>,
    pub parent_logo_item_id: Option<String>,
    pub parent_logo_image_tag: Option<String>,
    pub parent_thumb_item_id: Option<String>,
    pub parent_thumb_image_tag: Option<String>,
    pub user_data: Option<UserItemDataDto>,
    pub provider_ids: BTreeMap<String, String>,
    pub premiere_date: Option<String>,
    pub end_date: Option<String>,
    pub production_locations: Vec<String>,
    pub studios: Vec<NameDto>,
    /// Tags (TMDB keywords on most libraries). Only with `fields=Tags`.
    pub tags: Vec<String>,
    pub media_sources: Vec<SourceSizeDto>,
    pub people: Vec<BaseItemPerson>,
    /// Streams of the default version; `/Items/{id}` includes them.
    pub media_streams: Vec<MediaStreamDto>,
    pub child_count: Option<u32>,
    /// Whether the signed-in user may delete this item (asked for with `Fields=CanDelete`).
    pub can_delete: Option<bool>,
    /// A playlist entry's own id (only in `/Playlists/{id}/Items`).
    pub playlist_item_id: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// media source id → (width → trickplay info). Only with `fields=Trickplay`.
    pub trickplay: BTreeMap<String, BTreeMap<String, TrickplayInfoDto>>,
}

// --- Playback -----------------------------------------------------------------

/// Body of `POST /Items/{id}/PlaybackInfo`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackInfoDto<'a> {
    pub user_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_streaming_bitrate: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time_ticks: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_stream_index: Option<u32>,
    /// -1 turns subtitles off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_stream_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_source_id: Option<&'a str>,
    pub device_profile: &'a lumara_core::playback::DeviceProfile,
    pub enable_direct_play: bool,
    pub enable_direct_stream: bool,
    pub enable_transcoding: bool,
    pub allow_video_stream_copy: bool,
    pub allow_audio_stream_copy: bool,
    pub auto_open_live_stream: bool,
}

/// Reply of `POST /Items/{id}/PlaybackInfo`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PlaybackInfoResponse {
    pub media_sources: Vec<MediaSourceInfo>,
    pub play_session_id: Option<String>,
    /// "NotAllowed", "NoCompatibleStream" or "RateLimitExceeded".
    pub error_code: Option<String>,
}

/// One version of an item. In 12.x the transcode reasons are not a field;
/// they're the `TranscodeReasons` query parameter of `TranscodingUrl`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaSourceInfo {
    pub id: String,
    pub live_stream_id: Option<String>,
    pub name: Option<String>,
    pub container: Option<String>,
    pub bitrate: Option<u64>,
    pub size: Option<u64>,
    pub run_time_ticks: Option<i64>,
    pub media_streams: Vec<MediaStreamDto>,
    pub default_audio_stream_index: Option<i64>,
    pub default_subtitle_stream_index: Option<i64>,
    pub supports_direct_play: bool,
    pub supports_direct_stream: bool,
    pub supports_transcoding: bool,
    pub transcoding_url: Option<String>,
    #[serde(rename = "ETag")]
    pub etag: Option<String>,
    pub media_attachments: Vec<MediaAttachmentDto>,
}

/// A file attached to a media source (fonts in MKV files).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaAttachmentDto {
    pub index: i64,
    pub codec: Option<String>,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub delivery_url: Option<String>,
}

/// One stream inside a media source.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaStreamDto {
    pub index: i64,
    #[serde(rename = "Type")]
    pub kind: String,
    pub codec: Option<String>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub display_title: Option<String>,
    pub channels: Option<u32>,
    pub bit_rate: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bit_depth: Option<u32>,
    /// The stream's real frame rate (ffprobe's r_frame_rate).
    pub real_frame_rate: Option<f64>,
    pub profile: Option<String>,
    pub video_range_type: Option<String>,
    pub is_default: bool,
    pub is_forced: bool,
    pub is_external: bool,
    pub is_text_subtitle_stream: bool,
    pub delivery_url: Option<String>,
}

/// Body of `POST /Sessions/Playing[/Progress|/Stopped]`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackProgressInfo<'a> {
    pub item_id: &'a str,
    pub media_source_id: &'a str,
    pub play_session_id: &'a str,
    pub position_ticks: i64,
    pub is_paused: bool,
    pub is_muted: bool,
    pub volume_level: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_stream_index: Option<u32>,
    /// -1 = subtitles off.
    pub subtitle_stream_index: i64,
    pub play_method: &'a str,
    pub can_seek: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_stream_id: Option<&'a str>,
}

/// Reply of `GET /MediaSegments/{itemId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaSegmentsResult {
    pub items: Vec<MediaSegmentDto>,
}

/// One media segment.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaSegmentDto {
    #[serde(rename = "Type")]
    pub kind: String,
    pub start_ticks: i64,
    pub end_ticks: i64,
}

/// Trickplay tiles at one resolution.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TrickplayInfoDto {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    pub interval: u32,
}
