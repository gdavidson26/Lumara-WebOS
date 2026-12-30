//! The direct-play ladder: picks how a media source reaches the player and
//! explains any conversion in plain words.
//!
//! The server compares the file with our device profile and says whether it
//! can be played as-is, and if not, why (`TranscodeReasons`). This module
//! turns that answer into one of four rungs, best first:
//!
//! 1. **Direct play**: the original file, untouched.
//! 2. **Direct stream**: only the container changes (e.g. MKV → fMP4 HLS);
//!    video and audio are copied.
//! 3. **Audio conversion**: video copied, audio converted (e.g. DTS → AAC).
//! 4. **Video conversion**: the server re-encodes video. Always shows why, and
//!    is refused outright when "Never convert video" is on.

use lumara_core::playback::{MediaSource, PlayMethod, StreamKind, VideoRange};

use crate::caps::{AudioCodec, Container, DeviceCapabilities, VideoCodec};
use crate::profile::PlaybackPrefs;

/// Which rung of the ladder a playback landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rung {
    /// Original file.
    DirectPlay,
    /// Container changed only.
    DirectStream,
    /// Audio converted, video copied.
    AudioConversion,
    /// Video converted.
    VideoConversion,
}

impl Rung {
    /// What progress reports call it.
    pub fn method(self) -> PlayMethod {
        match self {
            Rung::DirectPlay => PlayMethod::DirectPlay,
            Rung::DirectStream => PlayMethod::DirectStream,
            Rung::AudioConversion | Rung::VideoConversion => PlayMethod::Transcode,
        }
    }
}

/// One reason the server gave for not playing the file as-is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The browser can't open this container.
    Container,
    /// Video codec not supported.
    VideoCodec,
    /// Video profile/level not supported (e.g. H.264 High 10).
    VideoProfile,
    /// Picture larger than the screen allows.
    Resolution,
    /// 10/12-bit video on a device that only decodes 8-bit.
    BitDepth,
    /// HDR or Dolby Vision the screen can't show.
    DynamicRange,
    /// Interlaced, anamorphic, odd frame rate or reference frames.
    VideoOther,
    /// Above the bitrate cap.
    Bitrate,
    /// Subtitles that have to be burned into the picture.
    Subtitles,
    /// Audio codec not supported.
    AudioCodec,
    /// More audio channels than allowed.
    AudioChannels,
    /// Other audio limits (sample rate, bit depth, profile).
    AudioOther,
    /// The server gave a reason this version doesn't know.
    Unknown,
}

impl Reason {
    /// Maps Jellyfin's `TranscodeReason` names (12.x OpenAPI enum).
    pub fn from_server(name: &str) -> Reason {
        match name {
            "ContainerNotSupported" | "DirectPlayError" => Reason::Container,
            "VideoCodecNotSupported" | "VideoCodecTagNotSupported" | "UnknownVideoStreamInfo" => {
                Reason::VideoCodec
            }
            "VideoProfileNotSupported" | "VideoLevelNotSupported" => Reason::VideoProfile,
            "VideoResolutionNotSupported" => Reason::Resolution,
            "VideoBitDepthNotSupported" => Reason::BitDepth,
            "VideoRangeTypeNotSupported" => Reason::DynamicRange,
            "RefFramesNotSupported"
            | "AnamorphicVideoNotSupported"
            | "InterlacedVideoNotSupported"
            | "VideoFramerateNotSupported" => Reason::VideoOther,
            "ContainerBitrateExceedsLimit" | "VideoBitrateNotSupported" => Reason::Bitrate,
            "SubtitleCodecNotSupported" => Reason::Subtitles,
            "AudioCodecNotSupported" | "UnknownAudioStreamInfo" | "SecondaryAudioNotSupported" => {
                Reason::AudioCodec
            }
            "AudioChannelsNotSupported" => Reason::AudioChannels,
            "AudioProfileNotSupported"
            | "AudioSampleRateNotSupported"
            | "AudioBitDepthNotSupported"
            | "AudioBitrateNotSupported" => Reason::AudioOther,
            _ => Reason::Unknown,
        }
    }

    /// Whether this reason forces the video to be re-encoded.
    pub fn needs_video_conversion(self) -> bool {
        matches!(
            self,
            Reason::VideoCodec
                | Reason::VideoProfile
                | Reason::Resolution
                | Reason::BitDepth
                | Reason::DynamicRange
                | Reason::VideoOther
                | Reason::Bitrate
                | Reason::Subtitles
                | Reason::Unknown
        )
    }

