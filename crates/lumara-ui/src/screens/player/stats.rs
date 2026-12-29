//! Live playback numbers: what the player is doing right now, for finding out
//! why a film stutters or looks soft. They sit in the Info panel, and stay in
//! the corner of the picture when asked to. Also what the server converts, and
//! the bitrates.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::playback::Conversion;
use lumara_platform::player::PlayerStats;
use lumara_playback::Rung;
use lumara_playback::delivery::{self, Delivery};

use super::controls::range_label;
use super::ctl::Ctl;
use super::rung_key;
use super::session::Prepared;
use crate::i18n::{decimal, t};
use crate::screens::details::facts::{audio_codec_name, audio_name, video_codec_name};
use crate::session::use_connection;

/// How often the numbers are read. Once a second is plenty to follow, and
/// costs a slow TV nothing.
const EVERY: Duration = Duration::from_secs(1);

/// How often the server is asked what it's converting, in rounds of [`EVERY`]:
/// at first, while it hasn't said, and once it has.
const ASK_AGAIN: (u32, u32) = (2, 10);

/// "62.3 Mbps", "640 kbps".
pub fn bitrate_label(bits: u64) -> String {
    if bits >= 1_000_000 {
        format!("{} Mbps", decimal(bits as f64 / 1_000_000.0, 0, 1))
    } else {
        format!("{} kbps", decimal(bits as f64 / 1_000.0, 0, 0))
    }
}

/// What becomes of a track: "Original · 62.3 Mbps", "Converted to AAC 5.1 ·
/// 640 kbps", "Converted to H.264 1920×800 · up to 12 Mbps".
fn delivery_line(d: &Delivery, codec_name: impl Fn(&str) -> String) -> String {
    let mut what = match &d.codec {
        _ if !d.converted => t("player.original").to_string(),
        None => t("player.converted").to_string(),
        Some(codec) => {
            let mut to = codec_name(codec);
            if let Some((w, h)) = d.size {
                to.push_str(&format!(" {w}×{h}"));
            }
            t("player.converted_to").replace("{to}", &to)
        }
    };
    if let Some(b) = d.bitrate {
        let rate = bitrate_label(b);
        what.push_str(" · ");
        what.push_str(&if d.at_most {
            t("player.up_to").replace("{rate}", &rate)
        } else {
            rate
        });
    }
    what
}

/// What the server says it's converting, asked again now and then while this
/// is on screen. `None` until it has answered, and for an original file.
fn use_conversion() -> Option<Conversion> {
    let ctl = use_context::<Ctl>();
    let conn = use_connection();
    // Along with the stream it's about: a new sound track is a new stream, and
    // the last answer says nothing about it.
    let mut said = use_signal(|| None::<(String, Conversion)>);
    let converting = move || match ctl.prepared.peek().as_ref() {
        Some(Ok(p)) if p.plan.rung != Rung::DirectPlay => Some(p.play_session_id.clone()),
        _ => None,
    };
    use_future(move || async move {
        let mut asked: Option<String> = None;
        let mut rounds = 0;
        loop {
            let id = converting();
            let known = said.peek().as_ref().map(|s| s.0.clone()) == id;
            let due = rounds >= if known { ASK_AGAIN.1 } else { ASK_AGAIN.0 };
            if let Some(id) = id.filter(|id| due || asked.as_ref() != Some(id))
                && let Some(server) = conn.server()
            {
                rounds = 0;
                asked = Some(id.clone());
                if let Ok(Some(c)) = server.conversion().await
                    && converting().as_ref() == Some(&id)
                {
                    let answer = Some((id, c));
                    if *said.peek() != answer {
                        said.set(answer);
                    }
                }
            }
            rounds += 1;
            crate::time::sleep(EVERY).await;
        }
    });
    let now = (ctl.prepared)()
        .and_then(Result::ok)
        .map(|p| p.play_session_id)?;
    said().filter(|(id, _)| *id == now).map(|(_, c)| c)
}

/// The picture and the sound: what the file has, and under it whether that's
/// what arrives, or what it's converted to, with the bitrate. `brief` names
/// only the formats.
#[component]
pub fn Tracks(prepared: Prepared, brief: bool) -> Element {
    let ctl = use_context::<Ctl>();
    let report = use_conversion();
    let p = &prepared;
    let picture = p.source.video().map(|v| {
        let mut name = video_codec_name(&v.codec);
        if !brief {
            if let (Some(w), Some(h)) = (v.width, v.height) {
                name.push_str(&format!(" · {w}×{h}"));
            }
            if let Some(b) = v.bit_depth {
                name.push_str(&format!(" · {b}-bit"));
            }
            name.push_str(&format!(" · {}", range_label(v.range)));
        }
        name
    });
    let sound = (ctl.audio)()
        .and_then(|i| p.source.stream(i))
        .map(|a| {
            (
                audio_name(a),
                delivery::sound(&p.source, a, &p.plan, report.as_ref()),
            )
        })
        .filter(|(name, _)| !name.is_empty());
    rsx! {
        if let Some(name) = picture && let Some(d) = delivery::picture(&p.source, &p.plan, report.as_ref()) {
            TrackRow { label: t("player.fact_video").to_string(), name, converted: d.converted, line: delivery_line(&d, video_codec_name) }
        }
        if let Some((name, d)) = sound {
            TrackRow { label: t("player.fact_audio").to_string(), name, converted: d.converted, line: delivery_line(&d, |c| audio_codec_name(c, d.channels)) }
        }
    }
}

