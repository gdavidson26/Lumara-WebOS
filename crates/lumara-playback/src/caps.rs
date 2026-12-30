//! What a device can decode, and how we find out.
//!
//! On the web the only honest source is the browser itself:
//! `HTMLVideoElement.canPlayType()` for files the `<video>` element opens
//! directly, and `MediaSource.isTypeSupported()` for what hls.js can feed
//! through Media Source Extensions. [`probe_queries`] lists exactly which MIME
//! strings to ask about; the platform layer runs them and hands back a
//! [`ProbeReport`], and [`DeviceCapabilities::from_probe`] turns the answers
//! into codec support. Keeping the questions and the interpretation here means
//! every platform probe feeds the same, unit-tested logic.
//!
//! MIME/codec strings follow RFC 6381 and the WebM/AV1 codec registries:
//! <https://developer.mozilla.org/en-US/docs/Web/Media/Formats/codecs_parameter>.

use std::collections::BTreeMap;

use lumara_core::playback::VideoRange;

/// Video codecs Lumara knows how to ask about. Names match ffmpeg/Jellyfin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoCodec {
    /// H.264 / AVC.
    H264,
    /// H.265 / HEVC.
    Hevc,
    /// AV1.
    Av1,
    /// VP9.
    Vp9,
    /// VP8.
    Vp8,
    /// MPEG-2: DVDs and older TV recordings. No browser plays it; TVs do.
    Mpeg2,
}

impl VideoCodec {
    /// Every codec, in preference order for transcoding targets (best first).
    pub const ALL: [VideoCodec; 6] = [
        VideoCodec::Hevc,
        VideoCodec::Av1,
        VideoCodec::H264,
        VideoCodec::Vp9,
        VideoCodec::Vp8,
        VideoCodec::Mpeg2,
    ];

    /// The name the server uses.
    pub fn server_name(self) -> &'static str {
        match self {
            VideoCodec::H264 => "h264",
            VideoCodec::Hevc => "hevc",
            VideoCodec::Av1 => "av1",
            VideoCodec::Vp9 => "vp9",
            VideoCodec::Vp8 => "vp8",
            VideoCodec::Mpeg2 => "mpeg2video",
        }
    }
}

/// Audio codecs Lumara knows how to ask about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioCodec {
    /// AAC (LC).
    Aac,
    /// MP3.
    Mp3,
    /// Opus.
    Opus,
    /// Vorbis.
    Vorbis,
    /// FLAC.
    Flac,
    /// ALAC.
    Alac,
    /// Dolby Digital.
    Ac3,
    /// Dolby Digital Plus.
    Eac3,
    /// DTS.
    Dts,
    /// Dolby TrueHD.
    TrueHd,
    /// MPEG-1 Layer II, the sound of many TV recordings.
    Mp2,
}

impl AudioCodec {
    /// Server container names a music file with this codec comes in, when
    /// the browser's media element opens it directly (an `.mp3`, a `.m4a`...).
    /// One list for the DeviceProfile and for [`crate::direct_play_holds`],
    /// so the two can't disagree. `None`: not a music codec we direct play.
    pub fn music_containers(self) -> Option<&'static str> {
        Some(match self {
            AudioCodec::Mp3 => "mp3",
            AudioCodec::Flac => "flac",
            AudioCodec::Aac | AudioCodec::Alac => "m4a,m4b,mp4,aac",
            AudioCodec::Opus => "ogg,opus,webm",
            AudioCodec::Vorbis => "ogg,webm",
            _ => return None,
        })
    }

    /// Every codec, in preference order for transcoding targets (best first).
    pub const ALL: [AudioCodec; 11] = [
        AudioCodec::Aac,
        AudioCodec::Eac3,
        AudioCodec::Ac3,
        AudioCodec::Opus,
        AudioCodec::Flac,
        AudioCodec::Mp3,
        AudioCodec::Alac,
        AudioCodec::Vorbis,
        AudioCodec::Dts,
        AudioCodec::TrueHd,
        AudioCodec::Mp2,
    ];

    /// The name the server uses.
    pub fn server_name(self) -> &'static str {
        match self {
            AudioCodec::Aac => "aac",
            AudioCodec::Mp3 => "mp3",
            AudioCodec::Opus => "opus",
            AudioCodec::Vorbis => "vorbis",
            AudioCodec::Flac => "flac",
            AudioCodec::Alac => "alac",
            AudioCodec::Ac3 => "ac3",
            AudioCodec::Eac3 => "eac3",
            AudioCodec::Dts => "dts",
            AudioCodec::TrueHd => "truehd",
            AudioCodec::Mp2 => "mp2",
        }
    }
}

