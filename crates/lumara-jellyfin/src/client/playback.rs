//! Playback endpoints for [`JellyfinClient`]: PlaybackInfo, stream and
//! subtitle addresses, progress reports, media segments and trickplay.
//!
//! A child module of `client` so it can use the client's private request
//! helpers. The `MediaServer` trait methods in `client.rs` delegate here.
//!
//! **Tokens in URLs.** `<video>`, `<track>` and `<img>` can't send an
//! `Authorization` header, so stream, subtitle and trickplay addresses carry
//! the token as Jellyfin's `ApiKey` query parameter (the only query form 12.x
//! still accepts). These URLs go straight to the media element and must only
//! ever be logged through `lumara_secure::redact`, which masks `ApiKey=`.

use lumara_core::http::{HttpRequest, Method, Transport, join_api};
use lumara_core::playback::{
    Attachment, DolbyVisionFile, MediaSegment, MediaSource, MediaStream, PlaybackInfo,
    PlaybackRequest, ProgressEvent, ProgressReport, SegmentKind, StreamKind, TrickplayInfo,
    VideoRange,
};
use lumara_core::{CoreError, CoreResult};
use url::Url;

use super::JellyfinClient;
use crate::dto::{
    BaseItemDto, MediaSegmentsResult, MediaSourceInfo, MediaStreamDto, PlaybackInfoDto,
    PlaybackInfoResponse, PlaybackProgressInfo, TrickplayInfoDto,
};

impl<T: Transport> JellyfinClient<T> {
    fn token(&self) -> String {
        self.session
            .borrow()
            .as_ref()
            .map(|s| s.token.clone())
            .unwrap_or_default()
    }

    pub(super) fn device_id(&self) -> String {
        self.session
            .borrow()
            .as_ref()
            .map(|s| s.device_id.clone())
            .unwrap_or_else(|| self.identity.device_id.clone())
    }

