//! Text subtitles drawn by Lumara itself.
//!
//! The server delivers every text subtitle (SRT, VTT, and ASS/SSA when
//! Styled subtitles is off) as WebVTT; styled ASS is drawn by `styled.rs`. Drawing cues ourselves instead of using
//! the browser's `<track>` rendering gives the same look on every platform and
//! lets the viewer's size, background, font, color and position settings
//! apply everywhere. [`SubtitlePreview`] shows those settings in Settings.
//!
//! The parser handles the WebVTT subset servers produce: cue timings, cue
//! text across several lines, and inline tags (which are stripped, keeping
//! `<i>` as italics). Cue settings (position, alignment) are ignored for now;
//! cues sit at the bottom centre.

use dioxus::prelude::*;

/// One timed piece of subtitle text.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Start in seconds.
    pub start: f64,
    /// End in seconds.
    pub end: f64,
    /// Lines of text; each line is a list of (text, italic) runs.
    pub lines: Vec<Vec<(String, bool)>>,
}

/// Parses `HH:MM:SS.mmm` or `MM:SS.mmm` (also with `,` as SRT uses).
fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [h, m, s] => (
            h.parse::<f64>().ok()?,
            m.parse::<f64>().ok()?,
            s.parse::<f64>().ok()?,
        ),
        [m, s] => (0.0, m.parse::<f64>().ok()?, s.parse::<f64>().ok()?),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Splits a cue line into runs, keeping italics and dropping other tags.
fn runs(line: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut italic = false;
    let mut text = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            text.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close].trim().to_ascii_lowercase();
        let now_italic = match tag.as_str() {
            "i" => true,
            "/i" => false,
            _ => italic,
        };
        if now_italic != italic {
            if !text.is_empty() {
                out.push((std::mem::take(&mut text), italic));
            }
            italic = now_italic;
        }
        rest = &rest[open + close + 1..];
    }
    text.push_str(rest);
    if !text.is_empty() {
        out.push((text, italic));
    }
    // Entities servers commonly emit.
    out.into_iter()
        .map(|(t, i)| {
            (
                t.replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&nbsp;", "\u{a0}"),
                i,
            )
        })
        .collect()
}

/// Parses a WebVTT (or SRT) document into cues sorted by start time.
pub fn parse_vtt(doc: &str) -> Vec<Cue> {
    let doc = doc
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut cues = Vec::new();
    for block in doc.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let Some((a, b)) = timing.split_once("-->") else {
            continue;
        };
        // Cue settings follow the end time after a space.
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_time(a), parse_time(b)) else {
            continue;
        };
        let text: Vec<Vec<(String, bool)>> = lines
            .filter(|l| !l.trim().is_empty())
            .map(runs)
            .filter(|r| !r.is_empty())
            .collect();
        if !text.is_empty() && end > start {
            cues.push(Cue {
                start,
                end,
                lines: text,
            });
        }
    }
    cues.sort_by(|x, y| x.start.total_cmp(&y.start));
    cues
}

/// Cues showing at `t` seconds (usually zero or one, sometimes two).
pub fn active(cues: &[Cue], t: f64) -> Vec<&Cue> {
    // Cues are sorted by start; everything after `t` can't be showing.
    let upto = cues.partition_point(|c| c.start <= t);
    cues[..upto].iter().filter(|c| c.end > t).collect()
}

/// Subtitle positions (the `playback.subtitle_position` setting) as the
/// share of the picture's height between its bottom edge and the text.
pub const POSITIONS: [(&str, f64); 4] = [
    ("lower", 0.04),
    ("standard", 0.07),
    ("higher", 0.14),
    ("highest", 0.22),
];

/// The bottom offset for a position id (Standard for anything unknown).
pub fn bottom_share(position: &str) -> f64 {
    POSITIONS
        .iter()
        .find(|(id, _)| *id == position)
        .map_or(0.07, |(_, share)| *share)
}

/// Gap kept between the subtitles and the control bar, in pixels.
const BAR_GAP_PX: f64 = 16.0;