/// Containers the `<video>` element might open directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Container {
    /// MP4 / M4V / MOV family.
    Mp4,
    /// WebM.
    Webm,
    /// Matroska.
    Mkv,
    /// MPEG transport stream.
    Ts,
}

impl Container {
    /// Every container.
    pub const ALL: [Container; 4] = [
        Container::Mp4,
        Container::Webm,
        Container::Mkv,
        Container::Ts,
    ];

    /// Server container names this covers (Jellyfin reports ffprobe's names).
    pub fn server_names(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4,m4v,mov",
            Container::Webm => "webm",
            Container::Mkv => "mkv",
            Container::Ts => "ts,mpegts,m2ts",
        }
    }

    /// MIME type used to ask the browser.
    fn mime(self) -> &'static str {
        match self {
            Container::Mp4 => "video/mp4",
            Container::Webm => "video/webm",
            Container::Mkv => "video/x-matroska",
            Container::Ts => "video/mp2t",
        }
    }
}

/// Which browser API a probe question goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProbeApi {
    /// `HTMLVideoElement.canPlayType` (direct play of files).
    CanPlayType,
    /// `MediaSource.isTypeSupported` (HLS through hls.js).
    MediaSource,
}

/// One question for the browser.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProbeQuery {
    /// API to call.
    pub api: ProbeApi,
    /// MIME string, with codecs parameter where relevant.
    pub mime: String,
}

/// What we ask about each codec. The codec strings pick a profile/level that a
/// typical 1080p/4K file needs, so "yes" means "plays real files", not "knows
/// the name". `ten_bit` is the 10-bit variant used to decide bit-depth limits.
struct CodecQuestions {
    eight_bit: &'static str,
    ten_bit: Option<&'static str>,
}

/// `None`: browsers don't know the codec, so asking is pointless and only a
/// platform's own table can add it (see [`crate::webos`]).
fn video_questions(c: VideoCodec) -> Option<CodecQuestions> {
    Some(match c {
        // High profile, level 5.1: 4K30 H.264.
        VideoCodec::H264 => CodecQuestions {
            eight_bit: "video/mp4; codecs=\"avc1.640033\"",
            ten_bit: None,
        },
        // Main at L5.1 / Main 10 at L5.1 (4K).
        VideoCodec::Hevc => CodecQuestions {
            eight_bit: "video/mp4; codecs=\"hvc1.1.6.L153.B0\"",
            ten_bit: Some("video/mp4; codecs=\"hvc1.2.4.L153.B0\""),
        },
        // Main profile, level 5.1 (4K), 8-bit / 10-bit.
        VideoCodec::Av1 => CodecQuestions {
            eight_bit: "video/mp4; codecs=\"av01.0.13M.08\"",
            ten_bit: Some("video/mp4; codecs=\"av01.0.13M.10\""),
        },
        // Profile 0 8-bit / profile 2 10-bit, level 5.1.
        VideoCodec::Vp9 => CodecQuestions {
            eight_bit: "video/webm; codecs=\"vp09.00.51.08\"",
            ten_bit: Some("video/webm; codecs=\"vp09.02.51.10\""),
        },
        VideoCodec::Vp8 => CodecQuestions {
            eight_bit: "video/webm; codecs=\"vp8\"",
            ten_bit: None,
        },
        VideoCodec::Mpeg2 => return None,
    })
}

/// `None` as for [`video_questions`]. MP2 has no name of its own: browsers
/// say yes to `mp4a.6B` and mean MP3.
fn audio_question(c: AudioCodec) -> Option<&'static str> {
    Some(match c {
        AudioCodec::Aac => "audio/mp4; codecs=\"mp4a.40.2\"",
        AudioCodec::Mp3 => "audio/mpeg",
        AudioCodec::Opus => "audio/mp4; codecs=\"opus\"",
        AudioCodec::Vorbis => "audio/webm; codecs=\"vorbis\"",
        AudioCodec::Flac => "audio/mp4; codecs=\"flac\"",
        AudioCodec::Alac => "audio/mp4; codecs=\"alac\"",
        AudioCodec::Ac3 => "audio/mp4; codecs=\"ac-3\"",
        AudioCodec::Eac3 => "audio/mp4; codecs=\"ec-3\"",
        AudioCodec::Dts => "audio/mp4; codecs=\"dtsc\"",
        AudioCodec::TrueHd => "audio/mp4; codecs=\"mlpa\"",
        AudioCodec::Mp2 => return None,
    })
}

/// Native HLS (Safari, iOS, some TVs) answers this with "maybe"/"probably".
const NATIVE_HLS: &str = "application/vnd.apple.mpegurl";