    /// Whether this is an audio-only reason.
    pub fn is_audio(self) -> bool {
        matches!(
            self,
            Reason::AudioCodec | Reason::AudioChannels | Reason::AudioOther
        )
    }

    /// One sentence for the playback info panel. The UI translates via the
    /// i18n key; this is the English text and the key's default.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Reason::Container => "playback.reason.container",
            Reason::VideoCodec => "playback.reason.video_codec",
            Reason::VideoProfile => "playback.reason.video_profile",
            Reason::Resolution => "playback.reason.resolution",
            Reason::BitDepth => "playback.reason.bit_depth",
            Reason::DynamicRange => "playback.reason.dynamic_range",
            Reason::VideoOther => "playback.reason.video_other",
            Reason::Bitrate => "playback.reason.bitrate",
            Reason::Subtitles => "playback.reason.subtitles",
            Reason::AudioCodec => "playback.reason.audio_codec",
            Reason::AudioChannels => "playback.reason.audio_channels",
            Reason::AudioOther => "playback.reason.audio_other",
            Reason::Unknown => "playback.reason.unknown",
        }
    }
}

/// Where the player should get the stream from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamTarget {
    /// The original file (the server's static stream endpoint).
    File,
    /// An HLS playlist, relative to the server address.
    Hls(String),
    /// A converted stream the media element plays as one file (music
    /// converted to MP3), relative to the server address. No hls.js.
    Progressive(String),
}

/// The decision for one media source.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Ladder rung.
    pub rung: Rung,
    /// Where to load from.
    pub target: StreamTarget,
    /// Why it isn't direct play (empty for direct play), de-duplicated.
    pub reasons: Vec<Reason>,
}

/// Why a source can't be played at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// The video needs converting, but the viewer turned that off.
    VideoConversionRefused(Vec<Reason>),
    /// The server offered neither the file nor a converted stream.
    NoPlayableStream,
}

/// Whether the server's stream carries a Dolby Vision picture untouched.
///
/// A TV may show Dolby Vision from MP4 but not from MKV. The server then names
/// the dynamic range as its reason, which usually means converting the picture,
/// yet it only repackages: the stream address lists the ranges it may copy
/// (`hevc-rangetype=SDR,...,DOVI`). Seen with Jellyfin 10.11.11 and 12.4, whose
/// FFmpeg then ran with `-codec:v:0 copy -tag:v:0 dvh1`.
fn keeps_dolby_vision(source: &MediaSource, url: &str) -> bool {
    let Some(video) = source.video() else {
        return false;
    };
    if video.range != VideoRange::DolbyVisionOnly {
        return false;
    }
    let name = format!("{}-rangetype=", video.codec);
    url.to_ascii_lowercase()
        .split(['?', '&'])
        .filter_map(|part| part.strip_prefix(&name))
        .any(|ranges| ranges.replace("%2c", ",").split(',').any(|r| r == "dovi"))
}

/// Chooses the rung for a source the server has already evaluated.
pub fn decide(source: &MediaSource, prefs: &PlaybackPrefs) -> Result<Plan, PlanError> {
    if source.supports_direct_play {
        return Ok(Plan {
            rung: Rung::DirectPlay,
            target: StreamTarget::File,
            reasons: Vec::new(),
        });
    }
    let Some(url) = source.transcoding_url.clone() else {
        return Err(PlanError::NoPlayableStream);
    };

    let mut reasons: Vec<Reason> = Vec::new();
    let repackaged = keeps_dolby_vision(source, &url);
    for r in source
        .transcode_reasons
        .iter()
        .map(|s| Reason::from_server(s))
        .map(|r| match r {
            Reason::DynamicRange if repackaged => Reason::Container,
            r => r,
        })
    {
        if !reasons.contains(&r) {
            reasons.push(r);
        }
    }

    // The server's URL is the final word on whether video is copied:
    // Jellyfin writes `allowVideoStreamCopy=false` or `videoCodec=` without
    // the source codec when it re-encodes. Reasons alone can miss the bitrate
    // cap, so check both.
    let url_copies_video = !url
        .to_ascii_lowercase()
        .contains("allowvideostreamcopy=false");
    let video_by_reason = reasons.iter().any(|r| r.needs_video_conversion());
    let rung = if video_by_reason || !url_copies_video {
        Rung::VideoConversion
    } else if reasons.iter().any(|r| r.is_audio()) {
        Rung::AudioConversion
    } else {
        Rung::DirectStream
    };

    if rung == Rung::VideoConversion && prefs.never_transcode_video {
        return Err(PlanError::VideoConversionRefused(reasons));
    }
    // Music is converted to a plain MP3 stream (see the audio transcoding
    // profile); only playlists go through hls.js.
    let target = if url.to_ascii_lowercase().contains(".m3u8") {
        StreamTarget::Hls(url)
    } else {
        StreamTarget::Progressive(url)
    };
    Ok(Plan {
        rung,
        target,
        reasons,
    })
}

