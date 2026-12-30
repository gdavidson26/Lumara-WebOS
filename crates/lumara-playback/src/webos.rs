//! What LG TVs play, where the browser's own answers are wrong.
//!
//! LG decodes `<video>` files in its own media pipeline, not in Chromium, so
//! `canPlayType` can't be trusted for everything: it says no to MKV on webOS 5
//! and webOS 26 (asked on a 65UN6950 and an 86UR8000), though LG lists MKV for
//! every version. The rules here only correct what LG documents otherwise:
//!
//! - webOS 5: <https://webostv.developer.lge.com/develop/specifications/video-audio-50>
//! - webOS 26: <https://webostv.developer.lge.com/develop/specifications/video-audio-260>
//!
//! and what Jellyfin's own LG app has learned (`browserDeviceProfile.js`):
//! <https://github.com/jellyfin/jellyfin-web/blob/v12.4/src/scripts/browserDeviceProfile.js>
//!
//! Played on a 65UN6950 (webOS 5) and an 86UR8000 (webOS 26) with short
//! silent clips, December 2026:
//! MPEG-2 (also interlaced), interlaced H.264, HEVC, VP8, VP9 and AV1; AC-3,
//! MP2, MP3, AAC, Opus, Vorbis and PCM sound. FLAC sound kept a film from
//! starting, and DTS played as silence with no error.
//!
//! Left out on purpose: PCM (only 16-bit was tried) and LG's bitrate ceilings
//! (many Blu-ray copies exceed them and are reported to play).
//!
//! The finished profiles are in `tests/golden/webos-*.json`.

use lumara_core::playback::VideoRange;

use crate::caps::{AudioCodec, Container, DeviceCapabilities, VideoCodec, VideoSupport};

/// The first engine whose LG tables list DTS for more than old MKV files
/// (webOS 23). Older sets either lack it or fail without a sound:
/// <https://github.com/jellyfin/jellyfin-webos/issues/262>.
const DTS_FROM_CHROMIUM: u32 = 94;

/// Dolby Digital Plus 7.1 carries a complete 5.1 mix that every decoder can
/// play by itself (ETSI TS 102 366, annex E: the independent substream), so a
/// 7.1 film plays as it is on a TV that only knows 5.1. Holding it to 5.1 had
/// the server repackage whole 4K films, which looked blurry on a 65UN6950.
const EAC3_CHANNELS: u32 = 8;

/// The first engine that shows Dolby Vision from an MKV (webOS 25). Before
/// that only MP4 and TS keep it (Jellyfin's LG app has the same rule).
const DOLBY_MKV_FROM_CHROMIUM: u32 = 120;

/// webOS 5's engine, the 2020 sets.
const WEBOS_5_CHROMIUM: u32 = 68;

/// Converted sound stays at 5.1 even for someone who chose 7.1: Dolby Digital
/// Plus 7.1 inside a stream is reported to hiss on a 2024 set.
const CONVERTED_CHANNELS: u32 = 6;

/// The facts the rules need about an LG TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebOsTv {
    /// Chromium version, which stands for the webOS version (68 = webOS 5,
    /// 132 = webOS 26). `None` when the user-agent hides it: treated as old.
    pub chromium: Option<u32>,
}

/// What the viewer knows better than the rules: their soundbar takes DTS, or
/// converted films play badly in one of the two players. `None` = the rules
/// decide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Overrides {
    /// Send DTS sound as it is.
    pub dts: Option<bool>,
    /// Converted films play in the TV's own player (`true`) or in the page.
    pub device_hls: Option<bool>,
}

impl Overrides {
    /// Applies the viewer's word to what the rules made of the TV.
    pub fn apply(self, caps: &mut DeviceCapabilities) {
        if let Some(on) = self.dts {
            caps.direct_audio.retain(|c| *c != AudioCodec::Dts);
            if on {
                caps.direct_audio.push(AudioCodec::Dts);
            }
        }
        if let Some(on) = self.device_hls {
            caps.device_hls = on;
            // TS is for LG's player. In the page, hls.js would have to repack it.
            caps.prefers_ts = on;
        }
    }
}

