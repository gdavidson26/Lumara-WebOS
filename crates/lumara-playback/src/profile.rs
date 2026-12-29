//! Builds the device profile sent with every PlaybackInfo request.
//!
//! The server compares each file against this profile and decides: play the
//! file as-is (direct play), repackage it (direct stream), convert only the
//! audio, or convert the video. So the profile must be honest: anything listed
//! here as playable will be sent untouched, and anything missing will be
//! converted. Everything comes from the probed [`DeviceCapabilities`] and the
//! viewer's [`PlaybackPrefs`]; nothing is assumed.
//!
//! Reference: Jellyfin's codec support notes
//! (<https://jellyfin.org/docs/general/clients/codec-support/>) and the
//! `VideoRangeType` values in the 12.x OpenAPI schema.

use lumara_core::playback::{
    CodecProfile, DeviceProfile, DirectPlayProfile, ProfileCondition, ProfileKind, SubtitleProfile,
    TranscodingProfile,
};

use crate::caps::{AudioCodec, Container, DeviceCapabilities, VideoCodec, VideoSupport};

/// The viewer's playback choices that shape the profile.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaybackPrefs {
    /// Bitrate cap in bits per second (`None` = no cap beyond the default).
    pub max_bitrate: Option<u64>,
    /// Refuse to convert video; fail with an explanation instead.
    pub never_transcode_video: bool,
    /// Most audio channels to receive (2 = stereo, 6 = 5.1, 8 = 7.1).
    /// `None` = automatic: [`AUTO_CHANNELS`], or what the device is known to
    /// take for a codec.
    pub max_audio_channels: Option<u32>,
    /// On a screen that can't show HDR, have the server convert HDR to SDR
    /// instead of letting the device adapt it. Off by default: browsers and
    /// TVs tone-map HDR themselves, and server tone-mapping is a full video
    /// conversion that many home servers can't do in real time.
    pub server_tone_mapping: bool,
    /// Ask for converted video in TS segments (`true`) or fMP4 (`false`). Some
    /// TVs play one of the two better than the other. `None` = whichever suits
    /// the device ([`DeviceCapabilities::prefers_ts`]).
    pub ts_segments: Option<bool>,
}

/// The automatic channel limit: 5.1.
pub const AUTO_CHANNELS: u32 = 6;

/// Subtitle formats the app can draw itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SubtitleRenderers {
    /// Styled ASS/SSA (JASSUB on the web).
    pub ass: bool,
    /// PGS image subtitles (libpgs on the web).
    pub pgs: bool,
}

/// Generous default cap when the viewer hasn't set one: 120 Mbit/s covers
/// 4K remuxes on a home network. Remote caps come from settings.
const DEFAULT_MAX_BITRATE: u64 = 120_000_000;

/// Which codecs each container can carry, per the container specs.
fn container_codecs(c: Container) -> (&'static [VideoCodec], &'static [AudioCodec]) {
    use AudioCodec as A;
    use VideoCodec as V;
    match c {
        Container::Mp4 => (
            &[V::H264, V::Hevc, V::Av1, V::Vp9],
            &[A::Aac, A::Mp3, A::Opus, A::Flac, A::Alac, A::Ac3, A::Eac3],
        ),
        Container::Webm => (&[V::Vp8, V::Vp9, V::Av1], &[A::Opus, A::Vorbis]),
        Container::Mkv => (&V::ALL, &A::ALL),
        Container::Ts => (
            &[V::H264, V::Hevc, V::Mpeg2],
            &[A::Aac, A::Mp3, A::Ac3, A::Eac3, A::Mp2],
        ),
    }
}

fn names<T: Copy>(items: impl IntoIterator<Item = T>, name: impl Fn(T) -> &'static str) -> String {
    items.into_iter().map(name).collect::<Vec<_>>().join(",")
}