/// The subtitles must lift while the controls show: their bottom edge
/// (`share` of a `viewport_h`-pixel picture) is below the top of a
/// `bar_h`-pixel control bar plus a small gap. Higher positions that already
/// clear the bar stay put. Decided here because Chromium 68 (2020 TVs) has no
/// CSS `max()`.
pub fn needs_raise(share: f64, viewport_h: f64, bar_h: f64) -> bool {
    share * viewport_h < bar_h + BAR_GAP_PX
}

/// The page's height in CSS pixels (720 outside a browser, for tests).
fn viewport_height() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.inner_height().ok())
            .and_then(|h| h.as_f64())
            .unwrap_or(720.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        720.0
    }
}

/// How subtitles look, from the viewer's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleStyle {
    /// `small` .. `xlarge`.
    pub size: String,
    /// `shadow`, `box` or `none`.
    pub background: String,
    /// `default`, `serif` or `mono`.
    pub font: String,
    /// `white`, `yellow`, `cyan` or `green`.
    pub color: String,
    /// One of [`POSITIONS`].
    pub position: String,
}

impl SubtitleStyle {
    /// The current settings.
    pub fn from_settings(app: &crate::state::AppState) -> Self {
        Self {
            size: app.choice("playback.subtitle_size", "medium"),
            background: app.choice("playback.subtitle_background", "shadow"),
            font: app.choice("playback.subtitle_font", "default"),
            color: app.choice("playback.subtitle_color", "white"),
            position: app.choice("playback.subtitle_position", "standard"),
        }
    }

    /// The same with what the viewer set apart for HDR pictures, where white
    /// is far brighter than a TV shows it otherwise.
    pub fn over_hdr(mut self, app: &crate::state::AppState) -> Self {
        let own = |id: &str| Some(app.choice(id, "same")).filter(|c| c != "same");
        if let Some(color) = own("playback.subtitle_hdr_color") {
            self.color = color;
        }
        if let Some(background) = own("playback.subtitle_hdr_background") {
            self.background = background;
        }
        self
    }
}

/// The subtitle layer over the video. `raised` says the controls are
/// showing; `bar_h` is their measured height in pixels.
///
/// `second` is another language, smaller: above the first, or at the top of
/// the screen (`second_top`).
#[component]
pub fn SubtitleOverlay(
    cues: ReadSignal<Vec<Cue>>,
    second: ReadSignal<Vec<Cue>>,
    second_top: bool,
    position: ReadSignal<f64>,
    /// Seconds to show them later (negative = earlier).
    delay: ReadSignal<f64>,
    style: SubtitleStyle,
    raised: bool,
    bar_h: f64,
) -> Element {
    let cues = cues.read();
    let at = position() - delay();
    let showing = active(&cues, at);
    let second = second.read();
    let other = active(&second, at);
    let share = bottom_share(&style.position);
    let lift = raised && needs_raise(share, viewport_height(), bar_h.max(128.0));
    rsx! {
        div {
            class: "lm-subs",
            style: "--lm-sub-bottom: {share * 100.0}vh",
            "data-size": "{style.size}",
            "data-bg": "{style.background}",
            "data-font": "{style.font}",
            "data-color": "{style.color}",
            "data-raised": if lift { "true" } else { "false" },
            "aria-live": "off",
            if !second_top && !other.is_empty() {
                div { class: "lm-sub-second", {cue_lines(&other)} }
            }
            {cue_lines(&showing)}
        }
        if second_top && !other.is_empty() {
            div {
                class: "lm-subs lm-subs-top",
                "data-size": "{style.size}",
                "data-bg": "{style.background}",
                "data-font": "{style.font}",
                "data-color": "{style.color}",
                "data-raised": if raised { "true" } else { "false" },
                "aria-live": "off",
                div { class: "lm-sub-second", {cue_lines(&other)} }
            }
        }
    }
}

