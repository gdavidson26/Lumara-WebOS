//! What becomes of each track on its way from the file to the screen: left
//! alone or converted, to what, and at which bitrate. For the player's info.
//!
//! No single answer from the server has all of it, so this puts together:
//!
//! - the file's own bitrate per track, right for whatever is left alone;
//! - `AudioBitrate` in the stream's address, which is what the server hands to
//!   its encoder;
//! - the server's report on the conversion ([`Conversion`]), the only place
//!   that says what a track is converted *to*. Its bitrate is the most the
//!   whole stream may use, and says nothing about a picture that's copied
//!   (4.4 Mbps for a 0.4 Mbps one, measured on Jellyfin 12.4).

use lumara_core::playback::{Conversion, MediaSource, MediaStream, VideoRange};

use crate::caps::{Container, DeviceCapabilities};
use crate::decision::{Plan, Rung, StreamTarget};

/// How one track reaches the device.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Delivery {
    /// The server re-encodes it.
    pub converted: bool,
    /// The codec it's converted to, once the server has said.
    pub codec: Option<String>,
    /// Speakers it's converted for.
    pub channels: Option<u32>,
    /// Picture size it's converted to.
    pub size: Option<(u32, u32)>,
    /// Bits per second.
    pub bitrate: Option<u64>,
    /// `bitrate` is the most it may use, not what it uses.
    pub at_most: bool,
}

/// Bitrates below this are a server's way of saying it doesn't know.
const KNOWN_FROM: u64 = 1_000;

fn known(bitrate: Option<u64>) -> Option<u64> {
    bitrate.filter(|b| *b >= KNOWN_FROM)
}

/// A track that's left alone. Files made from a larger one often keep the old
/// track figures (13.1 Mbps of picture in a 7.9 Mbps film, seen on a real
/// server). A track can't be more than its file, so then the file's own bitrate
/// is the most it can be.
fn untouched(track: Option<u64>, source: &MediaSource) -> Delivery {
    let track = known(track);
    let file = known(source.bitrate);
    let impossible = matches!((track, file), (Some(t), Some(f)) if t > f);
    Delivery {
        bitrate: if impossible { file } else { track },
        at_most: impossible,
        ..Default::default()
    }
}

/// The picture, `None` when the source has none.
pub fn picture(source: &MediaSource, plan: &Plan, report: Option<&Conversion>) -> Option<Delivery> {
    let video = source.video()?;
    let report = report.filter(|_| plan.rung != Rung::DirectPlay);
    let converted = report.map_or(plan.rung == Rung::VideoConversion, |r| !r.video_copied);
    if !converted {
        return Some(untouched(video.bitrate, source));
    }
    let sound = address_number(plan, "audiobitrate").unwrap_or(0);
    Some(Delivery {
        converted: true,
        codec: report.and_then(|r| r.video_codec.clone()),
        channels: None,
        size: report.and_then(|r| Some((r.width?, r.height?))),
        bitrate: known(
            report
                .and_then(|r| r.bitrate)
                .map(|b| b.saturating_sub(sound)),
        ),
        at_most: true,
    })
}

/// The sound track `audio`.
pub fn sound(
    source: &MediaSource,
    audio: &MediaStream,
    plan: &Plan,
    report: Option<&Conversion>,
) -> Delivery {
    let report = report.filter(|_| plan.rung != Rung::DirectPlay);
    let converted = match report {
        Some(r) => !r.audio_copied,
        // Not heard from the server yet: the reasons it gave for converting.
        None => plan.rung != Rung::DirectPlay && plan.reasons.iter().any(|r| r.is_audio()),
    };
    if !converted {
        return untouched(audio.bitrate, source);
    }
    Delivery {
        converted: true,
        codec: report.and_then(|r| r.audio_codec.clone()),
        channels: report.and_then(|r| r.audio_channels),
        size: None,
        bitrate: known(address_number(plan, "audiobitrate")),
        at_most: false,
    }
}

