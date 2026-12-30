//! The formats beside the title: "4K", "Dolby Vision", "Dolby Atmos".
//!
//! They name what's on screen now, not what's in the file: a Dolby Vision film
//! says HDR10 on a TV that shows it that way, and a picture or a sound track the
//! server converts loses its badge. The Info panel has the file's own formats.
//!
//! Words rather than the companies' logos, which are trademarks that need a
//! license.

use dioxus::prelude::*;
use lumara_playback::delivery;
use lumara_playback::{DeviceCapabilities, Rung};

use super::ctl::Ctl;
use super::session::Prepared;
use crate::screens::details::facts::highlights;
use crate::state::use_app;

/// The badges for what's playing, `audio` being the sound track in use.
fn playing(p: &Prepared, audio: Option<u32>, caps: &DeviceCapabilities) -> Vec<String> {
    let mut streams = Vec::new();
    if let Some(mut picture) = p.source.video().cloned()
        && p.plan.rung != Rung::VideoConversion
    {
        picture.range = delivery::range_shown(&p.source, &p.plan, caps);
        streams.push(picture);
    }
    if let Some(sound) = audio.and_then(|i| p.source.stream(i))
        && !delivery::sound(&p.source, sound, &p.plan, None).converted
    {
        streams.push(sound.clone());
    }
    highlights(&streams)
}

/// The row of badges. Those that don't fit beside a long title are left out
/// (see the stylesheet), and Settings can turn them all off.
#[component]
pub fn Formats(prepared: Prepared) -> Element {
    let ctl = use_context::<Ctl>();
    if !use_app().flag("playback.format_badges", true) {
        return rsx! {};
    }
    let badges = playing(&prepared, (ctl.audio)(), &ctl.caps.read());
    if badges.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "lm-player-formats",
            for b in badges { span { key: "{b}", class: "lm-player-format", "{b}" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::playback::{MediaSource, VideoRange};
    use lumara_playback::decision::Reason;
    use lumara_playback::{Plan, StreamTarget};

    /// A 4K HDR10+ film with Atmos sound (1) and plain stereo (2).
    fn film(rung: Rung, reasons: Vec<Reason>) -> Prepared {
        let track = |index: u32, kind: &str, codec: &str, profile: &str, range: &str| {
            serde_json::json!({
                "index": index, "kind": kind, "codec": codec, "language": null,
                "display_title": "", "channels": 6, "width": 3840, "height": 1600,
                "bit_depth": 10, "frame_rate": null, "profile": profile, "range": range,
                "is_default": false, "is_forced": false, "is_external": false,
                "is_text": false, "delivery_url": null
            })
        };
        let source: MediaSource = serde_json::from_value(serde_json::json!({
            "id": "f", "name": "", "container": "mkv", "bitrate": null, "size": null,
            "runtime_ticks": null, "default_audio": 1, "default_subtitle": null,
            "supports_direct_play": true, "supports_direct_stream": true,
            "transcoding_url": null, "transcode_reasons": [],
            "streams": [
                track(0, "Video", "hevc", "Main 10", "Hdr10Plus"),
                track(1, "Audio", "eac3", "Dolby Digital Plus + Dolby Atmos", "Sdr"),
                track(2, "Audio", "aac", "LC", "Sdr"),
            ]
        }))
        .unwrap();
        Prepared {
            item: crate::media::test_item("f", lumara_core::model::ItemKind::Movie),
            source,
            plan: Plan {
                rung,
                target: StreamTarget::File,
                reasons,
            },
            url: String::new(),
            play_session_id: String::new(),
            audio: Some(1),
            subtitle: None,
        }
    }

    #[test]
    fn badges_name_what_arrives() {
        let caps = DeviceCapabilities {
            hdr: vec![VideoRange::Hdr10, VideoRange::Hdr10Plus],
            ..Default::default()
        };
        let as_it_is = film(Rung::DirectPlay, Vec::new());
        assert_eq!(
            playing(&as_it_is, Some(1), &caps),
            ["4K", "HDR10+", "Dolby Atmos"]
        );
        // Another sound track, and a screen without HDR.
        assert_eq!(playing(&as_it_is, Some(2), &caps), ["4K", "HDR10+"]);
        assert_eq!(
            playing(&as_it_is, None, &DeviceCapabilities::default()),
            ["4K"]
        );
        // Converted sound isn't Atmos anymore; a converted picture has no badge.
        let sound = film(Rung::AudioConversion, vec![Reason::AudioCodec]);
        assert_eq!(playing(&sound, Some(1), &caps), ["4K", "HDR10+"]);
        let picture = film(Rung::VideoConversion, vec![Reason::VideoCodec]);
        assert_eq!(playing(&picture, Some(1), &caps), ["Dolby Atmos"]);
    }
}