/// Applies LG's published support to what the browser answered.
/// `dolby_vision`: the TV says it shows Dolby Vision.
pub(crate) fn correct(caps: &mut DeviceCapabilities, tv: WebOsTv, dolby_vision: bool) {
    if !caps.containers.contains(&Container::Mkv) {
        caps.containers.push(Container::Mkv);
    }
    // TrueHD is in none of LG's lists. A film with only TrueHD gets its sound
    // converted instead of playing silently.
    let dts = tv.chromium.is_some_and(|v| v >= DTS_FROM_CHROMIUM);
    caps.direct_audio
        .retain(|c| *c != AudioCodec::TrueHd && (dts || *c != AudioCodec::Dts));
    // LG lists FLAC for music files only. In a film, MKV or MP4, it stalls the
    // player without an error: on webOS 26 when it's the first track, on
    // webOS 5 when it's the default one. Others are reported silent:
    // <https://github.com/jellyfin/jellyfin-webos/issues/146>.
    caps.music_only = vec![AudioCodec::Flac];
    // Listed for every version, for MKV and TS, though the browser says no.
    // Jellyfin's LG app offers both to every set too.
    if caps.direct(VideoCodec::Mpeg2).is_none() {
        caps.direct_video.push(VideoSupport {
            codec: VideoCodec::Mpeg2,
            max_bit_depth: 8,
        });
    }
    // LG lists AV1 up to 4K60 for its 4K sets of every version. The browser of
    // the 65UN6950 says no, yet it plays there (watched on its screen).
    if caps.max_width >= 3840 && caps.direct(VideoCodec::Av1).is_none() {
        caps.direct_video.push(VideoSupport {
            codec: VideoCodec::Av1,
            max_bit_depth: 10,
        });
    }
    if !caps.direct_audio.contains(&AudioCodec::Mp2) {
        caps.direct_audio.push(AudioCodec::Mp2);
    }
    // When only the sound is converted, the picture arrives untouched but in
    // an HLS stream. Fed to the page through hls.js it looked blurry on a
    // 65UN6950, although every byte of the 4K original was there; LG's own
    // player decodes it like a file.
    caps.device_hls = true;
    // In fMP4, LG's player let the sound drift from the picture on a 65UN6950
    // (John Wick 4, TrueHD converted, picture copied) and stood still for 2.6 s
    // just after starting, both times it was tried. The server's stream was in
    // step: a test film's flashes and beeps were within 0.01 s in both formats.
    // TS paused in two runs of five while the stream was still opened at its
    // beginning and then moved (see `open_at` in lumara-platform's player), so
    // it isn't the whole answer. Litefin sends every LG TS as well:
    // <https://github.com/MoazSalem/litefin/blob/development/src/api/profiles/WebOSProfile.js>
    caps.prefers_ts = true;
    // LG's `mediaOption` can name the place to open at. On a 65UN6950 (webOS 5)
    // that ended the pauses of about 2 s just after a converted film starts. On
    // an 86UR8000 (webOS 26) the same film never opened in TS, and began at its
    // beginning in fMP4, so it's only for the version it was seen working on.
    caps.opens_at_place = tv.chromium == Some(WEBOS_5_CHROMIUM);
    // What LG lists for streams (TS). FLAC and Opus are only what hls.js could
    // feed the page; copied into a stream for LG's player they may stay
    // silent, and silence isn't an error the player could react to.
    caps.hls_audio.retain(|c| {
        matches!(
            c,
            AudioCodec::Aac | AudioCodec::Ac3 | AudioCodec::Eac3 | AudioCodec::Mp3
        )
    });
    caps.converted_channels = Some(CONVERTED_CHANNELS);
    // LG's player lists a file's sound tracks and switches between them while
    // it plays (measured on a 65UN6950, webOS 5, with MKV and MP4). A set that
    // doesn't list them gets a stream instead, see `crate::tracks`.
    caps.switches_audio = true;
    caps.channel_limits = vec![(AudioCodec::Eac3, EAC3_CHANNELS)];
    // Every 4K LG since 2020 shows HDR10 and HLG, but older engines answer no
    // to `dynamic-range: high` (webOS 5 does, on a set whose own settings say
    // it supports HDR).
    if caps.max_width >= 3840 && caps.hdr.is_empty() {
        caps.hdr = vec![VideoRange::Hdr10, VideoRange::Hlg];
    }
    // No LG has HDR10+; they show those films in plain HDR10.
    // https://www.whathifi.com/tv-home-cinema/televisions/lg-on-hdr10-we-dont-believe-in-that-and-i-think-we-wont-ever
    caps.hdr.retain(|r| *r != VideoRange::Hdr10Plus);
    // "webOS seems to be able to play the fallback of Profile 7 and most
    // invalid profiles" (Jellyfin's LG app), with or without Dolby Vision.
    caps.ignores_dolby_layer = true;
    if dolby_vision {
        caps.dolby_vision = vec![Container::Mp4, Container::Ts];
        if tv.chromium.is_some_and(|v| v >= DOLBY_MKV_FROM_CHROMIUM) {
            caps.dolby_vision.push(Container::Mkv);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_webos_5_is_told_where_to_open_a_stream() {
        let opens = |chromium| {
            let mut caps = DeviceCapabilities::from_probe(&webos_5());
            correct(&mut caps, WebOsTv { chromium }, false);
            caps.opens_at_place
        };
        assert!(opens(Some(68)));
        assert!(
            ![Some(79), Some(94), Some(120), Some(132), None]
                .into_iter()
                .any(opens)
        );
    }

    #[test]
    fn the_viewers_word_wins() {
        let mut caps = DeviceCapabilities::from_probe(&webos_5());
        assert!(!caps.direct_audio.contains(&AudioCodec::Dts) && caps.device_hls);
        let before = caps.clone();
        Overrides::default().apply(&mut caps);
        assert_eq!(caps, before);
        let on = Overrides {
            dts: Some(true),
            device_hls: Some(false),
        };
        on.apply(&mut caps);
        on.apply(&mut caps);
        let dts = |c: &DeviceCapabilities| {
            c.direct_audio
                .iter()
                .filter(|a| **a == AudioCodec::Dts)
                .count()
        };
        assert_eq!(dts(&caps), 1);
        assert!(!caps.device_hls);
        let off = Overrides {
            dts: Some(false),
            ..Default::default()
        };
        off.apply(&mut caps);
        assert_eq!(dts(&caps), 0);
        assert!(!caps.device_hls, "left as it was");
    }

    #[test]
    fn converted_video_in_ts_leaves_out_what_ts_cannot_carry() {
        let caps = DeviceCapabilities::from_probe(&webos_5());
        let prefs = PlaybackPrefs {
            ts_segments: Some(true),
            ..Default::default()
        };
        let p = build_profile(&caps, &prefs, SubtitleRenderers::default());
        let video = &p.transcoding_profiles[0];
        assert_eq!(video.container, "ts");
        assert!(video.video_codec.contains("hevc"));
        for codec in ["av1", "opus", "flac"] {
            assert!(!video.video_codec.contains(codec) && !video.audio_codec.contains(codec));
        }
    }

    #[test]
    fn lgs_player_gets_ts_unless_told_otherwise() {
        let first = |caps: &DeviceCapabilities, ts: Option<bool>| {
            let prefs = PlaybackPrefs {
                ts_segments: ts,
                ..Default::default()
            };
            let p = build_profile(caps, &prefs, SubtitleRenderers::default());
            p.transcoding_profiles[0].container.clone()
        };
        let mut caps = DeviceCapabilities::from_probe(&webos_5());
        assert_eq!(first(&caps, None), "ts", "sound drifts in fMP4 there");
        assert_eq!(first(&caps, Some(false)), "mp4");
        // Lumara's own player on the page is better off with MP4.
        let page = Overrides {
            device_hls: Some(false),
            ..Default::default()
        };
        page.apply(&mut caps);
        assert_eq!(first(&caps, None), "mp4");
        assert_eq!(first(&caps, Some(true)), "ts");
    }

    #[test]
    fn an_av1_picture_still_has_a_way_through() {
        // TS can't carry AV1. Without a second offer, a film whose sound needs
        // converting would have its picture converted along with it.
        let mut caps = DeviceCapabilities::from_probe(&webos_5());
        if !caps.hls_video.iter().any(|v| v.codec == VideoCodec::Av1) {
            caps.hls_video.push(VideoSupport {
                codec: VideoCodec::Av1,
                max_bit_depth: 10,
            });
        }
        let p = build_profile(
            &caps,
            &PlaybackPrefs::default(),
            SubtitleRenderers::default(),
        );
        let second = &p.transcoding_profiles[1];
        assert_eq!(
            (second.container.as_str(), second.video_codec.as_str()),
            ("mp4", "av1")
        );
    }
    use lumara_core::playback::{MediaSource, StreamKind};

    use crate::caps::ProbeReport;
    use crate::profile::{PlaybackPrefs, SubtitleRenderers, build_profile};

    /// The answers of the 2020 65UN6950 (webOS 5.6.2), read on the TV.
    fn webos_5() -> ProbeReport {
        let mut r = ProbeReport {
            screen_width: 3840,
            screen_height: 2160,
            webos: Some(WebOsTv { chromium: Some(68) }),
            ..Default::default()
        };
        for q in crate::probe_queries() {
            let yes = ["avc1", "hvc1", "vp09", "mp4a", "ac-3", "ec-3", "flac"]
                .iter()
                .any(|c| q.mime.contains(c))
                || ["video/mp4", "video/mp2t", "audio/mpeg"].contains(&q.mime.as_str());
            r.can_play.insert(q.mime, yes);
        }
        // It has MSE. Its answers there weren't written down: assumed the same.
        r.has_mse = true;
        r.mse = r.can_play.clone();
        r
    }

    #[test]
    fn mkv_plays_although_the_browser_says_no() {
        let caps = DeviceCapabilities::from_probe(&webos_5());
        assert!(caps.containers.contains(&Container::Mkv));
        assert!(
            caps.direct(VideoCodec::Hevc)
                .is_some_and(|v| v.max_bit_depth == 10)
        );
        assert_eq!((caps.max_width, caps.max_height), (3840, 2160));
        assert_eq!(caps.hdr, [VideoRange::Hdr10, VideoRange::Hlg]);
        assert!(caps.device_hls && caps.switches_audio);

        let prefs = PlaybackPrefs::default();
        let subs = SubtitleRenderers {
            ass: true,
            pgs: true,
        };
        let profile = build_profile(&caps, &prefs, subs);
        let mkv = profile
            .direct_play_profiles
            .iter()
            .find(|p| p.container == "mkv")
            .unwrap();
        for codec in ["h264", "hevc", "vp9", "av1", "mpeg2video"] {
            assert!(mkv.video_codec.split(',').any(|c| c == codec), "{codec}");
        }
        assert!(mkv.audio_codec.contains("eac3") && !mkv.audio_codec.contains("flac"));
        assert!(!mkv.audio_codec.contains("dts") && !mkv.audio_codec.contains("truehd"));
        // Every sound codec has exactly one channel limit.
        let most = |profile: &lumara_core::playback::DeviceProfile, codec: &str| {
            let rules: Vec<String> = profile
                .codec_profiles
                .iter()
                .filter(|p| p.kind == "VideoAudio" && p.codec.split(',').any(|c| c == codec))
                .map(|p| p.conditions[0].value.clone())
                .collect();
            assert_eq!(rules.len(), 1, "{codec}");
            rules[0].clone()
        };
        assert_eq!(most(&profile, "eac3"), "8");
        assert_eq!(most(&profile, "aac"), "6");
        // Someone who asked for stereo gets stereo.
        let stereo = PlaybackPrefs {
            max_audio_channels: Some(2),
            ..prefs
        };
        assert_eq!(most(&build_profile(&caps, &stereo, subs), "eac3"), "2");
    }

    #[test]
    fn dts_needs_a_newer_tv_that_says_yes() {
        let mut caps = DeviceCapabilities {
            direct_audio: vec![AudioCodec::Aac, AudioCodec::Dts, AudioCodec::TrueHd],
            ..Default::default()
        };
        correct(
            &mut caps,
            WebOsTv {
                chromium: Some(132),
            },
            false,
        );
        use AudioCodec::{Aac, Dts, Mp2};
        assert_eq!(caps.direct_audio, [Aac, Dts, Mp2]);
        correct(&mut caps, WebOsTv { chromium: Some(87) }, false);
        assert_eq!(caps.direct_audio, [Aac, Mp2]);
        // Nothing is invented for a TV that never said it has DTS.
        correct(
            &mut caps,
            WebOsTv {
                chromium: Some(132),
            },
            false,
        );
        assert_eq!(caps.direct_audio, [Aac, Mp2]);
    }

    #[test]
    fn a_full_hd_set_is_not_given_hdr() {
        let mut caps = DeviceCapabilities {
            max_width: 1920,
            max_height: 1080,
            ..Default::default()
        };
        correct(&mut caps, WebOsTv { chromium: None }, false);
        assert!(caps.hdr.is_empty());
        assert!(caps.direct(VideoCodec::Av1).is_none(), "4K sets only");
    }

    /// What an 86UR8000 (webOS 26) answered on 2026-12-27.
    fn webos_26() -> ProbeReport {
        let mut r = ProbeReport {
            screen_width: 3840,
            screen_height: 2160,
            hdr_display: true,
            has_mse: true,
            webos: Some(WebOsTv {
                chromium: Some(132),
            }),
            ..Default::default()
        };
        for q in crate::probe_queries() {
            let no = ["dvh1", "dtsc", "mlpa", "alac", "matroska"];
            let yes = !no.iter().any(|c| q.mime.contains(c));
            // Whole containers and Vorbis are for files, not for streams.
            let stream =
                q.mime == "audio/mpeg" || (q.mime.contains("codecs") && !q.mime.contains("vorbis"));
            r.mse.insert(q.mime.clone(), yes && stream);
            r.can_play.insert(q.mime, yes);
        }
        r
    }

    /// A made-up LG set of a given year that answers yes to Dolby Vision, DTS
    /// and AV1. The sets tested so far have none of them: from LG's tables.
    fn dolby_vision_set(chromium: u32) -> ProbeReport {
        let mut r = webos_5();
        r.webos = Some(WebOsTv {
            chromium: Some(chromium),
        });
        for (mime, yes) in r.can_play.iter_mut() {
            *yes |= ["dvh1", "dtsc", "av01"].iter().any(|c| mime.contains(c));
        }
        r.mse = r.can_play.clone();
        r
    }

    fn profile(r: &ProbeReport) -> lumara_core::playback::DeviceProfile {
        let subs = SubtitleRenderers {
            ass: true,
            pgs: true,
        };
        let caps = DeviceCapabilities::from_probe(r);
        build_profile(&caps, &PlaybackPrefs::default(), subs)
    }

    /// Compares a profile with the checked file. After an intended change,
    /// run with `LUMARA_BLESS=1` to rewrite the files, then read the diff.
    fn golden(name: &str, report: &ProbeReport) {
        let path = format!("{}/tests/golden/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let now = serde_json::to_value(profile(report)).unwrap();
        if std::env::var_os("LUMARA_BLESS").is_some() {
            let text = serde_json::to_string_pretty(&now).unwrap();
            std::fs::write(&path, text + "\n").unwrap();
        }
        let checked = std::fs::read_to_string(&path).unwrap();
        let checked: serde_json::Value = serde_json::from_str(&checked).unwrap();
        assert_eq!(now, checked, "{name} changed");
    }

    #[test]
    fn every_generation_sends_its_checked_profile() {
        golden("webos-5-65un6950", &webos_5());
        golden("webos-26-86ur8000", &webos_26());
        // webOS 5, 6 and 22; 23 and 24 (DTS); 25 and 26 (Dolby Vision in MKV).
        for (name, engines) in [
            ("webos-5-to-22-dolby-vision", &[68, 79, 87][..]),
            ("webos-23-to-24-dolby-vision", &[94, 108]),
            ("webos-25-to-26-dolby-vision", &[120, 132]),
        ] {
            for &chromium in engines {
                golden(name, &dolby_vision_set(chromium));
            }
        }
    }

    /// The HEVC range rule, and the containers Dolby Vision is kept out of.
    fn hevc_rules(r: &ProbeReport) -> (Vec<String>, Option<String>) {
        let p = profile(r);
        let rules = |scoped: bool| {
            p.codec_profiles
                .iter()
                .find(move |c| c.codec == "hevc" && c.container.is_some() == scoped)
        };
        let ranges = rules(false)
            .and_then(|c| c.conditions.iter().find(|c| c.property == "VideoRangeType"))
            .map(|c| c.value.split('|').map(String::from).collect())
            .unwrap_or_default();
        (ranges, rules(true).and_then(|c| c.container.clone()))
    }

    #[test]
    fn blu_ray_dolby_vision_plays_its_hdr10_picture() {
        for r in [webos_5(), dolby_vision_set(108)] {
            let (ranges, _) = hevc_rules(&r);
            for two_layers in ["DOVIWithEL", "DOVIWithELHDR10Plus", "DOVIInvalid"] {
                assert!(ranges.iter().any(|x| x == two_layers), "{two_layers}");
            }
        }
        // Only HEVC, and only where it's known to work.
        let desktop = DeviceCapabilities::from_probe(&crate::caps::tests::chrome_windows());
        assert!(!desktop.ignores_dolby_layer);
    }

    /// A file with these sound tracks, numbered from 1; `video` empty: music.
    fn film(container: &str, video: &str, audio: &[&str]) -> MediaSource {
        let tracks: Vec<_> = audio.iter().map(|codec| (*codec, "eng", false)).collect();
        let mut film = crate::tracks::tests::film(container, &tracks);
        if !video.is_empty() {
            let mut picture = film.streams[0].clone();
            (picture.index, picture.kind) = (0, StreamKind::Video);
            picture.codec = video.into();
            film.streams.insert(0, picture);
        }
        film
    }

    #[test]
    fn a_film_with_flac_first_never_plays_as_a_file() {
        let caps = DeviceCapabilities::from_probe(&webos_26());
        let plays = |f: &MediaSource, track| crate::direct_play_holds(f, &caps, Some(track));
        assert!(!plays(&film("mkv", "h264", &["flac"]), 1));
        // Not even for its other track: LG's player never gets that far.
        assert!(!plays(&film("mkv", "h264", &["flac", "aac"]), 2));
        let mut second = film("mkv", "h264", &["aac", "flac"]);
        assert!(plays(&second, 1) && !plays(&second, 2));
        // Chosen while the film runs: from the server, not LG's list.
        let listed = [true, false].map(|enabled| crate::tracks::ListedTrack {
            enabled,
            ..Default::default()
        });
        assert_eq!(
            crate::tracks::audio_switch(&second, &caps, Some(2), &listed),
            crate::tracks::AudioSwitch::NeedsStream
        );
        // Music still plays as it is.
        assert!(plays(&film("flac", "", &["flac"]), 1));
        // Marked as the default it stops the film too (seen on webOS 5, which
        // goes by the mark; webOS 26 goes by the order).
        second.streams[2].is_default = true;
        assert!(!plays(&second, 1));
    }

    #[test]
    fn dvds_and_tv_recordings_play_as_files() {
        for caps in [webos_5(), webos_26()].map(|r| DeviceCapabilities::from_probe(&r)) {
            for (container, sound) in [("mkv", "ac3"), ("ts", "mp2"), ("mkv", "mp2")] {
                let f = film(container, "mpeg2video", &[sound]);
                assert!(crate::direct_play_holds(&f, &caps, Some(1)), "{sound}");
            }
        }
        // Browsers don't play it, and aren't offered it.
        let desktop = DeviceCapabilities::from_probe(&crate::caps::tests::chrome_windows());
        assert!(desktop.direct(VideoCodec::Mpeg2).is_none());
        assert!(!desktop.direct_audio.contains(&AudioCodec::Mp2));
    }

    #[test]
    fn dolby_vision_alone_needs_a_set_that_shows_it() {
        let has = |r: &ProbeReport| hevc_rules(r).0.iter().any(|x| x == "DOVI");
        assert!(!has(&webos_5()));
        assert_eq!(hevc_rules(&webos_5()).1, None);
        // Up to webOS 24 an MKV loses it: repackaged, never converted.
        assert!(has(&dolby_vision_set(108)));
        assert_eq!(hevc_rules(&dolby_vision_set(108)).1.as_deref(), Some("mkv"));
        assert!(has(&dolby_vision_set(120)));
        assert_eq!(hevc_rules(&dolby_vision_set(120)).1, None);
    }

    #[test]
    fn converted_sound_is_what_lg_lists_and_at_most_5_1() {
        let caps = DeviceCapabilities::from_probe(&dolby_vision_set(132));
        assert_eq!(
            caps.hls_audio,
            [
                AudioCodec::Aac,
                AudioCodec::Eac3,
                AudioCodec::Ac3,
                AudioCodec::Mp3
            ]
        );
        let most = |chosen| {
            let prefs = PlaybackPrefs {
                max_audio_channels: chosen,
                ..Default::default()
            };
            let p = build_profile(&caps, &prefs, SubtitleRenderers::default());
            p.transcoding_profiles[0].max_audio_channels.clone()
        };
        assert_eq!(most(None).as_deref(), Some("6"));
        assert_eq!(most(Some(8)).as_deref(), Some("6"));
        assert_eq!(most(Some(2)).as_deref(), Some("2"));
    }
}