/// The dynamic range the screen shows, as far as the device tells: a film in
/// Dolby Vision is an HDR10 one on a TV without it, and on an SDR screen neither
/// is worth a badge.
///
/// HDR10+ keeps its name where the device may show it: on any HDR screen in a
/// browser, which can't tell, but not on an LG (see `crate::webos`).
pub fn range_shown(source: &MediaSource, plan: &Plan, caps: &DeviceCapabilities) -> VideoRange {
    let Some(video) = source
        .video()
        .filter(|_| plan.rung != Rung::VideoConversion)
    else {
        return VideoRange::Sdr;
    };
    let mut range = video.range;
    if matches!(range, VideoRange::DolbyVision | VideoRange::DolbyVisionOnly) {
        let file = video.dolby.unwrap_or_default();
        let as_dolby = |c: &Container| match plan.rung {
            Rung::DirectPlay => source
                .container
                .split(',')
                .any(|name| c.server_names().split(',').any(|n| n == name.trim())),
            // Repackaged for streaming, in one of these two.
            _ if caps.prefers_ts => *c == Container::Ts,
            _ => *c == Container::Mp4,
        };
        if !file.two_layers && caps.dolby_vision.iter().any(as_dolby) {
            return range;
        }
        range = file.without;
    }
    match range {
        _ if caps.hdr.is_empty() => VideoRange::Sdr,
        VideoRange::Hdr10Plus if !caps.hdr.contains(&range) => VideoRange::Hdr10,
        _ => range,
    }
}