    async fn post_no_content(&self, path: &str, body: String) -> CoreResult<()> {
        let req = HttpRequest::post_json(self.url(path, &[])?, body)
            .header("Authorization", &self.auth_header(None));
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(()),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn playback_info_impl(&self, r: &PlaybackRequest) -> CoreResult<PlaybackInfo> {
        let user_id = self.user_id()?;
        let body = PlaybackInfoDto {
            user_id: &user_id,
            max_streaming_bitrate: r.max_bitrate.or(r.profile.max_streaming_bitrate),
            start_time_ticks: r.start_ticks,
            audio_stream_index: r.audio_index,
            subtitle_stream_index: if r.subtitles_off {
                Some(-1)
            } else {
                r.subtitle_index.map(i64::from)
            },
            media_source_id: r.media_source_id.as_deref(),
            device_profile: &r.profile,
            enable_direct_play: r.allow_direct_play,
            enable_direct_stream: r.allow_stream_copy,
            // Audio conversion is still allowed when video conversion isn't;
            // the server needs transcoding enabled for either.
            enable_transcoding: r.allow_video_transcode || r.allow_audio_transcode,
            allow_video_stream_copy: r.allow_stream_copy,
            allow_audio_stream_copy: r.allow_stream_copy,
            auto_open_live_stream: true,
        };
        let json = serde_json::to_string(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        let req = HttpRequest::post_json(
            self.url(
                &format!("/Items/{}/PlaybackInfo", r.item_id),
                &[("userId", user_id.clone())],
            )?,
            json,
        )
        .header("Authorization", &self.auth_header(None));
        let resp: PlaybackInfoResponse = self.send_json(req).await?;
        match resp.error_code.as_deref() {
            None => {}
            // The account may not play this (policy or parental limit).
            Some("NotAllowed") => return Err(CoreError::Forbidden),
            Some(other) => return Err(CoreError::Playback(other.to_string())),
        }
        Ok(PlaybackInfo {
            play_session_id: resp.play_session_id.unwrap_or_default(),
            sources: resp.media_sources.iter().map(media_source).collect(),
        })
    }

    pub(super) fn file_stream_url_impl(
        &self,
        item_id: &str,
        source: &MediaSource,
        play_session_id: &str,
    ) -> String {
        self.url(
            &format!("/Videos/{item_id}/stream"),
            &[
                ("static", "true".into()),
                ("mediaSourceId", source.id.clone()),
                ("playSessionId", play_session_id.into()),
                ("deviceId", self.device_id()),
                ("ApiKey", self.token()),
            ],
        )
        .map(|u| u.to_string())
        .unwrap_or_default()
    }

    /// `ws(s)://<server>/socket?ApiKey=…&deviceId=…`: the same host and base
    /// path as every other request, with http mapped to ws and https to wss.
    pub(super) fn socket_url_impl(&self) -> Option<String> {
        let session = self.session()?;
        let mut u = self
            .url(
                "/socket",
                &[
                    ("ApiKey", session.token.clone()),
                    ("deviceId", self.device_id()),
                ],
            )
            .ok()?;
        let scheme = match u.scheme() {
            "https" => "wss",
            "http" => "ws",
            _ => return None,
        };
        u.set_scheme(scheme).ok()?;
        Some(u.to_string())
    }

    pub(super) fn absolute_url_impl(&self, relative: &str) -> String {
        absolute(&self.base, relative, &self.token())
            .map(|u| u.to_string())
            .unwrap_or_default()
    }

    pub(super) async fn subtitle_text_impl(&self, relative: &str) -> CoreResult<String> {
        // Sent with the Authorization header, so the token stays out of the URL.
        let url = absolute(&self.base, relative, "")?;
        let req = HttpRequest::get(url).header("Authorization", &self.auth_header(None));
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(resp.body),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn report_impl(&self, r: &ProgressReport) -> CoreResult<()> {
        let path = match r.event {
            ProgressEvent::Started => "/Sessions/Playing",
            ProgressEvent::Progress => "/Sessions/Playing/Progress",
            ProgressEvent::Stopped => "/Sessions/Playing/Stopped",
        };
        let body = PlaybackProgressInfo {
            item_id: &r.item_id,
            media_source_id: &r.media_source_id,
            play_session_id: &r.play_session_id,
            position_ticks: r.position_ticks.max(0),
            is_paused: r.paused,
            is_muted: r.muted,
            volume_level: r.volume.min(100),
            audio_stream_index: r.audio_index,
            subtitle_stream_index: r.subtitle_index.map(i64::from).unwrap_or(-1),
            play_method: r.method.as_server_str(),
            // Live TV can't be sought past "now".
            can_seek: r.live_stream_id.is_none(),
            live_stream_id: r.live_stream_id.as_deref(),
        };
        let json = serde_json::to_string(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        self.post_no_content(path, json).await
    }

    pub(super) async fn set_played_impl(&self, item_id: &str, played: bool) -> CoreResult<()> {
        // 10.9+ and 12.x route; the old /Users/{id}/PlayedItems is gone in 12.
        let user_id = self.user_id()?;
        let mut req = HttpRequest::get(self.url(
            &format!("/UserPlayedItems/{item_id}"),
            &[("userId", user_id)],
        )?)
        .header("Authorization", &self.auth_header(None));
        req.method = if played { Method::Post } else { Method::Delete };
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(()),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn stop_encoding_impl(&self, play_session_id: &str) -> CoreResult<()> {
        // Jellyfin 10.11 has DELETE /Videos/ActiveEncodings; 12.x removed it
        // and ends the encode when it receives the Stopped report. Best effort.
        let mut req = HttpRequest::get(self.url(
            "/Videos/ActiveEncodings",
            &[
                ("deviceId", self.device_id()),
                ("playSessionId", play_session_id.into()),
            ],
        )?)
        .header("Authorization", &self.auth_header(None));
        req.method = Method::Delete;
        let _ = self.http.send(req).await;
        Ok(())
    }

    /// `GET /Playback/BitrateTest`: random bytes, made for timing the line. Any
    /// signed-in user may ask (Jellyfin 10.9 to 12, `MediaInfoController`).
    pub(super) async fn speed_test_impl(&self, bytes: u32) -> CoreResult<()> {
        let req =
            HttpRequest::get(self.url("/Playback/BitrateTest", &[("size", bytes.to_string())])?)
                .header("Authorization", &self.auth_header(None));
        match self.http.send(req).await?.status {
            200..=299 => Ok(()),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    pub(super) async fn segments_impl(&self, item_id: &str) -> CoreResult<Vec<MediaSegment>> {
        let r: MediaSegmentsResult = match self.get(&format!("/MediaSegments/{item_id}"), &[]).await
        {
            Ok(r) => r,
            // Servers without segment providers answer 404 for some items.
            Err(CoreError::Http { status: 404 }) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out: Vec<MediaSegment> = r.items.iter().filter_map(segment).collect();
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(out)
    }

    pub(super) async fn trickplay_impl(
        &self,
        item_id: &str,
        source_id: &str,
        min_width: u32,
    ) -> CoreResult<Option<TrickplayInfo>> {
        let item: BaseItemDto = self
            .get(
                &format!("/Items/{item_id}"),
                &[("userId", self.user_id()?), ("fields", "Trickplay".into())],
            )
            .await?;
        let Some(by_width) = item
            .trickplay
            .get(source_id)
            .or_else(|| item.trickplay.values().next())
        else {
            return Ok(None);
        };
        Ok(pick_trickplay(by_width.values(), min_width))
    }

    pub(super) fn trickplay_sheet_url_impl(
        &self,
        item_id: &str,
        source_id: &str,
        info: &TrickplayInfo,
        sheet: u32,
    ) -> String {
        self.url(
            &format!("/Videos/{item_id}/Trickplay/{}/{sheet}.jpg", info.width),
            &[
                ("mediaSourceId", source_id.into()),
                ("ApiKey", self.token()),
            ],
        )
        .map(|u| u.to_string())
        .unwrap_or_default()
    }
}

/// Joins a server-relative address (which may carry its own query string) to
/// the server base, adding `ApiKey` unless the server already included one.
pub(super) fn absolute(base: &Url, relative: &str, token: &str) -> CoreResult<Url> {
    let (path, query) = relative.split_once('?').unwrap_or((relative, ""));
    let mut u = join_api(base, path)?;
    let has_key = query.split('&').any(|kv| {
        kv.to_ascii_lowercase().starts_with("apikey=")
            || kv.to_ascii_lowercase().starts_with("api_key=")
    });
    let mut q = query.to_string();
    if !has_key && !token.is_empty() {
        if !q.is_empty() {
            q.push('&');
        }
        q.push_str("ApiKey=");
        q.push_str(&url::form_urlencoded::byte_serialize(token.as_bytes()).collect::<String>());
    }
    u.set_query(if q.is_empty() { None } else { Some(&q) });
    Ok(u)
}

/// Reads `TranscodeReasons=A,B` from a transcoding URL (where 12.x puts them).
fn reasons_from_url(url: &str) -> Vec<String> {
    let Some((_, query)) = url.split_once('?') else {
        return Vec::new();
    };
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k.eq_ignore_ascii_case("TranscodeReasons"))
        .map(|(_, v)| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Converts a stream (also used for the streams on item details).
pub(crate) fn stream(d: &MediaStreamDto) -> MediaStream {
    let kind = match d.kind.as_str() {
        "Video" => StreamKind::Video,
        "Audio" => StreamKind::Audio,
        "Subtitle" => StreamKind::Subtitle,
        _ => StreamKind::Other,
    };
    let range_type = d.video_range_type.as_deref().unwrap_or("SDR");
    let range = match range_type {
        "HDR10" => VideoRange::Hdr10,
        "HDR10Plus" => VideoRange::Hdr10Plus,
        "HLG" => VideoRange::Hlg,
        // Every other name says what else is in the file ("DOVIWithHDR10").
        "DOVI" => VideoRange::DolbyVisionOnly,
        t if t.starts_with("DOVI") => VideoRange::DolbyVision,
        _ => VideoRange::Sdr,
    };
    // "DOVIWithHDR10", "DOVIWithELHDR10Plus"...: "EL" is the second layer.
    // `DOVIInvalid` has Dolby Vision data that doesn't fit its picture.
    let dolby = range_type.strip_prefix("DOVI").map(|with| DolbyVisionFile {
        without: match with {
            "" | "WithSDR" => VideoRange::Sdr,
            "WithHLG" => VideoRange::Hlg,
            w if w.ends_with("HDR10Plus") => VideoRange::Hdr10Plus,
            _ => VideoRange::Hdr10,
        },
        two_layers: with.starts_with("WithEL") || with == "Invalid",
    });
    MediaStream {
        index: d.index.max(0) as u32,
        kind,
        codec: d.codec.clone().unwrap_or_default().to_ascii_lowercase(),
        language: d.language.clone().filter(|l| !l.is_empty() && l != "und"),
        display_title: d
            .display_title
            .clone()
            .or_else(|| d.title.clone())
            .unwrap_or_default(),
        title: d.title.clone().filter(|t| !t.is_empty()),
        channels: d.channels,
        bitrate: d.bit_rate,
        width: d.width,
        height: d.height,
        bit_depth: d.bit_depth,
        // Only plausible video rates; anything else counts as unknown.
        frame_rate: d.real_frame_rate.filter(|f| (5.0..=240.0).contains(f)),
        profile: d.profile.clone(),
        range,
        dolby,
        is_default: d.is_default,
        is_forced: d.is_forced,
        is_external: d.is_external,
        is_text: d.is_text_subtitle_stream,
        delivery_url: d.delivery_url.clone().filter(|u| !u.is_empty()),
    }
}

fn media_source(d: &MediaSourceInfo) -> MediaSource {
    let non_negative = |v: Option<i64>| v.filter(|i| *i >= 0).map(|i| i as u32);
    let transcoding_url = d.transcoding_url.clone().filter(|u| !u.is_empty());
    MediaSource {
        id: d.id.clone(),
        name: d.name.clone().unwrap_or_default(),
        container: d.container.clone().unwrap_or_default(),
        bitrate: d.bitrate,
        size: d.size,
        runtime_ticks: d.run_time_ticks,
        streams: d.media_streams.iter().map(stream).collect(),
        default_audio: non_negative(d.default_audio_stream_index),
        default_subtitle: non_negative(d.default_subtitle_stream_index),
        supports_direct_play: d.supports_direct_play,
        supports_direct_stream: d.supports_direct_stream,
        transcode_reasons: transcoding_url
            .as_deref()
            .map(reasons_from_url)
            .unwrap_or_default(),
        live_stream_id: d.live_stream_id.clone().filter(|s| !s.is_empty()),
        transcoding_url: if d.supports_transcoding || d.supports_direct_stream {
            transcoding_url
        } else {
            None
        },
        attachments: d
            .media_attachments
            .iter()
            .filter(|a| a.index >= 0)
            .map(|a| Attachment {
                index: a.index as u32,
                file_name: a.file_name.clone().unwrap_or_default(),
                mime_type: a.mime_type.clone().unwrap_or_default(),
                codec: a.codec.clone().unwrap_or_default(),
                delivery_url: a.delivery_url.clone().filter(|u| !u.is_empty()),
            })
            .collect(),
    }
}

fn segment(d: &crate::dto::MediaSegmentDto) -> Option<MediaSegment> {
    let kind = match d.kind.as_str() {
        "Intro" => SegmentKind::Intro,
        "Outro" => SegmentKind::Outro,
        "Recap" => SegmentKind::Recap,
        "Preview" => SegmentKind::Preview,
        "Commercial" => SegmentKind::Commercial,
        _ => return None,
    };
    let start = lumara_core::playback::ticks_to_seconds(d.start_ticks);
    let end = lumara_core::playback::ticks_to_seconds(d.end_ticks);
    (end > start).then_some(MediaSegment { kind, start, end })
}

/// The smallest resolution at least `min_width` wide, else the largest.
fn pick_trickplay<'a>(
    options: impl Iterator<Item = &'a TrickplayInfoDto>,
    min_width: u32,
) -> Option<TrickplayInfo> {
    let mut all: Vec<&TrickplayInfoDto> = options
        .filter(|t| t.width > 0 && t.thumbnail_count > 0)
        .collect();
    all.sort_by_key(|t| t.width);
    let chosen = all.iter().find(|t| t.width >= min_width).or(all.last())?;
    Some(TrickplayInfo {
        width: chosen.width,
        height: chosen.height,
        tile_width: chosen.tile_width.max(1),
        tile_height: chosen.tile_height.max(1),
        thumbnail_count: chosen.thumbnail_count,
        interval_ms: chosen.interval.max(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_adds_key_once() {
        let base = Url::parse("http://192.168.1.20:8096/jellyfin").unwrap();
        let u = absolute(
            &base,
            "/videos/1/master.m3u8?MediaSourceId=a&VideoCodec=h264",
            "t0k",
        )
        .unwrap();
        assert_eq!(
            u.as_str(),
            "http://192.168.1.20:8096/jellyfin/videos/1/master.m3u8?MediaSourceId=a&VideoCodec=h264&ApiKey=t0k"
        );
        let u = absolute(&base, "/videos/1/master.m3u8?api_key=x", "t0k").unwrap();
        assert!(!u.as_str().contains("t0k"));
        let u = absolute(&base, "/Videos/1/1/Subtitles/3/0/Stream.vtt", "t0k").unwrap();
        assert!(u.as_str().ends_with("Stream.vtt?ApiKey=t0k"));
    }

    /// Jellyfin's `VideoRangeType` names (10.11 and 12).
    #[test]
    fn dynamic_ranges_by_name() {
        use VideoRange::*;
        let read = |name: &str| {
            let d = serde_json::from_value(serde_json::json!({
                "Index": 0, "Type": "Video", "VideoRangeType": name
            }))
            .unwrap();
            let s = stream(&d);
            (s.range, s.dolby.map(|d| (d.without, d.two_layers)))
        };
        for (name, range, dolby) in [
            ("SDR", Sdr, None),
            ("Unknown", Sdr, None),
            ("HDR10", Hdr10, None),
            ("HDR10Plus", Hdr10Plus, None),
            ("HLG", Hlg, None),
            ("DOVI", DolbyVisionOnly, Some((Sdr, false))),
            ("DOVIWithSDR", DolbyVision, Some((Sdr, false))),
            ("DOVIWithHLG", DolbyVision, Some((Hlg, false))),
            ("DOVIWithHDR10", DolbyVision, Some((Hdr10, false))),
            ("DOVIWithHDR10Plus", DolbyVision, Some((Hdr10Plus, false))),
            ("DOVIWithEL", DolbyVision, Some((Hdr10, true))),
            ("DOVIWithELHDR10Plus", DolbyVision, Some((Hdr10Plus, true))),
            ("DOVIInvalid", DolbyVision, Some((Hdr10, true))),
        ] {
            assert_eq!(read(name), (range, dolby), "{name}");
        }
    }

    #[test]
    fn reasons_come_from_the_url() {
        let r = reasons_from_url(
            "/videos/1/master.m3u8?a=1&TranscodeReasons=ContainerNotSupported,%20AudioCodecNotSupported",
        );
        assert_eq!(r, vec!["ContainerNotSupported", "AudioCodecNotSupported"]);
        assert!(reasons_from_url("/videos/1/stream").is_empty());
    }

    #[test]
    fn source_mapping() {
        let json = r#"{
            "Id": "src", "Container": "mkv", "SupportsDirectPlay": false, "SupportsDirectStream": true,
            "SupportsTranscoding": true, "DefaultAudioStreamIndex": 1, "DefaultSubtitleStreamIndex": -1,
            "TranscodingUrl": "/videos/i/master.m3u8?TranscodeReasons=ContainerNotSupported",
            "MediaStreams": [
                {"Index": 0, "Type": "Video", "Codec": "HEVC", "BitDepth": 10, "VideoRangeType": "DOVIWithHDR10"},
                {"Index": 1, "Type": "Audio", "Codec": "eac3", "Language": "und", "DisplayTitle": "EAC3 5.1", "Channels": 6},
                {"Index": 2, "Type": "Subtitle", "Codec": "ass", "IsTextSubtitleStream": true, "DeliveryUrl": "/Videos/i/src/Subtitles/2/0/Stream.ass"}
            ],
            "MediaAttachments": [
                {"Index": 3, "Codec": "ttf", "FileName": "OpenSans.ttf", "MimeType": "application/x-truetype-font", "DeliveryUrl": "/Videos/i/src/Attachments/3"},
                {"Index": 4, "Codec": "png", "FileName": "cover.png", "MimeType": "image/png"}
            ]
        }"#;
        let d: MediaSourceInfo = serde_json::from_str(json).unwrap();
        let s = media_source(&d);
        assert_eq!(s.default_audio, Some(1));
        assert_eq!(s.default_subtitle, None);
        assert_eq!(s.transcode_reasons, vec!["ContainerNotSupported"]);
        assert_eq!(s.video().unwrap().codec, "hevc");
        assert_eq!(s.video().unwrap().range, VideoRange::DolbyVision);
        // Profile 5: no other picture in the file.
        let only = serde_json::from_str(&json.replace("DOVIWithHDR10", "DOVI")).unwrap();
        let range = media_source(&only).video().unwrap().range;
        assert_eq!(range, VideoRange::DolbyVisionOnly);
        assert_eq!(s.stream(1).unwrap().language, None);
        assert!(s.stream(2).unwrap().delivery_url.is_some());
        assert_eq!(s.attachments.len(), 2);
        assert!(s.attachments[0].is_font());
        assert_eq!(
            s.attachments[0].delivery_url.as_deref(),
            Some("/Videos/i/src/Attachments/3")
        );
        assert!(!s.attachments[1].is_font());
    }

    #[test]
    fn trickplay_choice() {
        let mk = |w| TrickplayInfoDto {
            width: w,
            height: w * 9 / 16,
            tile_width: 10,
            tile_height: 10,
            thumbnail_count: 50,
            interval: 10_000,
        };
        let opts = [mk(320), mk(160), mk(640)];
        assert_eq!(pick_trickplay(opts.iter(), 200).unwrap().width, 320);
        assert_eq!(pick_trickplay(opts.iter(), 1000).unwrap().width, 640);
        assert!(pick_trickplay([].iter(), 200).is_none());
    }
}