/// Double-checks a "direct play" answer against what this device reported.
///
/// The server decides from our profile, but we've seen it answer "direct
/// play" for files the profile excludes (a codec the browser can't decode),
/// which ends in a frozen first frame. So before trusting the answer, check
/// the container, video codec and chosen audio codec ourselves. The file must
/// also be able to play with that track (see [`crate::tracks`]): most devices
/// can't switch inside a file. Returns false when the caller should ask again
/// with direct play turned off.
pub fn direct_play_holds(
    source: &MediaSource,
    caps: &DeviceCapabilities,
    audio: Option<u32>,
) -> bool {
    let containers: Vec<&str> = source.container.split(',').map(str::trim).collect();
    let is_in = |c: &Container| c.server_names().split(',').any(|n| containers.contains(&n));
    let video_container_ok = caps.containers.iter().any(is_in);
    let video_ok = match source.video() {
        None => true,
        Some(v) => VideoCodec::ALL
            .iter()
            .find(|c| c.server_name() == v.codec)
            .and_then(|c| caps.direct(*c))
            .is_some_and(|s| {
                // Dolby Vision and nothing else shows wrong colors anywhere
                // it isn't decoded.
                v.bit_depth.unwrap_or(8) <= u32::from(s.max_bit_depth)
                    && (v.range != VideoRange::DolbyVisionOnly
                        || caps.dolby_vision.iter().any(is_in))
            }),
    };
    let chosen = audio.or(source.default_audio);
    let audio_stream = chosen
        .and_then(|i| source.stream(i))
        .or_else(|| source.streams_of(StreamKind::Audio).next());
    let audio_ok = match audio_stream {
        None => true,
        Some(a) => AudioCodec::ALL
            .into_iter()
            .find(|c| c.server_name() == a.codec)
            .is_some_and(|c| {
                // Music files (no video) aren't held to a film's limits, as
                // in the profile.
                let film = source.video().is_some();
                let most = caps.channel_limit(c).filter(|_| film);
                let plays = if film {
                    caps.film_audio(c)
                } else {
                    caps.direct_audio.contains(&c)
                };
                plays && a.channels.unwrap_or(2) <= most.unwrap_or(u32::MAX)
            }),
    };
    let track_ok = crate::tracks::file_offers(source, caps, chosen);
    // Music (no video stream) comes in its own containers (.mp3, .flac,
    // .m4a): check those against the audio codec instead of the video list,
    // or every song would be sent for conversion.
    let container_ok = match (source.video(), audio_stream) {
        (None, Some(a)) => AudioCodec::ALL
            .iter()
            .find(|c| c.server_name() == a.codec)
            .and_then(|c| c.music_containers())
            .is_some_and(|names| names.split(',').any(|n| containers.contains(&n))),
        _ => video_container_ok,
    };
    // What the player opens the film with decides whether it starts, not the
    // chosen track. That's the first one or the default one, depending on the
    // device, so neither may be a codec it only plays as music.
    let starts = source.video().is_none()
        || !source
            .streams_of(StreamKind::Audio)
            .filter(|a| !a.is_external)
            .enumerate()
            .filter(|(i, a)| *i == 0 || a.is_default)
            .any(|(_, a)| {
                let blocks = |c: &AudioCodec| c.server_name() == a.codec;
                caps.music_only.iter().any(blocks)
            });
    container_ok && video_ok && audio_ok && track_ok && starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(direct: bool, url: Option<&str>, reasons: &[&str]) -> MediaSource {
        MediaSource {
            id: "s".into(),
            name: "File".into(),
            container: "mkv".into(),
            bitrate: None,
            size: None,
            runtime_ticks: None,
            streams: Vec::new(),
            default_audio: None,
            default_subtitle: None,
            supports_direct_play: direct,
            supports_direct_stream: url.is_some(),
            transcoding_url: url.map(String::from),
            transcode_reasons: reasons.iter().map(|s| s.to_string()).collect(),
            attachments: Vec::new(),
            live_stream_id: None,
        }
    }

    const COPY: &str =
        "/videos/1/master.m3u8?VideoCodec=h264,hevc&AudioCodec=aac&allowVideoStreamCopy=true";
    const ENCODE: &str = "/videos/1/master.m3u8?VideoCodec=h264&allowVideoStreamCopy=false";

    #[test]
    fn converted_music_plays_as_one_stream() {
        let url = "/audio/1/stream.mp3?AudioCodec=mp3&AudioBitrate=128000";
        let p = decide(
            &source(false, Some(url), &["AudioCodecNotSupported"]),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(p.target, StreamTarget::Progressive(url.into()));
        let p = decide(
            &source(false, Some(COPY), &["ContainerNotSupported"]),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert!(matches!(p.target, StreamTarget::Hls(_)));
    }

    #[test]
    fn direct_play_wins() {
        let p = decide(&source(true, Some(COPY), &[]), &PlaybackPrefs::default()).unwrap();
        assert_eq!(p.rung, Rung::DirectPlay);
        assert_eq!(p.target, StreamTarget::File);
    }

    #[test]
    fn container_only_is_direct_stream() {
        let p = decide(
            &source(false, Some(COPY), &["ContainerNotSupported"]),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(p.rung, Rung::DirectStream);
        assert_eq!(p.rung.method(), PlayMethod::DirectStream);
        assert_eq!(p.reasons, vec![Reason::Container]);
    }

    #[test]
    fn audio_only_conversion() {
        let p = decide(
            &source(
                false,
                Some(COPY),
                &["ContainerNotSupported", "AudioCodecNotSupported"],
            ),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(p.rung, Rung::AudioConversion);
        assert_eq!(p.rung.method(), PlayMethod::Transcode);
    }

    #[test]
    fn video_conversion_by_reason_or_url() {
        let by_reason = decide(
            &source(false, Some(COPY), &["VideoCodecNotSupported"]),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(by_reason.rung, Rung::VideoConversion);
        let by_url = decide(
            &source(false, Some(ENCODE), &["ContainerNotSupported"]),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(by_url.rung, Rung::VideoConversion);
    }

    #[test]
    fn never_convert_video_refuses_but_allows_lower_rungs() {
        let prefs = PlaybackPrefs {
            never_transcode_video: true,
            ..Default::default()
        };
        let err = decide(
            &source(false, Some(ENCODE), &["VideoRangeTypeNotSupported"]),
            &prefs,
        )
        .unwrap_err();
        assert_eq!(
            err,
            PlanError::VideoConversionRefused(vec![Reason::DynamicRange])
        );
        assert!(
            decide(
                &source(false, Some(COPY), &["AudioCodecNotSupported"]),
                &prefs
            )
            .is_ok()
        );
    }

    #[test]
    fn nothing_offered() {
        assert_eq!(
            decide(
                &source(false, None, &["ContainerNotSupported"]),
                &PlaybackPrefs::default()
            ),
            Err(PlanError::NoPlayableStream)
        );
    }

    #[test]
    fn reasons_deduplicate_and_map() {
        let p = decide(
            &source(
                false,
                Some(ENCODE),
                &[
                    "VideoCodecNotSupported",
                    "UnknownVideoStreamInfo",
                    "SomethingNew",
                ],
            ),
            &PlaybackPrefs::default(),
        )
        .unwrap();
        assert_eq!(p.reasons, vec![Reason::VideoCodec, Reason::Unknown]);
    }

    mod holds {
        use super::*;
        use crate::caps::tests::chrome_windows;
        use lumara_core::playback::MediaStream;

        fn stream(index: u32, kind: StreamKind, codec: &str) -> MediaStream {
            MediaStream {
                index,
                kind,
                codec: codec.into(),
                language: None,
                display_title: String::new(),
                title: None,
                channels: None,
                bitrate: None,
                width: None,
                height: None,
                bit_depth: Some(8),
                frame_rate: None,
                profile: None,
                range: VideoRange::Sdr,
                dolby: None,
                is_default: false,
                is_forced: false,
                is_external: false,
                is_text: false,
                delivery_url: None,
            }
        }

        fn file(container: &str, video: &str, audio: &[&str]) -> MediaSource {
            let mut s = source(true, None, &[]);
            s.container = container.into();
            s.streams.push(stream(0, StreamKind::Video, video));
            for (i, a) in audio.iter().enumerate() {
                s.streams.push(stream(i as u32 + 1, StreamKind::Audio, a));
            }
            s.default_audio = Some(1);
            s
        }

        #[test]
        fn checks_container_codecs_and_track() {
            let mut r = chrome_windows();
            r.can_play.insert("video/x-matroska".into(), true);
            let caps = DeviceCapabilities::from_probe(&r);
            assert!(direct_play_holds(
                &file("mov,mp4,m4a", "h264", &["aac"]),
                &caps,
                None
            ));
            assert!(direct_play_holds(
                &file("mkv", "hevc", &["aac", "ac3"]),
                &caps,
                Some(1)
            ));
            assert!(
                !direct_play_holds(&file("mkv", "hevc", &["eac3"]), &caps, None),
                "browser can't decode E-AC-3"
            );
            assert!(
                !direct_play_holds(&file("mkv", "h264", &["aac", "ac3"]), &caps, Some(2)),
                "non-default track"
            );
            assert!(
                !direct_play_holds(&file("avi", "h264", &["aac"]), &caps, None),
                "unknown container"
            );
            let no_mkv = DeviceCapabilities::from_probe(&chrome_windows());
            assert!(!direct_play_holds(
                &file("mkv", "h264", &["aac"]),
                &no_mkv,
                None
            ));
        }

        #[test]
        fn dolby_vision_alone_needs_a_device_and_container_for_it() {
            let mut caps = DeviceCapabilities::from_probe(&chrome_windows());
            let film = |container: &str, range| {
                let mut f = file(container, "hevc", &["aac"]);
                f.streams[0].range = range;
                f.streams[0].bit_depth = Some(10);
                f
            };
            let mp4 = film("mov,mp4,m4a", VideoRange::DolbyVisionOnly);
            assert!(!direct_play_holds(&mp4, &caps, None));
            let with_hdr10 = film("mov,mp4,m4a", VideoRange::DolbyVision);
            assert!(direct_play_holds(&with_hdr10, &caps, None));

            caps.containers.push(Container::Mkv);
            caps.dolby_vision = vec![Container::Mp4];
            assert!(direct_play_holds(&mp4, &caps, None));
            let mkv = film("mkv", VideoRange::DolbyVisionOnly);
            assert!(!direct_play_holds(&mkv, &caps, None));
        }

        #[test]
        fn repackaged_dolby_vision_is_not_a_conversion() {
            let plan = |ranges: &str| {
                let mut f = file("mkv", "hevc", &["eac3"]);
                f.streams[0].range = VideoRange::DolbyVisionOnly;
                f.supports_direct_play = false;
                f.transcode_reasons = vec!["VideoRangeTypeNotSupported".into()];
                f.transcoding_url = Some(format!(
                    "/videos/1/master.m3u8?VideoCodec=h264,hevc&hevc-rangetype={ranges}&h264-rangetype=SDR"
                ));
                let never = PlaybackPrefs {
                    never_transcode_video: true,
                    ..Default::default()
                };
                decide(&f, &never)
            };
            for ranges in ["SDR,DOVIWithHDR10,DOVI", "SDR%2CDOVI"] {
                let p = plan(ranges).unwrap();
                assert_eq!(p.rung, Rung::DirectStream);
                assert_eq!(p.reasons, [Reason::Container]);
            }
            // Only the kinds with another picture inside: this one is converted.
            assert_eq!(
                plan("SDR,DOVIWithHDR10"),
                Err(PlanError::VideoConversionRefused(vec![
                    Reason::DynamicRange
                ]))
            );
        }

        /// A song has no video stream and comes in a music container.
        fn song(container: &str, codec: &str) -> MediaSource {
            let mut s = source(true, None, &[]);
            s.container = container.into();
            s.streams.push(stream(0, StreamKind::Audio, codec));
            s.default_audio = Some(0);
            s
        }

        #[test]
        fn music_files_use_music_containers() {
            let caps = DeviceCapabilities::from_probe(&chrome_windows());
            assert!(direct_play_holds(&song("mp3", "mp3"), &caps, None));
            assert!(direct_play_holds(&song("flac", "flac"), &caps, None));
            assert!(direct_play_holds(&song("m4a", "aac"), &caps, None));
            assert!(
                !direct_play_holds(&song("asf", "wmav2"), &caps, None),
                "WMA isn't playable in a browser"
            );
            assert!(
                !direct_play_holds(&song("mp3", "flac"), &caps, None),
                "codec in the wrong container"
            );
        }
    }
}
