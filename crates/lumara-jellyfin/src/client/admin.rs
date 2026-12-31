//! Administration endpoints for [`JellyfinClient`]: the admin check, live
//! sessions, the activity log and on-screen messages. Field names checked
//! against the Jellyfin 12.2 OpenAPI document (`/api-docs/openapi.json`).
//!
//! The DTOs live here rather than in `dto.rs` because nothing else uses
//! them. Only the fields Lumara shows are read; serde ignores the rest.

use lumara_core::admin::{
    ActivityEntry, ActivityPage, LiveSession, NowPlaying, PlayMethod, Severity,
};
use lumara_core::http::{HttpRequest, Transport};
use lumara_core::playback::Conversion;
use lumara_core::{CoreError, CoreResult, model::ItemKind};
use serde::{Deserialize, Serialize};

use super::JellyfinClient;
use crate::dto::BaseItemDto;

/// Jellyfin counts time in 100-nanosecond ticks.
const TICKS_PER_SECOND: f64 = 10_000_000.0;

/// How recently a session must have been active to be listed (seconds).
/// Jellyfin's own dashboard uses 960 (16 minutes).
const ACTIVE_WITHIN: u32 = 960;

/// How long a message stays on the viewer's screen.
const MESSAGE_MS: u32 = 10_000;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserDto {
    #[serde(default)]
    policy: Option<PolicyDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PolicyDto {
    #[serde(default)]
    is_administrator: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SessionDto {
    id: String,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    device_name: Option<String>,
    #[serde(default)]
    now_playing_item: Option<BaseItemDto>,
    #[serde(default)]
    play_state: Option<PlayStateDto>,
    #[serde(default)]
    transcoding_info: Option<TranscodingDto>,
    #[serde(default)]
    supported_commands: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlayStateDto {
    #[serde(default)]
    position_ticks: Option<i64>,
    #[serde(default)]
    is_paused: bool,
    #[serde(default)]
    play_method: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TranscodingDto {
    #[serde(default)]
    transcode_reasons: Vec<String>,
    #[serde(default)]
    is_video_direct: bool,
    #[serde(default)]
    is_audio_direct: bool,
    #[serde(default)]
    video_codec: Option<String>,
    #[serde(default)]
    audio_codec: Option<String>,
    #[serde(default)]
    bitrate: Option<u64>,
    #[serde(default)]
    audio_channels: Option<u32>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

impl From<TranscodingDto> for Conversion {
    fn from(d: TranscodingDto) -> Self {
        Self {
            video_copied: d.is_video_direct,
            audio_copied: d.is_audio_direct,
            video_codec: d.video_codec.map(|c| c.to_ascii_lowercase()),
            audio_codec: d.audio_codec.map(|c| c.to_ascii_lowercase()),
            bitrate: d.bitrate,
            audio_channels: d.audio_channels,
            width: d.width,
            height: d.height,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ActivityResult {
    #[serde(default)]
    items: Vec<ActivityDto>,
    #[serde(default)]
    total_record_count: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ActivityDto {
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    short_overview: Option<String>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    date: String,
    #[serde(default)]
    severity: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct MessageDto<'a> {
    header: &'a str,
    text: &'a str,
    timeout_ms: u32,
}

impl<T: Transport> JellyfinClient<T> {
    pub(super) async fn is_admin_impl(&self) -> CoreResult<bool> {
        let me: UserDto = self.get("/Users/Me", &[]).await?;
        Ok(me.policy.is_some_and(|p| p.is_administrator))
    }

    pub(super) async fn live_sessions_impl(&self) -> CoreResult<Vec<LiveSession>> {
        let list: Vec<SessionDto> = self
            .get(
                "/Sessions",
                &[("activeWithinSeconds", ACTIVE_WITHIN.to_string())],
            )
            .await?;
        let mut out: Vec<LiveSession> = list.into_iter().map(session).collect();
        // Playing first, then by user name, so the list doesn't jump around.
        out.sort_by(|a, b| {
            b.now_playing
                .is_some()
                .cmp(&a.now_playing.is_some())
                .then_with(|| a.user_name.cmp(&b.user_name))
        });
        Ok(out)
    }

    /// This device's own session, which every user may read.
    pub(super) async fn conversion_impl(&self) -> CoreResult<Option<Conversion>> {
        let own: Vec<SessionDto> = self
            .get("/Sessions", &[("deviceId", self.device_id())])
            .await?;
        Ok(own
            .into_iter()
            .find_map(|s| s.transcoding_info)
            .map(Conversion::from))
    }

    pub(super) async fn activity_impl(&self, start: u32, limit: u32) -> CoreResult<ActivityPage> {
        let r: ActivityResult = self
            .get(
                "/System/ActivityLog/Entries",
                &[
                    ("startIndex", start.to_string()),
                    ("limit", limit.to_string()),
                ],
            )
            .await?;
        Ok(ActivityPage {
            entries: r.items.into_iter().map(activity).collect(),
            total: r.total_record_count,
        })
    }

    pub(super) async fn report_capabilities_impl(&self) -> CoreResult<()> {
        // Jellyfin 10.9+ only lists a client as a session once it reports
        // capabilities (the stock web client does this at start-up).
        let body = r#"{"PlayableMediaTypes":["Video","Audio"],"SupportedCommands":[],"SupportsMediaControl":false,"SupportsPersistentIdentifier":true}"#;
        let req =
            HttpRequest::post_json(self.url("/Sessions/Capabilities/Full", &[])?, body.into())
                .header("Authorization", &self.auth_header(None));
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(()),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn send_message_impl(&self, session_id: &str, text: &str) -> CoreResult<()> {
        let body = MessageDto {
            header: "",
            text,
            timeout_ms: MESSAGE_MS,
        };
        let body = serde_json::to_string(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        let req = HttpRequest::post_json(
            self.url(&format!("/Sessions/{session_id}/Message"), &[])?,
            body,
        )
        .header("Authorization", &self.auth_header(None));
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(()),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }
}

fn session(d: SessionDto) -> LiveSession {
    let now_playing = d.now_playing_item.as_ref().map(|item| {
        let state = d.play_state.as_ref();
        let media = crate::map::media_item(item);
        let square_art = matches!(media.kind, ItemKind::Track | ItemKind::Album);
        // An episode's own picture is its still; a film's is an upright poster.
        let art = if square_art || media.kind == ItemKind::Episode {
            media.primary.or(media.thumb).or(media.backdrop)
        } else {
            media.thumb.or(media.backdrop).or(media.primary)
        };
        NowPlaying {
            art,
            square_art,
            item_id: item.id.clone(),
            title: now_playing_title(item),
            position: state
                .and_then(|s| s.position_ticks)
                .map_or(0.0, |t| t as f64 / TICKS_PER_SECOND),
            duration: item
                .run_time_ticks
                .map_or(0.0, |t| t as f64 / TICKS_PER_SECOND),
            paused: state.is_some_and(|s| s.is_paused),
            method: state
                .and_then(|s| s.play_method.as_deref())
                .map_or(PlayMethod::Unknown, PlayMethod::parse),
            reasons: d
                .transcoding_info
                .as_ref()
                .map(|t| t.transcode_reasons.clone())
                .unwrap_or_default(),
        }
    });
    LiveSession {
        id: d.id,
        user_name: d.user_name.unwrap_or_default(),
        client: d.client.unwrap_or_default(),
        device: d.device_name.unwrap_or_default(),
        now_playing,
        can_message: d.supported_commands.iter().any(|c| c == "DisplayMessage"),
    }
}

/// "Severance · S1:E3 · Half Loop" for episodes, else the title.
fn now_playing_title(item: &BaseItemDto) -> String {
    match (
        &item.series_name,
        item.parent_index_number,
        item.index_number,
    ) {
        (Some(series), Some(s), Some(e)) => format!("{series} · S{s}:E{e} · {}", item.name),
        (Some(series), _, _) => format!("{series} · {}", item.name),
        _ => item.name.clone(),
    }
}

fn activity(d: ActivityDto) -> ActivityEntry {
    ActivityEntry {
        id: d.id,
        name: d.name,
        detail: d.short_overview.or(d.overview).unwrap_or_default(),
        date: d.date,
        severity: Severity::parse(&d.severity),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_what_is_converted_and_to_what() {
        // From Jellyfin 12.4, converting only the sound of a film.
        let d: TranscodingDto = serde_json::from_value(serde_json::json!({
            "AudioCodec": "aac", "VideoCodec": "hevc", "Container": "ts",
            "IsVideoDirect": true, "IsAudioDirect": false, "Bitrate": 4_390_000,
            "Width": 1280, "Height": 720, "AudioChannels": 6,
            "HardwareAccelerationType": "none",
            "TranscodeReasons": ["AudioCodecNotSupported", "DirectPlayError"]
        }))
        .unwrap();
        let c = Conversion::from(d);
        assert!(c.video_copied && !c.audio_copied);
        assert_eq!(c.audio_codec.as_deref(), Some("aac"));
        assert_eq!((c.audio_channels, c.width), (Some(6), Some(1280)));
    }

    #[test]
    fn maps_a_converting_session() {
        let d: SessionDto = serde_json::from_value(serde_json::json!({
            "Id": "abc",
            "UserName": "Sam",
            "Client": "Jellyfin Web",
            "DeviceName": "Chrome",
            "NowPlayingItem": {
                "Id": "ep1", "Name": "Half Loop", "Type": "Episode",
                "SeriesName": "Severance", "ParentIndexNumber": 1, "IndexNumber": 3,
                "RunTimeTicks": 30_000_000_000i64
            },
            "PlayState": {"PositionTicks": 6_000_000_000i64, "IsPaused": true, "PlayMethod": "Transcode"},
            "TranscodingInfo": {"TranscodeReasons": ["AudioCodecNotSupported"]},
            "SupportedCommands": ["DisplayMessage", "SetVolume"]
        }))
        .unwrap();
        let s = session(d);
        assert!(s.can_message);
        let np = s.now_playing.unwrap();
        assert_eq!(np.title, "Severance · S1:E3 · Half Loop");
        assert_eq!(np.position, 600.0);
        assert_eq!(np.duration, 3000.0);
        assert!(np.paused);
        assert_eq!(np.method, PlayMethod::Transcode);
        assert_eq!(np.reasons, vec!["AudioCodecNotSupported"]);
    }

    #[test]
    fn idle_session_and_activity() {
        let d: SessionDto =
            serde_json::from_value(serde_json::json!({"Id": "x", "SupportedCommands": []}))
                .unwrap();
        let s = session(d);
        assert!(s.now_playing.is_none());
        assert!(!s.can_message);
        let a: ActivityDto = serde_json::from_value(serde_json::json!({
            "Id": 7, "Name": "Sam signed in", "Overview": "From 192.168.1.4",
            "Date": "2026-10-16T10:00:00Z", "Severity": "Warning"
        }))
        .unwrap();
        let e = activity(a);
        assert_eq!(e.detail, "From 192.168.1.4");
        assert_eq!(e.severity, Severity::Warning);
    }
}