/// The lines of the cues showing now.
fn cue_lines(cues: &[&Cue]) -> Element {
    rsx! {
        for (i, cue) in cues.iter().enumerate() {
            div { key: "{cue.start}-{i}", class: "lm-sub-cue",
                for (j, line) in cue.lines.iter().enumerate() {
                    div { key: "{j}", class: "lm-sub-line",
                        for (k, (text, italic)) in line.iter().enumerate() {
                            span { key: "{k}", class: if *italic { "lm-sub-i" } else { "" }, "{text}" }
                        }
                    }
                }
            }
        }
    }
}

/// A sample line drawn with the viewer's subtitle settings, under the
/// subtitle rows in Settings > Playback, so changes can be judged without
/// starting a video.
#[component]
pub fn SubtitlePreview(#[props(default)] over_hdr: bool) -> Element {
    let app = crate::state::use_app();
    let mut style = SubtitleStyle::from_settings(&app);
    let mut light = String::new();
    if over_hdr {
        style = style.over_hdr(&app);
        let percent = app.choice("playback.subtitle_hdr_brightness", "100");
        light = format!("filter: brightness({percent}%);");
    }
    let text = crate::i18n::t("settings.playback.subtitle_preview.text");
    rsx! {
        div { class: "lm-sub-preview", role: "img",
            "aria-label": "{crate::i18n::t(\"settings.playback.subtitle_preview\")}: {text}",
            div { class: "lm-subs lm-subs-preview", "aria-hidden": "true", style: "{light}",
                "data-size": "{style.size}",
                "data-bg": "{style.background}",
                "data-font": "{style.font}",
                "data-color": "{style.color}",
                div { class: "lm-sub-cue",
                    div { class: "lm-sub-line", span { "{text}" } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_lifting() {
        assert_eq!(bottom_share("highest"), 0.22);
        assert_eq!(bottom_share("nonsense"), 0.07);
        // Standard (7 % of 720 = 50 px) sits under a 128 px bar: lift it.
        assert!(needs_raise(bottom_share("standard"), 720.0, 128.0));
        // Highest at 1080p (238 px) already clears it: leave it.
        assert!(!needs_raise(bottom_share("highest"), 1080.0, 128.0));
        // Higher on a short phone screen (14 % of 640 = 90 px) still lifts.
        assert!(needs_raise(bottom_share("higher"), 640.0, 128.0));
    }

    const VTT: &str = "WEBVTT\n\nNOTE comment\n\n1\n00:00:02.000 --> 00:00:06.000 align:center\nThis is <i>styled</i> text\nsecond &amp; line\n\n00:01:00.500 --> 00:01:02.000\n<c.yellow>Tag gone</c>\n";

    #[test]
    fn parses_cues_lines_and_italics() {
        let cues = parse_vtt(VTT);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start, 2.0);
        assert_eq!(cues[0].lines.len(), 2);
        assert_eq!(
            cues[0].lines[0],
            vec![
                ("This is ".into(), false),
                ("styled".into(), true),
                (" text".into(), false)
            ]
        );
        assert_eq!(cues[0].lines[1], vec![("second & line".into(), false)]);
        assert_eq!(cues[1].start, 60.5);
        assert_eq!(cues[1].lines[0], vec![("Tag gone".into(), false)]);
    }

    #[test]
    fn parses_srt_style_times_and_crlf() {
        let cues = parse_vtt("1\r\n00:00:01,250 --> 00:00:02,000\r\nHello\r\n\r\n");
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start, 1.25);
    }

    #[test]
    fn active_cues() {
        let cues = parse_vtt(VTT);
        assert!(active(&cues, 1.0).is_empty());
        assert_eq!(active(&cues, 3.0).len(), 1);
        assert!(active(&cues, 6.0).is_empty(), "end time is exclusive");
        assert_eq!(active(&cues, 61.0).len(), 1);
    }

    #[test]
    fn junk_is_ignored() {
        assert!(parse_vtt("WEBVTT\n\nnot a cue\n\n00:00:05 --> nonsense\ntext").is_empty());
    }
}
