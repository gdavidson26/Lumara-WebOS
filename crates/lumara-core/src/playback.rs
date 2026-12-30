//! Server-neutral playback types: what a server says about a file, what the
//! app asks for, and what it reports back while playing.
//!
//! Jellyfin and Emby share these concepts (PlaybackInfo, media sources,
//! device profiles, progress reports), so adapters map their DTOs into these
//! and the decision logic in `lumara-playback` never sees a server type.
//!
//! Time on the wire is in "ticks" (100 ns units, 10,000,000 per second); the
//! helpers here convert so the UI can work in seconds.

use serde::{Deserialize, Serialize};

/// Ticks per second on Jellyfin/Emby (100-nanosecond units).
pub const TICKS_PER_SECOND: i64 = 10_000_000;

/// Seconds to server ticks.
pub fn seconds_to_ticks(seconds: f64) -> i64 {
    (seconds * TICKS_PER_SECOND as f64).round() as i64
}

/// Server ticks to seconds.
pub fn ticks_to_seconds(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND as f64
}

/// What a stream inside a file carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamKind {
    /// Picture.
    Video,
    /// Sound.
    Audio,
    /// Subtitles (embedded or external).
    Subtitle,
    /// Attachments, data tracks, cover art.
    Other,
}

/// Dynamic range of a video stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VideoRange {
    /// Standard dynamic range.
    #[default]
    Sdr,
    /// HDR10.
    Hdr10,
    /// HDR10+: HDR10 with its brightness set scene by scene. Screens without it
    /// show the plain HDR10 picture.
    Hdr10Plus,
    /// Hybrid log-gamma (broadcast HDR).
    Hlg,
    /// Dolby Vision with a picture other screens can show too (HDR10, HLG or
    /// SDR).
    DolbyVision,
    /// Dolby Vision only (profile 5, common in streaming copies): green and
    /// purple on anything that doesn't decode Dolby Vision.
    DolbyVisionOnly,
}

impl VideoRange {
    /// The format's own name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sdr => "SDR",
            Self::Hdr10 => "HDR10",
            Self::Hdr10Plus => "HDR10+",
            Self::Hlg => "HLG",
            Self::DolbyVision | Self::DolbyVisionOnly => "Dolby Vision",
        }
    }
}

/// What a Dolby Vision file has besides Dolby Vision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DolbyVisionFile {
    /// What a screen without Dolby Vision shows of it. SDR also stands for
    /// nothing usable ([`VideoRange::DolbyVisionOnly`]).
    pub without: VideoRange,
    /// Dolby Vision in a second layer, as on Blu-ray discs. TVs and browsers
    /// leave it out and show the first layer, which is HDR10.
    pub two_layers: bool,
}

/// One stream inside a media file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaStream {
    /// Stream index as the server numbers it (used to pick tracks).
    pub index: u32,
    /// Video, audio, subtitle...
    pub kind: StreamKind,
    /// Codec name in ffmpeg terms, lower case: "h264", "hevc", "aac", "ass"...
    pub codec: String,
    /// ISO 639 language code, if tagged.
    pub language: Option<String>,
    /// Human label from the server, e.g. "English - AAC - Stereo".
    pub display_title: String,
    /// The title the file itself gives the track ("Commentary"), which the
    /// server puts first in `display_title`.
    #[serde(default)]
    pub title: Option<String>,
    /// Audio channels.
    pub channels: Option<u32>,
    /// This stream's own bitrate in bits per second. Often missing or only
    /// the server's estimate.
    #[serde(default)]
    pub bitrate: Option<u64>,
    /// Video width in pixels.
    pub width: Option<u32>,
    /// Video height in pixels.
    pub height: Option<u32>,
    /// Video bit depth (8, 10, 12).
    pub bit_depth: Option<u32>,
    /// Video frames per second (23.976, 25, 59.94), for frame stepping.
    pub frame_rate: Option<f64>,
    /// Codec profile as reported by ffprobe, e.g. "Main 10".
    pub profile: Option<String>,
    /// Dynamic range.
    pub range: VideoRange,
    /// More about it when `range` is Dolby Vision.
    #[serde(default)]
    pub dolby: Option<DolbyVisionFile>,
    /// Default track flag.
    pub is_default: bool,
    /// Forced subtitles (signs and foreign dialogue only).
    pub is_forced: bool,
    /// Subtitle from a separate file next to the video.
    pub is_external: bool,
    /// Subtitle that is text (SRT, VTT, ASS) rather than images (PGS, DVD).
    pub is_text: bool,
    /// Where to download this subtitle when it's delivered as a separate
    /// file, relative to the server (the server fills it in per profile).
    pub delivery_url: Option<String>,
}