/// Dolby Vision profile 5 at level 6 (4K at 24 frames), which has no other
/// picture to fall back on: a yes means the screen really shows Dolby Vision.
/// Jellyfin's web app asks the same question (`browserDeviceProfile.js`).
const DOLBY_VISION: &str = "video/mp4; codecs=\"dvh1.05.06\"";

/// Every question the platform probe must answer.
pub fn probe_queries() -> Vec<ProbeQuery> {
    let mut q = Vec::new();
    let mut add = |api, mime: &str| {
        q.push(ProbeQuery {
            api,
            mime: mime.to_string(),
        })
    };
    for v in VideoCodec::ALL.into_iter().filter_map(video_questions) {
        for api in [ProbeApi::CanPlayType, ProbeApi::MediaSource] {
            add(api, v.eight_bit);
            if let Some(t) = v.ten_bit {
                add(api, t);
            }
        }
    }
    for a in AudioCodec::ALL.into_iter().filter_map(audio_question) {
        add(ProbeApi::CanPlayType, a);
        add(ProbeApi::MediaSource, a);
    }
    for c in Container::ALL {
        add(ProbeApi::CanPlayType, c.mime());
    }
    add(ProbeApi::CanPlayType, NATIVE_HLS);
    add(ProbeApi::CanPlayType, DOLBY_VISION);
    q.sort();
    q.dedup();
    q
}

/// Raw answers from the platform, plus display facts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProbeReport {
    /// `canPlayType` answers: true for "maybe" or "probably".
    pub can_play: BTreeMap<String, bool>,
    /// `MediaSource.isTypeSupported` answers. Empty if MSE is missing.
    pub mse: BTreeMap<String, bool>,
    /// MSE exists at all (`window.MediaSource` or `ManagedMediaSource`).
    pub has_mse: bool,
    /// Screen size in physical pixels: CSS size × devicePixelRatio, or the
    /// panel's own size where the platform tells it (LG TVs).
    pub screen_width: u32,
    /// Screen height in physical pixels.
    pub screen_height: u32,
    /// `(dynamic-range: high)` matched: the display can show HDR.
    pub hdr_display: bool,
    /// Set on LG TVs: their published format support corrects the browser's
    /// answers (see [`crate::webos`]).
    pub webos: Option<crate::webos::WebOsTv>,
}

impl ProbeReport {
    fn yes(&self, api: ProbeApi, mime: &str) -> bool {
        let map = match api {
            ProbeApi::CanPlayType => &self.can_play,
            ProbeApi::MediaSource => &self.mse,
        };
        map.get(mime).copied().unwrap_or(false)
    }
}

/// Support for one video codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoSupport {
    /// The codec.
    pub codec: VideoCodec,
    /// Highest bit depth it decodes (8 or 10).
    pub max_bit_depth: u8,
}

/// What the device can decode, by delivery path.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceCapabilities {
    /// Video codecs the `<video>` element plays from a file.
    pub direct_video: Vec<VideoSupport>,
    /// Audio codecs the `<video>` element plays from a file.
    pub direct_audio: Vec<AudioCodec>,
    /// Those of `direct_audio` that only play as music. A film whose first or
    /// default track has such sound may not start, whichever track is wanted.
    pub music_only: Vec<AudioCodec>,
    /// Containers the `<video>` element opens.
    pub containers: Vec<Container>,
    /// Video codecs hls.js (MSE) can play in fMP4 segments.
    pub hls_video: Vec<VideoSupport>,
    /// Audio codecs hls.js (MSE) can play in fMP4 segments.
    pub hls_audio: Vec<AudioCodec>,
    /// The browser can play HLS itself. Only used when MSE is missing (the
    /// player prefers hls.js otherwise); then `hls_video`/`hls_audio` come
    /// from canPlayType instead of MSE.
    pub native_hls: bool,
    /// Converted streams go to the device's own HLS player first, with hls.js
    /// as the fallback. For TVs whose video hardware shows a better picture
    /// that way (see `crate::webos`).
    pub device_hls: bool,
    /// Converted streams should come in TS segments rather than fMP4, for
    /// players that lose sync in fMP4 (see `crate::webos`).
    pub prefers_ts: bool,
    /// The device's own HLS player can be told where to open a stream, so it
    /// needn't load the beginning and jump (see `crate::webos`).
    pub opens_at_place: bool,
    /// The page can choose which sound track of an original file is heard
    /// (see [`crate::tracks`]). Otherwise the device plays the one it likes,
    /// and any other comes from the server as a stream.
    pub switches_audio: bool,
    /// Largest picture worth sending (physical screen size, rounded up to a
    /// standard resolution so a 1440p window still gets 4K files as-is).
    pub max_width: u32,
    /// See `max_width`.
    pub max_height: u32,
    /// HDR ranges that can be shown without the server tone-mapping.
    pub hdr: Vec<VideoRange>,
    /// Containers whose Dolby Vision the device shows as such. Empty: none,
    /// and files with nothing but Dolby Vision are converted.
    pub dolby_vision: Vec<Container>,
    /// Plays the HDR10 picture inside files whose Dolby Vision it can't use:
    /// two-layer Blu-ray copies (profile 7) and files with wrong Dolby Vision
    /// data. Without this the server converts the whole film.
    pub ignores_dolby_layer: bool,
    /// Most channels converted sound may have, whatever the viewer chose.
    pub converted_channels: Option<u32>,
    /// Most channels a film's sound may have to play as it is, for codecs
    /// where the device differs from the automatic limit
    /// ([`crate::profile::AUTO_CHANNELS`]).
    pub channel_limits: Vec<(AudioCodec, u32)>,
}