/// A number from the converted stream's address, by its lower-case name.
fn address_number(plan: &Plan, name: &str) -> Option<u64> {
    let (StreamTarget::Hls(url) | StreamTarget::Progressive(url)) = &plan.target else {
        return None;
    };
    url.split(['?', '&'])
        .filter_map(|part| part.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, value)| value.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::Reason;

    fn film() -> MediaSource {
        let track = |index: u32, kind: &str, codec: &str, bitrate: u64| {
            serde_json::json!({
                "index": index, "kind": kind, "codec": codec, "language": null,
                "display_title": "", "channels": null, "width": 3840, "height": 1600,
                "bit_depth": null, "frame_rate": null, "profile": null, "range": "Sdr",
                "is_default": false, "is_forced": false, "is_external": false,
                "is_text": false, "delivery_url": null, "bitrate": bitrate
            })
        };
        serde_json::from_value(serde_json::json!({
            "id": "f", "name": "", "container": "mkv", "bitrate": 65_000_000, "size": null,
            "runtime_ticks": null, "default_audio": 1, "default_subtitle": null,
            "supports_direct_play": false, "supports_direct_stream": true,
            "transcoding_url": null, "transcode_reasons": [],
            "streams": [track(0, "Video", "hevc", 60_000_000), track(1, "Audio", "truehd", 4_500_000)]
        }))
        .unwrap()
    }

    fn plan(rung: Rung, reasons: Vec<Reason>) -> Plan {
        Plan {
            rung,
            target: StreamTarget::Hls(
                "/videos/f/master.m3u8?VideoCodec=h264,hevc&VideoBitrate=199360000&AudioBitrate=640000".into(),
            ),
            reasons,
        }
    }

    // As Jellyfin 12.4 reported them for a real conversion.
    fn report(video_copied: bool) -> Conversion {
        Conversion {
            video_copied,
            audio_copied: false,
            video_codec: Some(if video_copied { "hevc" } else { "h264" }.into()),
            audio_codec: Some("aac".into()),
            bitrate: Some(4_390_000),
            audio_channels: Some(6),
            width: Some(1280),
            height: Some(720),
        }
    }

    #[test]
    fn an_original_file_has_its_own_bitrates() {
        let f = film();
        let p = Plan {
            rung: Rung::DirectPlay,
            target: StreamTarget::File,
            reasons: vec![],
        };
        // A report left over from the stream before this one is no use.
        let old = report(false);
        let v = picture(&f, &p, Some(&old)).unwrap();
        assert_eq!((v.converted, v.bitrate), (false, Some(60_000_000)));
        let a = sound(&f, &f.streams[1], &p, Some(&old));
        assert_eq!((a.converted, a.bitrate), (false, Some(4_500_000)));
    }

    #[test]
    fn only_the_sound_converted() {
        let f = film();
        let p = plan(Rung::AudioConversion, vec![Reason::AudioCodec]);
        let v = picture(&f, &p, Some(&report(true))).unwrap();
        assert_eq!(
            (v.converted, v.bitrate, v.at_most),
            (false, Some(60_000_000), false)
        );
        let a = sound(&f, &f.streams[1], &p, Some(&report(true)));
        assert!(a.converted);
        assert_eq!(a.codec.as_deref(), Some("aac"));
        assert_eq!((a.channels, a.bitrate), (Some(6), Some(640_000)));
        // Before the server has reported, it's converted all the same.
        let a = sound(&f, &f.streams[1], &p, None);
        assert_eq!((a.converted, a.codec), (true, None));
        assert_eq!(a.bitrate, Some(640_000));
    }

    #[test]
    fn a_converted_picture_is_told_apart_from_its_sound() {
        let f = film();
        let p = plan(Rung::VideoConversion, vec![Reason::VideoCodec]);
        let v = picture(&f, &p, Some(&report(false))).unwrap();
        assert_eq!(v.codec.as_deref(), Some("h264"));
        assert_eq!(v.size, Some((1280, 720)));
        assert_eq!((v.bitrate, v.at_most), (Some(3_750_000), true));
        assert!(picture(&f, &p, None).unwrap().converted);
        assert!(!sound(&f, &f.streams[1], &p, None).converted);
    }

    #[test]
    fn nought_is_not_a_bitrate() {
        let mut f = film();
        f.streams[1].bitrate = Some(0);
        let p = plan(Rung::DirectStream, vec![]);
        assert_eq!(sound(&f, &f.streams[1], &p, None).bitrate, None);
    }

    #[test]
    fn a_track_is_never_more_than_its_file() {
        // The figures a real server gave for a smaller copy of a film.
        let mut f = film();
        (f.bitrate, f.streams[0].bitrate) = (Some(7_900_000), Some(13_100_000));
        let p = plan(Rung::AudioConversion, vec![Reason::AudioCodec]);
        let v = picture(&f, &p, Some(&report(true))).unwrap();
        assert_eq!((v.bitrate, v.at_most), (Some(7_900_000), true));
        // Without a figure for the file there's nothing to compare it with.
        f.bitrate = None;
        let v = picture(&f, &p, None).unwrap();
        assert_eq!((v.bitrate, v.at_most), (Some(13_100_000), false));
    }

    #[test]
    fn the_range_is_what_the_screen_shows() {
        use lumara_core::playback::DolbyVisionFile;
        let dolby = |without, two_layers| {
            let mut f = film();
            let v = &mut f.streams[0];
            v.range = VideoRange::DolbyVision;
            v.dolby = Some(DolbyVisionFile {
                without,
                two_layers,
            });
            f
        };
        let as_it_is = Plan {
            rung: Rung::DirectPlay,
            target: StreamTarget::File,
            reasons: Vec::new(),
        };
        let streamed = |rung| Plan {
            rung,
            ..as_it_is.clone()
        };
        let hdr = DeviceCapabilities {
            hdr: vec![VideoRange::Hdr10, VideoRange::Hdr10Plus, VideoRange::Hlg],
            ..Default::default()
        };
        let lg = DeviceCapabilities {
            hdr: vec![VideoRange::Hdr10, VideoRange::Hlg],
            ..Default::default()
        };
        let in_mp4 = DeviceCapabilities {
            dolby_vision: vec![Container::Mp4, Container::Ts],
            ..hdr.clone()
        };
        let in_mkv = DeviceCapabilities {
            dolby_vision: vec![Container::Mkv, Container::Mp4],
            ..hdr.clone()
        };
        let film_in = dolby(VideoRange::Hdr10Plus, false);
        // The file is an MKV.
        let cases = [
            (&as_it_is, &in_mkv, VideoRange::DolbyVision),
            (&as_it_is, &in_mp4, VideoRange::Hdr10Plus),
            (&as_it_is, &hdr, VideoRange::Hdr10Plus),
            (&as_it_is, &lg, VideoRange::Hdr10),
            (&as_it_is, &DeviceCapabilities::default(), VideoRange::Sdr),
            (
                &streamed(Rung::AudioConversion),
                &in_mp4,
                VideoRange::DolbyVision,
            ),
            (&streamed(Rung::VideoConversion), &in_mkv, VideoRange::Sdr),
        ];
        for (n, (plan, caps, want)) in cases.into_iter().enumerate() {
            assert_eq!(range_shown(&film_in, plan, caps), want, "case {n}");
        }
        // The second layer of a Blu-ray copy isn't used.
        let disc = dolby(VideoRange::Hdr10, true);
        assert_eq!(range_shown(&disc, &as_it_is, &in_mkv), VideoRange::Hdr10);
    }
}