/// Builds the profile.
pub fn build_profile(
    caps: &DeviceCapabilities,
    prefs: &PlaybackPrefs,
    subs: SubtitleRenderers,
) -> DeviceProfile {
    let max_bitrate = prefs.max_bitrate.unwrap_or(DEFAULT_MAX_BITRATE);
    DeviceProfile {
        name: "Lumara".into(),
        max_streaming_bitrate: Some(max_bitrate),
        max_static_bitrate: Some(max_bitrate),
        direct_play_profiles: direct_play(caps),
        transcoding_profiles: transcoding(caps, prefs),
        codec_profiles: codec_limits(caps, prefs),
        subtitle_profiles: subtitles(subs),
    }
}

/// The profile for a live TV channel: the same as `profile`, except that
/// the video conversion uses HLS with MPEG-TS segments and H.264 + AAC.
///
/// Jellyfin 12 won't make fMP4 HLS from a live stream: offered only fMP4,
/// it answers with a raw progressive MPEG-TS stream, which browsers can't
/// play (seen on the local 12.2 test server with an M3U tuner). Jellyfin's
/// own web app sends TS segments for live TV too. hls.js turns TS segments
/// into what MSE plays; H.264 and AAC are what it handles in TS everywhere.
pub fn live_tv_profile(mut profile: DeviceProfile) -> DeviceProfile {
    for t in profile
        .transcoding_profiles
        .iter_mut()
        .filter(|t| t.kind == ProfileKind::Video && t.protocol == "hls")
    {
        t.container = "ts".into();
        t.video_codec = "h264".into();
        t.audio_codec = "aac".into();
    }
    profile
}

fn direct_play(caps: &DeviceCapabilities) -> Vec<DirectPlayProfile> {
    let mut out = Vec::new();
    for &container in &caps.containers {
        let (video, audio) = container_codecs(container);
        let v: Vec<_> = video
            .iter()
            .copied()
            .filter(|c| caps.direct(*c).is_some())
            .collect();
        let a: Vec<_> = audio
            .iter()
            .copied()
            .filter(|c| caps.film_audio(*c))
            .collect();
        if v.is_empty() {
            continue;
        }
        out.push(DirectPlayProfile {
            container: container.server_names().into(),
            kind: ProfileKind::Video,
            video_codec: names(v, VideoCodec::server_name),
            audio_codec: names(a, AudioCodec::server_name),
        });
    }
    // Audio-only files (music) in containers the element opens.
    let music: Vec<_> = [
        AudioCodec::Mp3,
        AudioCodec::Aac,
        AudioCodec::Flac,
        AudioCodec::Opus,
        AudioCodec::Alac,
        AudioCodec::Vorbis,
    ]
    .into_iter()
    .filter(|c| caps.direct_audio.contains(c))
    .collect();
    for c in music {
        let Some(container) = c.music_containers() else {
            continue;
        };
        out.push(DirectPlayProfile {
            container: container.into(),
            kind: ProfileKind::Audio,
            video_codec: String::new(),
            audio_codec: c.server_name().into(),
        });
    }
    out
}