impl DeviceCapabilities {
    /// Whether a film's sound in this codec plays from the original file.
    pub fn film_audio(&self, codec: AudioCodec) -> bool {
        self.direct_audio.contains(&codec) && !self.music_only.contains(&codec)
    }

    /// The device's own channel limit for a codec, if it has one.
    pub fn channel_limit(&self, codec: AudioCodec) -> Option<u32> {
        self.channel_limits
            .iter()
            .find(|(c, _)| *c == codec)
            .map(|(_, most)| *most)
    }

    /// Interprets a probe.
    pub fn from_probe(report: &ProbeReport) -> Self {
        let video_for = |api: ProbeApi| -> Vec<VideoSupport> {
            VideoCodec::ALL
                .iter()
                .filter_map(|&c| {
                    let q = video_questions(c)?;
                    if !report.yes(api, q.eight_bit) {
                        return None;
                    }
                    let ten = q.ten_bit.is_some_and(|t| report.yes(api, t));
                    Some(VideoSupport {
                        codec: c,
                        max_bit_depth: if ten { 10 } else { 8 },
                    })
                })
                .collect()
        };
        let audio_for = |api: ProbeApi| -> Vec<AudioCodec> {
            AudioCodec::ALL
                .iter()
                .copied()
                .filter(|&c| audio_question(c).is_some_and(|q| report.yes(api, q)))
                .collect()
        };

        let native_hls = report.yes(ProbeApi::CanPlayType, NATIVE_HLS);
        let direct_video = video_for(ProbeApi::CanPlayType);
        let direct_audio = audio_for(ProbeApi::CanPlayType);
        // The player uses hls.js (MSE) whenever MSE exists, so MSE's answers
        // decide; native HLS players decode what the <video> element decodes.
        let (hls_video, hls_audio) = if report.has_mse {
            (
                video_for(ProbeApi::MediaSource),
                audio_for(ProbeApi::MediaSource),
            )
        } else if native_hls {
            (direct_video.clone(), direct_audio.clone())
        } else {
            (Vec::new(), Vec::new())
        };

        let (max_width, max_height) =
            round_up_resolution(report.screen_width, report.screen_height);
        // Browsers only say whether the screen is HDR, not which kinds it knows.
        // HDR10+ counts, since some monitors do show it.
        let hdr = if report.hdr_display {
            vec![VideoRange::Hdr10, VideoRange::Hdr10Plus, VideoRange::Hlg]
        } else {
            Vec::new()
        };

        let mut caps = DeviceCapabilities {
            direct_video,
            direct_audio,
            music_only: Vec::new(),
            containers: Container::ALL
                .iter()
                .copied()
                .filter(|c| report.yes(ProbeApi::CanPlayType, c.mime()))
                .collect(),
            hls_video,
            hls_audio,
            native_hls,
            device_hls: false,
            prefers_ts: false,
            opens_at_place: false,
            switches_audio: false,
            max_width,
            max_height,
            hdr,
            dolby_vision: Vec::new(),
            ignores_dolby_layer: false,
            converted_channels: None,
            channel_limits: Vec::new(),
        };
        if let Some(tv) = report.webos {
            let dolby_vision = report.yes(ProbeApi::CanPlayType, DOLBY_VISION);
            crate::webos::correct(&mut caps, tv, dolby_vision);
        }
        caps
    }

    /// The device can play HLS at all (needed for any conversion).
    pub fn can_play_hls(&self) -> bool {
        !self.hls_video.is_empty()
    }