/// What the server says it's converting for this device right now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversion {
    /// The picture is passed on as it is in the file.
    pub video_copied: bool,
    /// The sound is passed on as it is in the file.
    pub audio_copied: bool,
    /// The picture's codec in the stream, in ffmpeg terms.
    pub video_codec: Option<String>,
    /// The sound's codec in the stream, in ffmpeg terms.
    pub audio_codec: Option<String>,
    /// The most the whole stream may use, in bits per second.
    pub bitrate: Option<u64>,
    /// Speakers in the stream.
    pub audio_channels: Option<u32>,
    /// Width of the picture in the stream.
    pub width: Option<u32>,
    /// Height of the picture in the stream.
    pub height: Option<u32>,
}

/// One playable version of an item (a movie can have several files).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSource {
    /// Source id (pass back when streaming and reporting).
    pub id: String,
    /// Display name ("4K HDR", "1080p"...), for version pickers.
    pub name: String,
    /// Container(s), comma separated in ffmpeg terms: "mkv", "mov,mp4,m4a".
    pub container: String,
    /// Overall bitrate in bits per second.
    pub bitrate: Option<u64>,
    /// File size in bytes.
    pub size: Option<u64>,
    /// Duration in ticks.
    pub runtime_ticks: Option<i64>,
    /// All streams.
    pub streams: Vec<MediaStream>,
    /// Audio stream the server would pick.
    pub default_audio: Option<u32>,
    /// Subtitle stream the server would pick (None = off).
    pub default_subtitle: Option<u32>,
    /// The server agrees the device can play the file as-is.
    pub supports_direct_play: bool,
    /// The server can remux without re-encoding video.
    pub supports_direct_stream: bool,
    /// HLS address when the server plans to convert (relative to the server).
    pub transcoding_url: Option<String>,
    /// Why the server wants to convert, in Jellyfin's words ("VideoCodecNotSupported"...).
    pub transcode_reasons: Vec<String>,
    /// Files attached inside the container (MKV fonts for styled subtitles).
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// Set for a live TV channel the server opened for this playback; sent
    /// back in reports so the server can close the tuner when it ends.
    #[serde(default)]
    pub live_stream_id: Option<String>,
}

/// A file attached inside a media file, usually a font for its subtitles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// Attachment index.
    pub index: u32,
    /// File name inside the container ("OpenSans-Semibold.ttf").
    pub file_name: String,
    /// MIME type as stored ("application/x-truetype-font", "font/otf"...).
    pub mime_type: String,
    /// Codec name from ffprobe ("ttf", "otf").
    pub codec: String,
    /// Where to download it, relative to the server.
    pub delivery_url: Option<String>,
}

impl Attachment {
    /// A TrueType or OpenType font (MKV muxers label them inconsistently,
    /// so the codec, MIME type and file name are all checked).
    pub fn is_font(&self) -> bool {
        let codec = self.codec.to_ascii_lowercase();
        let mime = self.mime_type.to_ascii_lowercase();
        let name = self.file_name.to_ascii_lowercase();
        matches!(codec.as_str(), "ttf" | "otf")
            || mime.contains("font")
            || mime.contains("opentype")
            || [".ttf", ".otf", ".ttc"].iter().any(|e| name.ends_with(e))
    }
}

impl MediaSource {
    /// Streams of one kind, in file order.
    pub fn streams_of(&self, kind: StreamKind) -> impl Iterator<Item = &MediaStream> {
        self.streams.iter().filter(move |s| s.kind == kind)
    }

    /// The first video stream, if any.
    pub fn video(&self) -> Option<&MediaStream> {
        self.streams_of(StreamKind::Video).next()
    }

    /// A stream by its server index.
    pub fn stream(&self, index: u32) -> Option<&MediaStream> {
        self.streams.iter().find(|s| s.index == index)
    }
}

/// The server's answer to "how can this device play this item?".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackInfo {
    /// Identifies this playback for progress reports and transcode cleanup.
    pub play_session_id: String,
    /// Versions of the item, best first.
    pub sources: Vec<MediaSource>,
}

/// How a file reaches the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayMethod {
    /// The original file, untouched.
    DirectPlay,
    /// Repackaged into a container the device opens; video not re-encoded.
    DirectStream,
    /// The server converts video and/or audio.
    Transcode,
}

impl PlayMethod {
    /// The value Jellyfin expects in progress reports.
    pub fn as_server_str(self) -> &'static str {
        match self {
            PlayMethod::DirectPlay => "DirectPlay",
            PlayMethod::DirectStream => "DirectStream",
            PlayMethod::Transcode => "Transcode",
        }
    }
}