#[component]
fn TrackRow(label: String, name: String, converted: bool, line: String) -> Element {
    rsx! {
        div { class: "lm-info-row",
            dt { "{label}" }
            dd { "{name}"
                span { class: "lm-info-how", "data-converted": if converted { "true" } else { "false" }, "{line}" }
            }
        }
    }
}

/// The rows to show, leaving out what this device doesn't tell.
fn rows(s: &PlayerStats) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some((w, h)) = s.picture {
        out.push(("player.stats.picture", format!("{w}×{h}")));
    }
    out.push((
        "player.stats.ahead",
        t("player.stats.seconds").replace("{n}", &decimal(s.ahead.max(0.0), 0, 0)),
    ));
    if let Some((dropped, total)) = s.frames {
        out.push((
            "player.stats.dropped",
            t("player.stats.of")
                .replace("{n}", &dropped.to_string())
                .replace("{total}", &total.to_string()),
        ));
    }
    if let Some(b) = s.connection.filter(|b| *b > 0.0) {
        out.push((
            "player.stats.connection",
            format!("{} Mbps", decimal(b / 1_000_000.0, 0, 1)),
        ));
    }
    out
}

/// The numbers as a list, read again every second while it's on screen.
#[component]
pub fn LiveStats() -> Element {
    let ctl = use_context::<Ctl>();
    let read = move || ctl.video.peek().as_ref().map(|v| v.stats());
    let mut now = use_signal(read);
    use_future(move || async move {
        loop {
            crate::time::sleep(EVERY).await;
            now.set(read());
        }
    });
    let Some(s) = now() else {
        return rsx! {};
    };
    rsx! {
        for (key, value) in rows(&s) {
            div { key: "{key}", class: "lm-info-row", dt { "{t(key)}" } dd { "{value}" } }
        }
    }
}

/// The same in the corner of the picture. Nothing in it can be selected, and
/// screen readers skip it: numbers changing every second would never stop.
#[component]
pub fn StatsCorner(prepared: Prepared) -> Element {
    let method = t(rung_key(prepared.plan.rung));
    rsx! {
        dl { class: "lm-player-stats", "aria-hidden": "true",
            div { class: "lm-info-row", dt { "{t(\"player.fact_delivery\")}" } dd { "{method}" } }
            Tracks { prepared, brief: true }
            LiveStats {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_converted_and_how_fast_it_comes() {
        assert_eq!(bitrate_label(62_340_000), "62.3 Mbps");
        assert_eq!(bitrate_label(640_000), "640 kbps");
        let line = |d: Delivery| delivery_line(&d, |c| audio_codec_name(c, d.channels));
        let kept = Delivery {
            bitrate: Some(4_500_000),
            ..Default::default()
        };
        assert_eq!(line(kept), "Original · 4.5 Mbps");
        let sound = Delivery {
            converted: true,
            codec: Some("aac".into()),
            channels: Some(6),
            bitrate: Some(640_000),
            ..Default::default()
        };
        assert_eq!(line(sound), "Converted to AAC 5.1 · 640 kbps");
        let unknown = Delivery {
            converted: true,
            ..Default::default()
        };
        assert_eq!(line(unknown), "Converted");
        let picture = Delivery {
            converted: true,
            codec: Some("h264".into()),
            size: Some((1920, 800)),
            bitrate: Some(12_000_000),
            at_most: true,
            ..Default::default()
        };
        assert_eq!(
            delivery_line(&picture, video_codec_name),
            "Converted to H.264 1920×800 · up to 12 Mbps"
        );
    }

    #[test]
    fn only_what_the_device_tells_is_listed() {
        let some = PlayerStats {
            ahead: 12.6,
            ..Default::default()
        };
        let keys: Vec<_> = rows(&some).iter().map(|r| r.0).collect();
        assert_eq!(keys, ["player.stats.ahead"]);
        let all = PlayerStats {
            ahead: -1.0,
            frames: Some((3, 1200)),
            picture: Some((3840, 1600)),
            connection: Some(25_500_000.0),
        };
        let rows = rows(&all);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].1, "3840×1600");
        assert!(rows[1].1.starts_with('0'), "never less than nothing");
        assert!(rows[2].1.contains('3') && rows[2].1.contains("1200"));
        assert_eq!(rows[3].1, "25.5 Mbps");
    }
}