    /// Direct-play support for a codec, if any.
    pub fn direct(&self, codec: VideoCodec) -> Option<VideoSupport> {
        self.direct_video.iter().copied().find(|v| v.codec == codec)
    }
}

/// Rounds a screen size up to the next standard video resolution, so files
/// close to the screen size still play as-is (a 2560×1440 monitor gets 4K
/// files untouched; the browser scales them). Unknown sizes allow 4K.
fn round_up_resolution(w: u32, h: u32) -> (u32, u32) {
    const STEPS: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (3840, 2160), (7680, 4320)];
    if w == 0 || h == 0 {
        return (3840, 2160);
    }
    let (w, h) = if h > w { (h, w) } else { (w, h) };
    STEPS
        .iter()
        .copied()
        .find(|&(sw, sh)| w <= sw && h <= sh)
        .unwrap_or(STEPS[3])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Answers like desktop Chrome on Windows with a GPU that decodes HEVC:
    /// MP4/WebM, H.264/HEVC/AV1/VP9, AAC/Opus/FLAC/MP3, no Dolby, no MKV.
    pub(crate) fn chrome_windows() -> ProbeReport {
        let mut r = ProbeReport {
            has_mse: true,
            screen_width: 1920,
            screen_height: 1080,
            ..Default::default()
        };
        let yes_video = [
            "video/mp4; codecs=\"avc1.640033\"",
            "video/mp4; codecs=\"hvc1.1.6.L153.B0\"",
            "video/mp4; codecs=\"hvc1.2.4.L153.B0\"",
            "video/mp4; codecs=\"av01.0.13M.08\"",
            "video/mp4; codecs=\"av01.0.13M.10\"",
            "video/webm; codecs=\"vp09.00.51.08\"",
            "video/webm; codecs=\"vp09.02.51.10\"",
            "video/webm; codecs=\"vp8\"",
        ];
        let yes_audio = [
            "audio/mp4; codecs=\"mp4a.40.2\"",
            "audio/mpeg",
            "audio/mp4; codecs=\"opus\"",
            "audio/webm; codecs=\"vorbis\"",
            "audio/mp4; codecs=\"flac\"",
        ];
        for m in yes_video.iter().chain(yes_audio.iter()) {
            r.can_play.insert(m.to_string(), true);
            r.mse.insert(m.to_string(), true);
        }
        r.mse.remove("audio/mpeg");
        r.can_play.insert("video/mp4".into(), true);
        r.can_play.insert("video/webm".into(), true);
        r
    }

    #[test]
    fn every_question_is_asked_once() {
        let q = probe_queries();
        let mut sorted = q.clone();
        sorted.dedup();
        assert_eq!(q.len(), sorted.len());
        assert!(q.iter().any(|x| x.mime == NATIVE_HLS));
    }

    #[test]
    fn chrome_capabilities() {
        let c = DeviceCapabilities::from_probe(&chrome_windows());
        assert_eq!(
            c.direct(VideoCodec::Hevc).map(|v| v.max_bit_depth),
            Some(10)
        );
        assert_eq!(c.direct(VideoCodec::H264).map(|v| v.max_bit_depth), Some(8));
        assert!(c.containers.contains(&Container::Mp4));
        assert!(!c.containers.contains(&Container::Mkv));
        assert!(!c.direct_audio.contains(&AudioCodec::Ac3));
        assert!(c.can_play_hls());
        assert!(!c.native_hls);
        assert!(!c.hls_audio.contains(&AudioCodec::Mp3));
        assert_eq!((c.max_width, c.max_height), (1920, 1080));
        assert!(c.hdr.is_empty());
    }

    #[test]
    fn native_hls_uses_video_element_answers() {
        let mut r = chrome_windows();
        r.has_mse = false;
        r.mse.clear();
        r.can_play.insert(NATIVE_HLS.into(), true);
        let c = DeviceCapabilities::from_probe(&r);
        assert!(c.native_hls);
        assert_eq!(c.hls_video, c.direct_video);
    }

    #[test]
    fn no_hls_without_mse_or_native() {
        let mut r = chrome_windows();
        r.has_mse = false;
        let c = DeviceCapabilities::from_probe(&r);
        assert!(!c.can_play_hls());
    }

    #[test]
    fn resolution_rounds_up() {
        assert_eq!(round_up_resolution(2560, 1440), (3840, 2160));
        assert_eq!(round_up_resolution(1080, 2340), (3840, 2160));
        assert_eq!(round_up_resolution(1280, 720), (1280, 720));
        assert_eq!(round_up_resolution(1366, 768), (1920, 1080));
        assert_eq!(round_up_resolution(0, 0), (3840, 2160));
    }
}