/// What the app asks the server for before playing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlaybackRequest {
    /// Item to play.
    pub item_id: String,
    /// What this device can decode.
    pub profile: DeviceProfile,
    /// Bitrate cap in bits per second.
    pub max_bitrate: Option<u64>,
    /// Start position in ticks.
    pub start_ticks: Option<i64>,
    /// Chosen audio stream.
    pub audio_index: Option<u32>,
    /// Chosen subtitle stream (Some(-1) style "off" is `None` plus `subtitles_off`).
    pub subtitle_index: Option<u32>,
    /// Ask for no subtitles at all.
    pub subtitles_off: bool,
    /// Pick a specific version.
    pub media_source_id: Option<String>,
    /// Allow playing the original file. Turned off after a direct-play
    /// attempt failed in the player, so the server sends a stream instead.
    pub allow_direct_play: bool,
    /// Allow passing the original video and audio through in a new
    /// container (remux). Turned off when the viewer asks for a converted
    /// stream after the file failed to play.
    pub allow_stream_copy: bool,
    /// Allow converting video. False when "Never transcode video" is on.
    pub allow_video_transcode: bool,
    /// Allow converting audio only.
    pub allow_audio_transcode: bool,
}

/// Where in a playback a report comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressEvent {
    /// Playback began.
    Started,
    /// Periodic update (every ~10 s) or a pause/seek/track change.
    Progress,
    /// Playback ended or the player closed.
    Stopped,
}

/// A playback status report, which drives resume points and "watched".
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressReport {
    /// Which report this is.
    pub event: ProgressEvent,
    /// Item being played.
    pub item_id: String,
    /// Source being played.
    pub media_source_id: String,
    /// From [`PlaybackInfo::play_session_id`].
    pub play_session_id: String,
    /// Current position in ticks.
    pub position_ticks: i64,
    /// Paused right now.
    pub paused: bool,
    /// Muted right now.
    pub muted: bool,
    /// Volume 0–100.
    pub volume: u32,
    /// Current audio stream.
    pub audio_index: Option<u32>,
    /// Current subtitle stream (None = off).
    pub subtitle_index: Option<u32>,
    /// How the file is reaching the player.
    pub method: PlayMethod,
    /// The live stream being watched (live TV), from
    /// [`MediaSource::live_stream_id`].
    pub live_stream_id: Option<String>,
}

/// Kinds of skippable parts the server knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentKind {
    /// Opening titles.
    Intro,
    /// End credits.
    Outro,
    /// "Previously on".
    Recap,
    /// Next-episode preview after the credits.
    Preview,
    /// Ad break.
    Commercial,
}

/// A skippable part of an item, from the server's media segments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSegment {
    /// What kind of part.
    pub kind: SegmentKind,
    /// Start in seconds.
    pub start: f64,
    /// End in seconds.
    pub end: f64,
}

/// Trickplay (seek preview) tile sheets for one resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrickplayInfo {
    /// Thumbnail width in pixels (also the key in tile URLs).
    pub width: u32,
    /// Thumbnail height in pixels.
    pub height: u32,
    /// Thumbnails per row in a sheet.
    pub tile_width: u32,
    /// Thumbnails per column in a sheet.
    pub tile_height: u32,
    /// Total thumbnails.
    pub thumbnail_count: u32,
    /// Milliseconds between thumbnails.
    pub interval_ms: u32,
}

impl TrickplayInfo {
    /// Which sheet and which cell in it show `seconds`.
    /// Returns (sheet index, column, row).
    pub fn locate(&self, seconds: f64) -> (u32, u32, u32) {
        let per_sheet = (self.tile_width * self.tile_height).max(1);
        let n = ((seconds * 1000.0) / self.interval_ms.max(1) as f64)
            .floor()
            .max(0.0) as u32;
        let n = n.min(self.thumbnail_count.saturating_sub(1));
        let within = n % per_sheet;
        (
            n / per_sheet,
            within % self.tile_width.max(1),
            within / self.tile_width.max(1),
        )
    }
}

// --- Device profile ---------------------------------------------------------
//
// The shape Jellyfin and Emby expect in `POST /Items/{id}/PlaybackInfo`
// (`DeviceProfile`). Field names are serialized in PascalCase to match.
// Docs: https://jellyfin.org/docs/general/clients/codec-support/ and the
// `DeviceProfile` schema in the server's OpenAPI document.