fn transcoding(caps: &DeviceCapabilities, prefs: &PlaybackPrefs) -> Vec<TranscodingProfile> {
    if !caps.can_play_hls() {
        return Vec::new();
    }
    let ts = prefs.ts_segments.unwrap_or(caps.prefers_ts);
    // H.264 first: when the server has to encode, it uses the first codec it
    // can produce, and H.264 is the cheapest for the server and safest for the
    // player. HEVC/AV1 are listed so their streams can be copied (remuxed)
    // instead of re-encoded.
    let video: Vec<_> = [VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1]
        .into_iter()
        .filter(|c| caps.hls_video.iter().any(|v| v.codec == *c))
        // TS has no place for AV1; it gets a profile of its own below.
        .filter(|c| !(ts && *c == VideoCodec::Av1))
        .collect();
    // AAC first for the same reason; the others can be copied as-is.
    let audio: Vec<_> = [
        AudioCodec::Aac,
        AudioCodec::Eac3,
        AudioCodec::Ac3,
        AudioCodec::Opus,
        AudioCodec::Flac,
        AudioCodec::Mp3,
    ]
    .into_iter()
    .filter(|c| caps.hls_audio.contains(c))
    // Nor for these two in a way players agree on.
    .filter(|c| !(ts && matches!(c, AudioCodec::Opus | AudioCodec::Flac)))
    .collect();
    let channels = prefs.max_audio_channels.unwrap_or(AUTO_CHANNELS);
    let channels = channels
        .min(caps.converted_channels.unwrap_or(u32::MAX))
        .to_string();
    let mut profiles = vec![
        TranscodingProfile {
            // fMP4 segments: what hls.js feeds to MSE, and what carries AV1.
            container: if ts { "ts" } else { "mp4" }.into(),
            kind: ProfileKind::Video,
            video_codec: names(video, VideoCodec::server_name),
            audio_codec: names(audio.clone(), AudioCodec::server_name),
            protocol: "hls".into(),
            context: "Streaming".into(),
            max_audio_channels: Some(channels.clone()),
            min_segments: 1,
            break_on_non_key_frames: true,
        },
        // Music that can't play as-is (WMA, for example) is converted to a
        // single MP3 stream rather than HLS: every media element on every
        // platform plays MP3, and Jellyfin's audio-only HLS failed to load
        // in hls.js (manifestParsingError) on the local 12.2 test server.
        TranscodingProfile {
            container: "mp3".into(),
            kind: ProfileKind::Audio,
            video_codec: String::new(),
            audio_codec: "mp3".into(),
            protocol: "http".into(),
            context: "Streaming".into(),
            max_audio_channels: Some("2".into()),
            min_segments: 0,
            break_on_non_key_frames: false,
        },
    ];
    // An AV1 film that only needs its sound converted keeps its picture this
    // way. Offered nothing but TS, the server would re-encode the video. It
    // picks the profile whose codecs fit the file, the first one if several do.
    if ts && caps.hls_video.iter().any(|v| v.codec == VideoCodec::Av1) {
        let av1 = TranscodingProfile {
            container: "mp4".into(),
            video_codec: VideoCodec::Av1.server_name().into(),
            ..profiles[0].clone()
        };
        profiles.insert(1, av1);
    }
    profiles
}

fn cond(condition: &str, property: &str, value: impl Into<String>) -> ProfileCondition {
    ProfileCondition {
        condition: condition.into(),
        property: property.into(),
        value: value.into(),
        // A file missing the property (old scans) shouldn't be forced to convert.
        is_required: false,
    }
}

/// Range types the player accepts for a codec that decodes up to
/// `max_bit_depth`. Dolby Vision files with an SDR/HDR10/HLG base layer play
/// as that base layer in browsers; pure DV (profile 5) needs a DV decoder,
/// which no desktop browser exposes but some TVs have. Jellyfin's names:
/// <https://github.com/jellyfin/jellyfin/blob/v12.4/Jellyfin.Data/Enums/VideoRangeType.cs>.
///
/// HDR is accepted when the screen shows HDR, or when the codec decodes
/// 10-bit and the viewer hasn't asked the server to tone-map: the device then
/// adapts HDR to the SDR screen itself (Chrome, Edge and Safari all do).
fn range_types(caps: &DeviceCapabilities, prefs: &PlaybackPrefs, video: VideoSupport) -> String {
    let mut ranges = vec!["SDR", "DOVIWithSDR"];
    let device_adapts = !prefs.server_tone_mapping && video.max_bit_depth >= 10;
    if !caps.hdr.is_empty() || device_adapts {
        ranges.extend([
            "HDR10",
            "HDR10Plus",
            "HLG",
            "DOVIWithHDR10",
            "DOVIWithHDR10Plus",
            "DOVIWithHLG",
        ]);
        // Dolby Vision copies are HEVC; the AV1 kind (profile 10) is rare and
        // a TV answers for it separately.
        if video.codec == VideoCodec::Hevc && caps.ignores_dolby_layer {
            ranges.extend(["DOVIWithEL", "DOVIWithELHDR10Plus", "DOVIInvalid"]);
        }
    }
    if video.codec == VideoCodec::Hevc && !caps.dolby_vision.is_empty() {
        ranges.push(DOLBY_VISION_ONLY);
    }
    ranges.join("|")
}

