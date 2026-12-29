//! Styled ASS/SSA subtitles in the player.
//!
//! The layout itself is `lumara_playback::ass`; this file fetches the
//! original subtitle file and the fonts attached to the video, keeps a
//! frame clock while subtitles show, and draws the boxes the layout returns.
//!
//! Why a clock of its own: plain subtitles change a few times a minute, so
//! the player's `timeupdate` position (about 4 updates a second) is enough.
//! Styled subtitles fade and move, so this overlay reads the video's time
//! every [`FRAME`] and re-renders only when what's on screen changes.

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::playback::{MediaSource, MediaStream};
use lumara_core::server::MediaServer;
use lumara_platform::fonts::{self, LoadedFont};
use lumara_platform::player::Video;
use lumara_playback::ass::{
    Frame, Placed, Track, Viewport, picture_rect, picture_rect_fill, read_font, safe_family,
};

use super::session;

/// How often the overlay checks the video's time: about 30 times a second,
/// smooth enough for fades and moves without redrawing every display frame.
const FRAME: Duration = Duration::from_millis(33);

/// The player area is re-measured every this many frames (half a second),
/// for window resizes and full-screen changes.
const MEASURE_EVERY: u32 = 15;

/// A subtitle Lumara can draw with its own styling.
pub fn is_styled(stream: &MediaStream) -> bool {
    stream.is_text && matches!(stream.codec.as_str(), "ass" | "ssa")
}

/// Downloads a styled subtitle in its original format and reads it. None if
/// the download fails or the file has nothing to show, so the caller can
/// fall back to plain text.
pub async fn load_track(server: &dyn MediaServer, relative: &str, codec: &str) -> Option<Track> {
    let text = server
        .subtitle_text(&session::with_format(relative, codec))
        .await
        .ok()?;
    let track = Track::parse(&text);
    (!track.is_empty()).then_some(track)
}

/// Downloads the fonts attached to `source` that `wanted` (from
/// `Script::font_names`) asks for, and registers them with the page.
/// Each font goes into `out` as soon as it's added, so the player can remove
/// them all when it closes even if loading is cut short.
pub async fn load_fonts(
    server: &dyn MediaServer,
    item_id: &str,
    source: &MediaSource,
    wanted: &[String],
    mut out: Signal<Vec<LoadedFont>>,
) {
    for a in source.attachments.iter().filter(|a| a.is_font()) {
        let relative = a
            .delivery_url
            .clone()
            .unwrap_or_else(|| format!("/Videos/{item_id}/{}/Attachments/{}", source.id, a.index));
        let Ok(file) = fonts::fetch(&server.absolute_url(&relative)).await else {
            continue;
        };
        let Some(info) = read_font(&|at, len| file.read(at, len)) else {
            continue;
        };
        // Only the names the script uses: fonts carry their full name in up
        // to twenty languages, and each registration may copy the file.
        for name in info.wanted_names(wanted) {
            // Registered under the same cleaned name the layout's CSS uses.
            let family = safe_family(name);
            if family.is_empty() {
                continue;
            }
            if let Some(f) = file.register(&family, info.weight, info.italic) {
                out.write().push(f);
            }
        }
    }
}

/// The styled subtitle layer over the video.
#[component]
pub fn StyledOverlay(
    track: ReadSignal<Option<Rc<Track>>>,
    video: ReadSignal<Option<Video>>,
    /// Seconds to show them later (negative = earlier).
    delay: ReadSignal<f64>,
    /// The video's own size, to place subtitles on the picture rather than
    /// the letterbox bars (0 when unknown).
    video_w: f64,
    video_h: f64,
    /// The picture fills the screen (the player's Fill setting).
    fill: ReadSignal<bool>,
    raised: bool,
) -> Element {
    let mut el = use_signal(|| None::<Rc<MountedData>>);
    let mut area = use_signal(|| (0.0f64, 0.0f64));
    let mut frame = use_signal(Frame::default);

    use_future(move || async move {
        let mut last: Option<(f64, (f64, f64), bool, *const Track)> = None;
        let mut tick = 0u32;
        loop {
            if tick.is_multiple_of(MEASURE_EVERY)
                && let Some(m) = el.peek().clone()
                && let Ok(r) = m.get_client_rect().await
            {
                let size = (r.size.width, r.size.height);
                if *area.peek() != size {
                    area.set(size);
                }
            }
            tick = tick.wrapping_add(1);
            crate::time::sleep(FRAME).await;

            let Some(tr) = track.peek().clone() else {
                if !frame.peek().boxes.is_empty() {
                    frame.set(Frame::default());
                }
                last = None;
                continue;
            };
            let t = video.peek().as_ref().map_or(0.0, |v| v.position()) - *delay.peek();
            let size = *area.peek();
            // Paused, same size, same track: nothing can have changed.
            let filled = *fill.peek();
            let key = (t, size, filled, Rc::as_ptr(&tr));
            if last == Some(key) {
                continue;
            }
            last = Some(key);
            let rect = if filled {
                picture_rect_fill
            } else {
                picture_rect
            };
            let (_, _, w, h) = rect(size.0, size.1, video_w, video_h);
            let view = Viewport {
                width: w,
                height: h,
                video_height: (video_h > 0.0).then_some(video_h),
            };
            let next = tr.frame(t, &view);
            if *frame.peek() != next {
                frame.set(next);
            }
        }
    });

    let (left, top, width, height) = {
        let (w, h) = area();
        let rect = if fill() {
            picture_rect_fill
        } else {
            picture_rect
        };
        rect(w, h, video_w, video_h)
    };
    rsx! {
        div {
            class: "lm-ass-area",
            "aria-live": "off",
            onmounted: move |e| el.set(Some(e.data())),
            div {
                class: "lm-ass",
                "data-raised": if raised { "true" } else { "false" },
                style: "left:{left}px;top:{top}px;width:{width}px;height:{height}px",
                for placed in frame.read().boxes.iter() {
                    StyledBox { key: "{placed.key}", placed: placed.clone() }
                }
            }
        }
    }
}

/// One positioned box from the layout.
#[component]
fn StyledBox(placed: Placed) -> Element {
    let body = rsx! {
        div {
            class: "lm-ass-box",
            "data-bottom": if placed.bottom { "true" } else { "false" },
            style: "{placed.style}",
            for item in placed.items.iter() {
                div { key: "{item.key}", class: "lm-ass-item", style: "{item.style}",
                    for (j, line) in item.lines.iter().enumerate() {
                        div { key: "{j}", class: "lm-ass-line",
                            if line.is_empty() { "\u{a0}" }
                            for (k, span) in line.iter().enumerate() {
                                span { key: "{k}", style: "{span.style}", "{span.text}" }
                            }
                        }
                    }
                }
            }
        }
    };
    match &placed.clip {
        Some(clip) => rsx! { div { class: "lm-ass-clip", style: "{clip}", {body} } },
        None => body,
    }
}