/// Everything the server needs to decide how to deliver a file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct DeviceProfile {
    /// Shown in the server's dashboard.
    pub name: String,
    /// Cap for streams (bits per second).
    pub max_streaming_bitrate: Option<u64>,
    /// Cap for direct play of static files (bits per second).
    pub max_static_bitrate: Option<u64>,
    /// Formats the device opens as-is.
    pub direct_play_profiles: Vec<DirectPlayProfile>,
    /// What to convert to when direct play isn't possible.
    pub transcoding_profiles: Vec<TranscodingProfile>,
    /// Limits within supported codecs (profiles, levels, bit depth, size).
    pub codec_profiles: Vec<CodecProfile>,
    /// How each subtitle format can be delivered.
    pub subtitle_profiles: Vec<SubtitleProfile>,
}

/// "Video" or "Audio" profile type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ProfileKind {
    /// Video files.
    Video,
    /// Audio files.
    Audio,
}

/// A container + codec combination the device plays as-is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct DirectPlayProfile {
    /// Comma-separated containers ("mp4,m4v").
    pub container: String,
    /// Video or Audio.
    #[serde(rename = "Type")]
    pub kind: ProfileKind,
    /// Comma-separated video codecs ("h264,hevc"); empty for audio files.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub video_codec: String,
    /// Comma-separated audio codecs ("aac,opus").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub audio_codec: String,
}

/// What the server should convert to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct TranscodingProfile {
    /// Output container ("ts", "mp4", "aac").
    pub container: String,
    /// Video or Audio.
    #[serde(rename = "Type")]
    pub kind: ProfileKind,
    /// Comma-separated video codecs, preferred first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub video_codec: String,
    /// Comma-separated audio codecs, preferred first.
    pub audio_codec: String,
    /// "hls" or "http".
    pub protocol: String,
    /// "Streaming" (playback) or "Static" (downloads).
    pub context: String,
    /// Max audio channels for converted audio, e.g. "6".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_audio_channels: Option<String>,
    /// Minimum HLS segments before playback starts.
    pub min_segments: u32,
    /// Let the server stop transcoding when the player falls behind.
    pub break_on_non_key_frames: bool,
}

/// A rule limiting a codec (e.g. "HEVC only up to Main 10").
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct CodecProfile {
    /// "Video", "VideoAudio" or "Audio".
    #[serde(rename = "Type")]
    pub kind: String,
    /// Containers the rule is limited to, comma separated. `None` = all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// The codec(s) the rule applies to.
    pub codec: String,
    /// All must hold for direct play.
    pub conditions: Vec<ProfileCondition>,
}

/// One limit inside a [`CodecProfile`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ProfileCondition {
    /// "LessThanEqual", "EqualsAny", "NotEquals"...
    pub condition: String,
    /// "VideoBitDepth", "Width", "VideoProfile", "AudioChannels", "VideoRangeType"...
    pub property: String,
    /// Value(s), pipe-separated for EqualsAny.
    pub value: String,
    /// When false, a file missing this property still passes.
    pub is_required: bool,
}

/// How a subtitle format reaches the player.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SubtitleProfile {
    /// Subtitle format ("srt", "ass", "pgssub").
    pub format: String,
    /// "External" (separate download, rendered on device), "Embed" or "Encode" (burn in).
    pub method: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_round_trip() {
        assert_eq!(seconds_to_ticks(1.5), 15_000_000);
        assert!((ticks_to_seconds(15_000_000) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn trickplay_locates_tiles() {
        let t = TrickplayInfo {
            width: 320,
            height: 180,
            tile_width: 10,
            tile_height: 10,
            thumbnail_count: 250,
            interval_ms: 10_000,
        };
        assert_eq!(t.locate(0.0), (0, 0, 0));
        assert_eq!(t.locate(25.0), (0, 2, 0));
        assert_eq!(t.locate(110.0), (0, 1, 1));
        // 1005 s → thumbnail 100 → second sheet, first cell.
        assert_eq!(t.locate(1005.0), (1, 0, 0));
        // Past the end clamps to the last thumbnail (249 → sheet 2, cell 49).
        assert_eq!(t.locate(99_999.0), (2, 9, 4));
    }

    #[test]
    fn profile_serializes_in_server_shape() {
        let p = DeviceProfile {
            name: "Lumara".into(),
            direct_play_profiles: vec![DirectPlayProfile {
                container: "mp4".into(),
                kind: ProfileKind::Video,
                video_codec: "h264".into(),
                audio_codec: "aac".into(),
            }],
            ..Default::default()
        };
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["DirectPlayProfiles"][0]["Type"], "Video");
        assert_eq!(json["DirectPlayProfiles"][0]["VideoCodec"], "h264");
        assert_eq!(json["Name"], "Lumara");
    }
}