fn codec_limits(caps: &DeviceCapabilities, prefs: &PlaybackPrefs) -> Vec<CodecProfile> {
    // Per codec, the best of direct and HLS support decides the limits: a
    // stream within them can at least be copied.
    let mut seen: Vec<VideoSupport> = Vec::new();
    for v in caps.direct_video.iter().chain(caps.hls_video.iter()) {
        match seen.iter_mut().find(|s| s.codec == v.codec) {
            Some(s) => s.max_bit_depth = s.max_bit_depth.max(v.max_bit_depth),
            None => seen.push(*v),
        }
    }
    let mut out: Vec<CodecProfile> = seen
        .iter()
        .map(|v| {
            let mut conditions = vec![
                cond(
                    "LessThanEqual",
                    "VideoBitDepth",
                    v.max_bit_depth.to_string(),
                ),
                cond("LessThanEqual", "Width", caps.max_width.to_string()),
                cond("LessThanEqual", "Height", caps.max_height.to_string()),
                cond("EqualsAny", "VideoRangeType", range_types(caps, prefs, *v)),
            ];
            if v.codec == VideoCodec::H264 {
                // High 10 and 4:4:4 profiles don't decode in browsers.
                conditions.push(cond(
                    "EqualsAny",
                    "VideoProfile",
                    "high|main|baseline|constrained baseline",
                ));
            }
            CodecProfile {
                kind: "Video".into(),
                container: None,
                codec: v.codec.server_name().into(),
                conditions,
            }
        })
        .collect();
    out.extend(dolby_vision_containers(caps));
    out.extend(channel_rules(caps, prefs));
    out
}

/// Jellyfin's name for Dolby Vision without another picture in the file.
const DOLBY_VISION_ONLY: &str = "DOVI";

/// Keeps files with only Dolby Vision away from containers the device can't
/// show it from. The server applies every rule that fits, so this one narrows
/// the codec's own; it repackages such a file without converting the picture.
fn dolby_vision_containers(caps: &DeviceCapabilities) -> Option<CodecProfile> {
    let without: Vec<_> = caps
        .containers
        .iter()
        .copied()
        .filter(|c| !caps.dolby_vision.contains(c))
        .collect();
    (!caps.dolby_vision.is_empty() && !without.is_empty()).then(|| CodecProfile {
        kind: "Video".into(),
        container: Some(names(without, Container::server_names)),
        codec: VideoCodec::Hevc.server_name().into(),
        conditions: vec![cond("NotEquals", "VideoRangeType", DOLBY_VISION_ONLY)],
    })
}

/// How many channels a film's sound may have and still play as it is. The
/// server applies every rule that names a codec, so codecs with a limit of
/// their own are left out of the general one.
fn channel_rules(caps: &DeviceCapabilities, prefs: &PlaybackPrefs) -> Vec<CodecProfile> {
    let rule = |codec: String, most: u32| CodecProfile {
        kind: "VideoAudio".into(),
        container: None,
        codec,
        conditions: vec![cond("LessThanEqual", "AudioChannels", most.to_string())],
    };
    let general = prefs.max_audio_channels.unwrap_or(AUTO_CHANNELS);
    if caps.channel_limits.is_empty() {
        // No codec named: applies to all.
        return vec![rule(String::new(), general)];
    }
    let others = AudioCodec::ALL
        .into_iter()
        .filter(|c| caps.channel_limit(*c).is_none());
    let mut out = vec![rule(names(others, AudioCodec::server_name), general)];
    out.extend(caps.channel_limits.iter().map(|(codec, most)| {
        // A limit the viewer chose still holds.
        let most = prefs.max_audio_channels.map_or(*most, |p| p.min(*most));
        rule(codec.server_name().into(), most)
    }));
    out
}

fn subtitles(subs: SubtitleRenderers) -> Vec<SubtitleProfile> {
    let p = |format: &str, method: &str| SubtitleProfile {
        format: format.into(),
        method: method.into(),
    };
    // Text subtitles are fetched as separate files and drawn by the app.
    // Listing only VTT for SRT makes the server convert SRT to VTT on the fly.
    let mut out = vec![p("vtt", "External"), p("webvtt", "External")];
    if subs.ass {
        out.extend([p("ass", "External"), p("ssa", "External")]);
    }
    // Without an ASS renderer, ASS arrives converted to VTT (styling lost, no
    // video conversion). Image subtitles need drawing or burning in.
    out.push(p("pgssub", if subs.pgs { "External" } else { "Encode" }));
    for bitmap in ["dvdsub", "dvbsub", "xsub", "vobsub"] {
        out.push(p(bitmap, "Encode"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caps::tests::chrome_windows;

    fn chrome() -> DeviceCapabilities {
        DeviceCapabilities::from_probe(&chrome_windows())
    }

    #[test]
    fn chrome_direct_play_is_mp4_and_webm_only() {
        let p = build_profile(
            &chrome(),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        let video: Vec<_> = p
            .direct_play_profiles
            .iter()
            .filter(|d| d.kind == ProfileKind::Video)
            .collect();
        assert_eq!(video.len(), 2);
        assert_eq!(video[0].container, "mp4,m4v,mov");
        assert_eq!(video[0].video_codec, "h264,hevc,av1,vp9");
        assert_eq!(video[0].audio_codec, "aac,mp3,opus,flac");
        assert_eq!(video[1].container, "webm");
        assert!(
            !p.direct_play_profiles
                .iter()
                .any(|d| d.container.contains("mkv"))
        );
    }

    #[test]
    fn mkv_direct_play_lists_only_decodable_audio() {
        let mut r = chrome_windows();
        r.can_play.insert("video/x-matroska".into(), true);
        let p = build_profile(
            &DeviceCapabilities::from_probe(&r),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        let mkv = p
            .direct_play_profiles
            .iter()
            .find(|d| d.container == "mkv")
            .unwrap();
        assert!(
            !mkv.audio_codec
                .split(',')
                .any(|c| c == "eac3" || c == "ac3" || c == "dts")
        );
    }

    #[test]
    fn hls_prefers_h264_but_lists_copyable_codecs() {
        let p = build_profile(
            &chrome(),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        let t = &p.transcoding_profiles[0];
        assert_eq!(t.protocol, "hls");
        assert_eq!(t.container, "mp4");
        assert_eq!(t.video_codec, "h264,hevc,av1");
        assert!(t.audio_codec.starts_with("aac"));
        assert!(!t.audio_codec.contains("ac3"));
        assert_eq!(t.max_audio_channels.as_deref(), Some("6"));
    }

    #[test]
    fn no_transcoding_profile_without_hls() {
        let mut r = chrome_windows();
        r.has_mse = false;
        let p = build_profile(
            &DeviceCapabilities::from_probe(&r),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        assert!(p.transcoding_profiles.is_empty());
    }

    #[test]
    fn codec_limits_follow_probe() {
        let p = build_profile(
            &chrome(),
            &PlaybackPrefs {
                max_audio_channels: Some(2),
                ..Default::default()
            },
            SubtitleRenderers::default(),
        );
        let hevc = p.codec_profiles.iter().find(|c| c.codec == "hevc").unwrap();
        let depth = hevc
            .conditions
            .iter()
            .find(|c| c.property == "VideoBitDepth")
            .unwrap();
        assert_eq!(depth.value, "10");
        let range = hevc
            .conditions
            .iter()
            .find(|c| c.property == "VideoRangeType")
            .unwrap();
        assert!(
            range.value.contains("HDR10"),
            "10-bit HEVC on an SDR screen: the browser adapts HDR, no server conversion"
        );
        let h264_range = p
            .codec_profiles
            .iter()
            .find(|c| c.codec == "h264")
            .and_then(|c| c.conditions.iter().find(|x| x.property == "VideoRangeType"))
            .unwrap();
        assert_eq!(
            h264_range.value, "SDR|DOVIWithSDR",
            "8-bit H.264 can't carry HDR"
        );
        let h264 = p.codec_profiles.iter().find(|c| c.codec == "h264").unwrap();
        assert!(h264.conditions.iter().any(|c| c.property == "VideoProfile"));
        let audio = p
            .codec_profiles
            .iter()
            .find(|c| c.kind == "VideoAudio")
            .unwrap();
        assert_eq!(audio.conditions[0].value, "2");
    }

    #[test]
    fn server_tone_mapping_restricts_sdr_screens() {
        let p = build_profile(
            &chrome(),
            &PlaybackPrefs {
                server_tone_mapping: true,
                ..Default::default()
            },
            SubtitleRenderers::default(),
        );
        let hevc = p.codec_profiles.iter().find(|c| c.codec == "hevc").unwrap();
        let range = hevc
            .conditions
            .iter()
            .find(|c| c.property == "VideoRangeType")
            .unwrap();
        assert_eq!(range.value, "SDR|DOVIWithSDR");
    }

    #[test]
    fn hdr_screens_allow_hdr_ranges() {
        let mut r = chrome_windows();
        r.hdr_display = true;
        let p = build_profile(
            &DeviceCapabilities::from_probe(&r),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        let hevc = p.codec_profiles.iter().find(|c| c.codec == "hevc").unwrap();
        let range = hevc
            .conditions
            .iter()
            .find(|c| c.property == "VideoRangeType")
            .unwrap();
        assert!(range.value.contains("HDR10") && range.value.contains("DOVIWithHDR10"));
        assert!(
            !range.value.split('|').any(|v| v == "DOVI"),
            "pure Dolby Vision never direct plays in a browser"
        );
    }

    #[test]
    fn subtitle_methods_depend_on_renderers() {
        let without = build_profile(
            &chrome(),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        assert!(!without.subtitle_profiles.iter().any(|s| s.format == "ass"));
        assert!(
            without
                .subtitle_profiles
                .iter()
                .any(|s| s.format == "pgssub" && s.method == "Encode")
        );

        let with = build_profile(
            &chrome(),
            &PlaybackPrefs::default(),
            SubtitleRenderers {
                ass: true,
                pgs: true,
            },
        );
        assert!(
            with.subtitle_profiles
                .iter()
                .any(|s| s.format == "ass" && s.method == "External")
        );
        assert!(
            with.subtitle_profiles
                .iter()
                .any(|s| s.format == "pgssub" && s.method == "External")
        );
        assert!(
            with.subtitle_profiles
                .iter()
                .any(|s| s.format == "dvdsub" && s.method == "Encode")
        );
    }

    #[test]
    fn bitrate_cap() {
        let p = build_profile(
            &chrome(),
            &PlaybackPrefs {
                max_bitrate: Some(8_000_000),
                ..Default::default()
            },
            SubtitleRenderers::default(),
        );
        assert_eq!(p.max_streaming_bitrate, Some(8_000_000));
    }

    #[test]
    fn live_tv_uses_ts_segments_and_keeps_music_profile() {
        let p = live_tv_profile(build_profile(
            &chrome(),
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        ));
        let video = p
            .transcoding_profiles
            .iter()
            .find(|t| t.kind == ProfileKind::Video)
            .map(|t| {
                (
                    t.container.as_str(),
                    t.video_codec.as_str(),
                    t.audio_codec.as_str(),
                )
            });
        assert_eq!(video, Some(("ts", "h264", "aac")));
        assert!(
            p.transcoding_profiles
                .iter()
                .any(|t| t.kind == ProfileKind::Audio && t.container == "mp3")
        );
    }
}
