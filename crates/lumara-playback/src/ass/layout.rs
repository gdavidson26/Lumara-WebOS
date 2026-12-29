//! Turning the events showing at one moment into positioned boxes.
//!
//! The output is plain data with inline CSS for the DOM overlay: the browser
//! does text shaping, right-to-left text, line wrapping and font fallback,
//! and this module decides where each box goes and how it's styled.
//!
//! Coordinates in a script are in `PlayResX × PlayResY` units. They're scaled
//! to the picture's on-screen rectangle (not the whole player, which may be
//! letterboxed), so the overlay must be sized with [`picture_rect`].
//!
//! Choices that differ from libass, kept simple on purpose:
//!
//! - Dialogue without `\pos` that shares an alignment and margins is stacked
//!   by the DOM (earliest nearest the edge), instead of libass's collision
//!   search. It's the same result for the usual two-speaker case.
//! - Rotation and horizontal scale apply to the whole event, from its first
//!   run. Mid-line changes are rare.
//! - Outlines are rings of `text-shadow` (Chromium 68 has no `paint-order`
//!   for a stroke behind the fill).

use super::script::{Event, Script};
use super::tags::{self, Fade, Look, Parsed};

/// CSS font size per ASS font size unit. ASS sizes are the font's full cell
/// height (VSFilter passes them to GDI as a positive `lfHeight`, and libass
/// copies that), while CSS sizes are the em square. For Arial the cell is
/// 1.117 em ((1854 + 434) / 2048 units), so text drawn at the raw size would
/// be about 12% too big. Fonts differ a little; Arial's ratio is the common
/// case.
const EM_PER_SIZE: f64 = 0.895;

/// Line height in em, matching the cell height above.
const LINE_HEIGHT: f64 = 1.117;

/// Where the subtitles are drawn, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// Width of the picture on screen.
    pub width: f64,
    /// Height of the picture on screen.
    pub height: f64,
    /// The video's own height in pixels, for scripts whose outlines aren't
    /// scaled with the picture (`ScaledBorderAndShadow: no`). None = assume
    /// it matches the script.
    pub video_height: Option<f64>,
}

/// The picture's rectangle inside a player of `width × height` when the video
/// is `video_w × video_h` and scaled to fit (CSS `object-fit: contain`):
/// `(left, top, width, height)`.
pub fn picture_rect(width: f64, height: f64, video_w: f64, video_h: f64) -> (f64, f64, f64, f64) {
    if width <= 0.0 || height <= 0.0 || video_w <= 0.0 || video_h <= 0.0 {
        return (0.0, 0.0, width.max(0.0), height.max(0.0));
    }
    let aspect = video_w / video_h;
    if width / height > aspect {
        let w = height * aspect;
        ((width - w) / 2.0, 0.0, w, height)
    } else {
        let h = width / aspect;
        (0.0, (height - h) / 2.0, width, h)
    }
}

/// Like [`picture_rect`], for a video scaled to cover the player (CSS
/// `object-fit: cover`, the player's Fill setting): the rectangle is as big as
/// it needs to be to cover the player, so it can start before the player's
/// edge (negative `left` or `top`).
pub fn picture_rect_fill(
    width: f64,
    height: f64,
    video_w: f64,
    video_h: f64,
) -> (f64, f64, f64, f64) {
    if width <= 0.0 || height <= 0.0 || video_w <= 0.0 || video_h <= 0.0 {
        return (0.0, 0.0, width.max(0.0), height.max(0.0));
    }
    let aspect = video_w / video_h;
    if width / height > aspect {
        let h = width / aspect;
        (0.0, (height - h) / 2.0, width, h)
    } else {
        let w = height * aspect;
        ((width - w) / 2.0, 0.0, w, height)
    }
}

/// A subtitle track ready to draw: the script plus every event's tags,
/// parsed once when the file loads rather than on every frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    script: Script,
    parsed: Vec<Parsed>,
}

/// Everything to draw at one moment.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    /// Boxes, lowest layer first.
    pub boxes: Vec<Placed>,
}

/// One positioned box: a single positioned event or a stack of dialogue.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Stable key for the DOM.
    pub key: String,
    /// Inline CSS for the box.
    pub style: String,
    /// Inline CSS for a full-picture wrapper that clips the box (`\clip`).
    pub clip: Option<String>,
    /// Bottom dialogue, which the player lifts above its controls.
    pub bottom: bool,
    /// The events in it, in drawing order (top to bottom).
    pub items: Vec<Item>,
}

/// One event's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Stable key for the DOM.
    pub key: String,
    /// Inline CSS (opacity, rotation, scaling).
    pub style: String,
    /// Lines; an empty line is a blank line.
    pub lines: Vec<Vec<Span>>,
}

/// A run of text with its inline CSS.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    /// Text.
    pub text: String,
    /// Inline CSS.
    pub style: String,
}

impl Track {
    /// Reads a subtitle file.
    pub fn parse(doc: &str) -> Self {
        let script = Script::parse(doc);
        let parsed = script
            .events
            .iter()
            .map(|e| tags::parse(&e.text, script.style_of(e), &script))
            .collect();
        Self { script, parsed }
    }

    /// The parsed script.
    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Nothing to show (an empty or unreadable file).
    pub fn is_empty(&self) -> bool {
        self.script.events.is_empty()
    }

    /// What to draw at `t` seconds.
    pub fn frame(&self, t: f64, view: &Viewport) -> Frame {
        let s = &self.script;
        let sx = view.width / s.play_res_x;
        let sy = view.height / s.play_res_y;
        // Outline and shadow sizes: with ScaledBorderAndShadow they're in
        // script pixels, otherwise in the video's own pixels.
        let border_scale = if s.scaled_border {
            sy
        } else {
            view.height
                / view
                    .video_height
                    .filter(|h| *h > 0.0)
                    .unwrap_or(s.play_res_y)
        };
        let ctx = Ctx {
            sx,
            sy,
            border_scale,
            width: view.width,
            height: view.height,
        };

        // Indices of events showing now (events are sorted by start).
        let upto = s.events.partition_point(|e| e.start <= t);
        let mut showing: Vec<usize> = (0..upto)
            .filter(|&i| s.events[i].end > t && !self.parsed[i].is_empty())
            .collect();
        showing.sort_by_key(|&i| (s.events[i].layer, i));

        let mut boxes: Vec<Placed> = Vec::new();
        // Stacks of unpositioned dialogue: (group key, box index).
        let mut stacks: Vec<(StackKey, usize)> = Vec::new();
        for i in showing {
            let e = &s.events[i];
            let p = &self.parsed[i];
            let style = s.style_of(e);
            let align = p.align.unwrap_or(style.align);
            let margins = (
                e.margin_l.unwrap_or(style.margin_l),
                e.margin_r.unwrap_or(style.margin_r),
                e.margin_v.unwrap_or(style.margin_v),
            );
            let ms = (t - e.start) * 1000.0;
            let dur = (e.end - e.start) * 1000.0;
            let opacity = p.fade.map_or(1.0, |f| fade_opacity(f, ms, dur));
            let wrap = p.wrap_style.unwrap_or(s.wrap_style) != 2;
            let look = p
                .first_look()
                .cloned()
                .unwrap_or_else(|| Look::from_style(style));
            let lines = spans(p, &ctx);
            let anchor = p.moves.map(|m| move_point(m, ms, dur)).or(p.pos);
            let clip = p.clip.map(|c| clip_css(c, &ctx));

            match anchor {
                Some(pos) => {
                    let item = Item {
                        key: format!("e{}", e.order),
                        style: item_css(opacity, None, &look),
                        lines,
                    };
                    boxes.push(Placed {
                        key: format!("p{}", e.order),
                        style: positioned_css(pos, p.org, align, margins, &look, wrap, e, &ctx),
                        clip,
                        bottom: false,
                        items: vec![item],
                    });
                }
                None => {
                    let key = StackKey {
                        layer: e.layer,
                        align,
                        margins: (
                            margins.0.to_bits(),
                            margins.1.to_bits(),
                            margins.2.to_bits(),
                        ),
                        // A clipped event can't share a clip with others.
                        own: clip.as_ref().map(|_| e.order),
                    };
                    let item = Item {
                        key: format!("e{}", e.order),
                        style: item_css(opacity, Some(align), &look),
                        lines,
                    };
                    match stacks.iter().find(|(k, _)| *k == key) {
                        Some(&(_, at)) => {
                            // Bottom stacks grow upwards: newest on top.
                            if align <= 3 {
                                boxes[at].items.insert(0, item);
                            } else {
                                boxes[at].items.push(item);
                            }
                        }
                        None => {
                            stacks.push((key, boxes.len()));
                            boxes.push(Placed {
                                key: format!("s{}", e.order),
                                style: stack_css(align, margins, e.layer, wrap, &ctx),
                                clip,
                                bottom: align <= 3,
                                items: vec![item],
                            });
                        }
                    }
                }
            }
        }
        Frame { boxes }
    }
}

/// Scale factors for one frame.
struct Ctx {
    sx: f64,
    sy: f64,
    border_scale: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StackKey {
    layer: i32,
    align: u8,
    margins: (u64, u64, u64),
    own: Option<usize>,
}

/// A number for CSS: two decimals at most, no trailing zeros.
fn n(v: f64) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// Opacity from `\fad`/`\fade` at `ms` into an event lasting `dur` ms.
pub(crate) fn fade_opacity(f: Fade, ms: f64, dur: f64) -> f64 {
    match f {
        Fade::Simple(fin, fout) => {
            let mut o: f64 = 1.0;
            if fin > 0.0 && ms < fin {
                o = o.min(ms / fin);
            }
            if fout > 0.0 && ms > dur - fout {
                o = o.min((dur - ms) / fout);
            }
            o.clamp(0.0, 1.0)
        }
        Fade::Complex([a1, a2, a3], [t1, t2, t3, t4]) => {
            let lerp = |a: f64, b: f64, from: f64, to: f64| {
                if to <= from {
                    b
                } else {
                    a + (b - a) * ((ms - from) / (to - from)).clamp(0.0, 1.0)
                }
            };
            let alpha = if ms < t1 {
                a1
            } else if ms < t2 {
                lerp(a1, a2, t1, t2)
            } else if ms < t3 {
                a2
            } else if ms < t4 {
                lerp(a2, a3, t3, t4)
            } else {
                a3
            };
            (1.0 - alpha / 255.0).clamp(0.0, 1.0)
        }
    }
}

/// Where a `\move` is at `ms` into an event lasting `dur` ms.
pub(crate) fn move_point(m: tags::Move, ms: f64, dur: f64) -> (f64, f64) {
    let (t1, t2) = m.between.unwrap_or((0.0, dur));
    let k = if t2 <= t1 {
        if ms >= t2 { 1.0 } else { 0.0 }
    } else {
        ((ms - t1) / (t2 - t1)).clamp(0.0, 1.0)
    };
    (
        m.from.0 + (m.to.0 - m.from.0) * k,
        m.from.1 + (m.to.1 - m.from.1) * k,
    )
}

/// Horizontal and vertical alignment percentages for keypad alignment:
/// how far into the box its anchor point sits.
fn anchor_pct(align: u8) -> (u8, u8) {
    let h = match align % 3 {
        1 => 0,
        2 => 50,
        _ => 100,
    };
    let v = match align {
        1..=3 => 100,
        4..=6 => 50,
        _ => 0,
    };
    (h, v)
}

/// Moves a box so its anchor point lands on the position (nothing for top
/// left, which is already there).
fn shift(ph: u8, pv: u8) -> String {
    if ph == 0 && pv == 0 {
        String::new()
    } else {
        format!(" translate(-{ph}%,-{pv}%)")
    }
}

fn text_align(align: u8) -> &'static str {
    match align % 3 {
        1 => "left",
        2 => "center",
        _ => "right",
    }
}

/// Whole-event scale and rotation, as CSS transform functions.
fn turn_and_stretch(look: &Look) -> String {
    let mut t = String::new();
    if look.rotation.abs() > 0.01 {
        // ASS angles are counter-clockwise; CSS rotates clockwise.
        t.push_str(&format!(" rotate({}deg)", n(-look.rotation)));
    }
    // Vertical scale is in the font size; this adds the width/height ratio.
    if look.scale_y > 0.0 && (look.scale_x - look.scale_y).abs() > 0.01 {
        t.push_str(&format!(" scale({},1)", n(look.scale_x / look.scale_y)));
    }
    t
}

#[allow(clippy::too_many_arguments)]
fn positioned_css(
    pos: (f64, f64),
    org: Option<(f64, f64)>,
    align: u8,
    margins: (f64, f64, f64),
    look: &Look,
    wrap: bool,
    e: &Event,
    c: &Ctx,
) -> String {
    let (ax, ay) = (pos.0 * c.sx, pos.1 * c.sy);
    let (ph, pv) = anchor_pct(align);
    let turn = turn_and_stretch(look);
    // Rotate around \org when given, otherwise around the anchor point.
    let transform = match org {
        Some((ox, oy)) if !turn.is_empty() => {
            let (ox, oy) = (ox * c.sx, oy * c.sy);
            format!(
                "translate({}px,{}px){turn} translate({}px,{}px){}",
                n(ox),
                n(oy),
                n(ax - ox),
                n(ay - oy),
                shift(ph, pv)
            )
        }
        _ => format!("translate({}px,{}px){turn}{}", n(ax), n(ay), shift(ph, pv)),
    };
    let max_w = (c.width - (margins.0 + margins.1) * c.sx).max(c.width * 0.2);
    format!(
        "left:0;top:0;z-index:{};transform-origin:0 0;transform:{transform};text-align:{};white-space:{};max-width:{}px",
        e.layer,
        text_align(align),
        if wrap { "pre-wrap" } else { "pre" },
        n(max_w)
    )
}

fn stack_css(align: u8, margins: (f64, f64, f64), layer: i32, wrap: bool, c: &Ctx) -> String {
    let left = margins.0 * c.sx;
    let width = (c.width - (margins.0 + margins.1) * c.sx).max(c.width * 0.2);
    let vertical = match align {
        1..=3 => format!("bottom:{}px", n(margins.2 * c.sy)),
        4..=6 => "top:50%;transform:translateY(-50%)".to_string(),
        _ => format!("top:{}px", n(margins.2 * c.sy)),
    };
    format!(
        "left:{}px;width:{}px;{vertical};z-index:{layer};text-align:{};white-space:{}",
        n(left),
        n(width),
        text_align(align),
        if wrap { "pre-wrap" } else { "pre" },
    )
}

fn item_css(opacity: f64, stacked_align: Option<u8>, look: &Look) -> String {
    let mut css = format!("line-height:{LINE_HEIGHT}");
    if opacity < 0.999 {
        css.push_str(&format!(";opacity:{}", n(opacity)));
    }
    // Positioned boxes carry their own transform; stacked ones turn here.
    if let Some(align) = stacked_align {
        let turn = turn_and_stretch(look);
        if !turn.is_empty() {
            let (ph, pv) = anchor_pct(align);
            css.push_str(&format!(
                ";transform-origin:{ph}% {pv}%;transform:{}",
                turn.trim()
            ));
        }
    }
    css
}

fn clip_css(clip: tags::Clip, c: &Ctx) -> String {
    let (x1, y1, x2, y2) = clip.rect;
    let (l, t, r, b) = (x1 * c.sx, y1 * c.sy, x2 * c.sx, y2 * c.sy);
    if clip.inverse {
        // A frame-sized polygon with the rectangle cut out (even-odd fill).
        let (w, h) = (n(c.width), n(c.height));
        format!(
            "clip-path:polygon(evenodd,0 0,{w}px 0,{w}px {h}px,0 {h}px,0 0,{l}px {t}px,{r}px {t}px,{r}px {b}px,{l}px {b}px,{l}px {t}px)",
            l = n(l),
            t = n(t),
            r = n(r),
            b = n(b)
        )
    } else {
        format!(
            "clip-path:inset({}px {}px {}px {}px)",
            n(t),
            n(c.width - r),
            n(c.height - b),
            n(l)
        )
    }
}

/// Font family for CSS. Names come from the subtitle file, so anything that
/// could end the declaration or start another (`;`, quotes, brackets,
/// backslashes, `url(`) is dropped: a hostile file must not be able to add
/// CSS such as a background image that phones home.
fn family(font: &str) -> String {
    let safe = safe_family(font);
    if safe.is_empty() {
        "Arial,sans-serif".into()
    } else {
        format!("'{safe}',Arial,sans-serif")
    }
}

/// A font name with only the characters [`family`] keeps. Attached fonts are
/// registered under this form so the CSS name and the registered name match.
pub fn safe_family(font: &str) -> String {
    let safe: String = font
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '&' | '+'))
        .collect();
    safe.trim().to_string()
}

/// `text-shadow` points on a circle of radius `r` around `(dx, dy)`.
fn ring(out: &mut Vec<String>, r: f64, dx: f64, dy: f64, blur: f64, colour: &str) {
    if r <= 0.05 {
        out.push(format!("{}px {}px {}px {colour}", n(dx), n(dy), n(blur)));
        return;
    }
    // Enough points that the outline looks round at that width, without
    // painting dozens of copies of the text on a TV.
    let count = match r {
        r if r <= 1.0 => 8,
        r if r <= 3.0 => 12,
        _ => 16,
    };
    for i in 0..count {
        let a = f64::from(i) * std::f64::consts::TAU / f64::from(count);
        out.push(format!(
            "{}px {}px {}px {colour}",
            n(dx + r * a.cos()),
            n(dy + r * a.sin()),
            n(blur)
        ));
    }
    if r > 3.0 {
        // Fill the gaps between points on thick outlines.
        ring(out, r / 2.0, dx, dy, blur, colour);
    }
}

fn span_css(look: &Look, c: &Ctx) -> String {
    let size = look.size * c.sy * EM_PER_SIZE * look.scale_y / 100.0;
    let mut css = format!(
        "font-family:{};font-size:{}px;font-weight:{};color:{}",
        family(&look.font),
        n(size),
        look.weight,
        look.primary.css(1.0)
    );
    if look.italic {
        css.push_str(";font-style:italic");
    }
    match (look.underline, look.strike) {
        (true, true) => css.push_str(";text-decoration:underline line-through"),
        (true, false) => css.push_str(";text-decoration:underline"),
        (false, true) => css.push_str(";text-decoration:line-through"),
        _ => {}
    }
    if look.spacing.abs() > 0.01 {
        css.push_str(&format!(";letter-spacing:{}px", n(look.spacing * c.sx)));
    }
    let border = look.border * c.border_scale;
    let shadow = look.shadow * c.border_scale;
    let blur = look.blur * c.border_scale;
    if look.opaque_box {
        // BorderStyle 3: a box in the outline colour, padded by the outline.
        css.push_str(&format!(
            ";background-color:{};padding:0 {}px;-webkit-box-decoration-break:clone;box-decoration-break:clone",
            look.outline_colour.css(1.0),
            n(border)
        ));
        if shadow > 0.0 && !look.back.is_clear() {
            css.push_str(&format!(
                ";box-shadow:{}px {}px 0 {}",
                n(shadow),
                n(shadow),
                look.back.css(1.0)
            ));
        }
        return css;
    }
    let mut shadows = Vec::new();
    if border > 0.0 && !look.outline_colour.is_clear() {
        ring(
            &mut shadows,
            border,
            0.0,
            0.0,
            blur,
            &look.outline_colour.css(1.0),
        );
    } else if blur > 0.0 && border <= 0.0 {
        // \blur with no outline softens the text itself.
        shadows.push(format!("0 0 {}px {}", n(blur), look.primary.css(1.0)));
    }
    if shadow > 0.0 && !look.back.is_clear() {
        // libass's shadow is the outlined text moved by the distance.
        let r = if border > 1.0 { border } else { 0.0 };
        ring(&mut shadows, r, shadow, shadow, blur, &look.back.css(1.0));
    }
    if !shadows.is_empty() {
        css.push_str(";text-shadow:");
        css.push_str(&shadows.join(","));
    }
    css
}

fn spans(p: &Parsed, c: &Ctx) -> Vec<Vec<Span>> {
    p.lines
        .iter()
        .map(|line| {
            line.iter()
                .filter(|r| !r.text.is_empty())
                .map(|r| Span {
                    text: r.text.clone(),
                    style: span_css(&r.look, c),
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV\nStyle: Default,Arial,40,&H00FFFFFF,&H00000000,&H80000000,0,0,1,2,0,2,20,20,10\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

    fn track(events: &str) -> Track {
        Track::parse(&format!("{HEAD}{events}"))
    }

    /// The picture is twice the script size, so every script pixel is 2px.
    const VIEW: Viewport = Viewport {
        width: 1280.0,
        height: 720.0,
        video_height: None,
    };

    #[test]
    fn picture_rect_letterboxes() {
        // 2.39:1 film in a 16:9 player: bars top and bottom.
        let (l, t, w, h) = picture_rect(1920.0, 1080.0, 1920.0, 804.0);
        assert_eq!((l, w), (0.0, 1920.0));
        assert!((h - 804.0).abs() < 0.01 && (t - 138.0).abs() < 0.01);
        // 4:3 in 16:9: bars left and right.
        assert_eq!(
            picture_rect(1600.0, 900.0, 640.0, 480.0),
            (200.0, 0.0, 1200.0, 900.0)
        );
        assert_eq!(picture_rect(0.0, 0.0, 640.0, 480.0), (0.0, 0.0, 0.0, 0.0));
        // Filling instead: a 2:1 film in a 16:9 player overflows left and right.
        assert_eq!(
            picture_rect_fill(1600.0, 900.0, 2000.0, 1000.0),
            (-100.0, 0.0, 1800.0, 900.0)
        );
    }

    #[test]
    fn bottom_dialogue_stacks_newest_on_top() {
        let t = track(
            "Dialogue: 0,0:00:01.00,0:00:05.00,Default,,0,0,0,,First\nDialogue: 0,0:00:02.00,0:00:04.00,Default,,0,0,0,,Second\n",
        );
        let f = t.frame(3.0, &VIEW);
        assert_eq!(f.boxes.len(), 1, "same alignment and margins share a stack");
        let b = &f.boxes[0];
        assert!(b.bottom);
        assert_eq!(
            b.style,
            "left:40px;width:1200px;bottom:20px;z-index:0;text-align:center;white-space:pre-wrap"
        );
        let texts: Vec<&str> = b
            .items
            .iter()
            .map(|i| i.lines[0][0].text.as_str())
            .collect();
        assert_eq!(texts, vec!["Second", "First"]);
    }

    #[test]
    fn span_style_scales_font_and_outline() {
        let t = track("Dialogue: 0,0:00:01.00,0:00:05.00,Default,,0,0,0,,Hi\n");
        let f = t.frame(1.5, &VIEW);
        let css = &f.boxes[0].items[0].lines[0][0].style;
        // 40 script px × 2 × 0.895 = 71.6px.
        assert!(css.starts_with("font-family:'Arial',Arial,sans-serif;font-size:71.6px;font-weight:400;color:rgb(255,255,255)"), "{css}");
        // Outline 2 script px → 4px ring of 16 points (plus the inner ring).
        assert!(
            css.contains(";text-shadow:4px 0px 0px rgb(0,0,0),"),
            "{css}"
        );
        assert!(
            !css.contains("rgba(0,0,0,0.502)"),
            "no shadow when Shadow is 0"
        );
    }

    #[test]
    fn positioned_sign_with_rotation_and_fade() {
        let t = track(
            "Dialogue: 2,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\an7\\pos(100,50)\\frz30\\fad(500,0)}Sign\n",
        );
        let f = t.frame(0.25, &VIEW);
        let b = &f.boxes[0];
        assert!(!b.bottom);
        assert_eq!(
            b.style,
            "left:0;top:0;z-index:2;transform-origin:0 0;transform:translate(200px,100px) rotate(-30deg);text-align:left;white-space:pre-wrap;max-width:1200px"
        );
        assert_eq!(b.items[0].style, "line-height:1.117;opacity:0.5");
    }

    #[test]
    fn move_and_complex_fade_over_time() {
        let t = track(
            "Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\move(0,0,100,0,0,1000)}x\n",
        );
        let at = |s: f64| t.frame(s, &VIEW).boxes[0].style.clone();
        assert!(at(0.0).contains("translate(0px,0px)"));
        assert!(at(0.5).contains("translate(100px,0px)"), "{}", at(0.5));
        assert!(at(1.5).contains("translate(200px,0px)"), "stays at the end");

        let f = Fade::Complex([255.0, 0.0, 255.0], [0.0, 1000.0, 2000.0, 3000.0]);
        assert_eq!(fade_opacity(f, 500.0, 3000.0), 0.5);
        assert_eq!(fade_opacity(f, 1500.0, 3000.0), 1.0);
        assert_eq!(fade_opacity(f, 2500.0, 3000.0), 0.5);
        assert_eq!(fade_opacity(Fade::Simple(0.0, 1000.0), 2500.0, 3000.0), 0.5);
    }

    #[test]
    fn rotation_around_org() {
        let t = track(
            "Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\an5\\pos(320,180)\\org(0,0)\\frz90}x\n",
        );
        let css = &t.frame(1.0, &VIEW).boxes[0].style;
        assert!(
            css.contains("transform:translate(0px,0px) rotate(-90deg) translate(640px,360px) translate(-50%,-50%)"),
            "{css}"
        );
    }

    #[test]
    fn clips_and_layers() {
        let t = track(
            "Dialogue: 1,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\clip(10,10,110,60)}a\nDialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\iclip(0,0,320,360)}b\n",
        );
        let f = t.frame(1.0, &VIEW);
        assert_eq!(f.boxes.len(), 2);
        // Lower layer first.
        assert_eq!(f.boxes[0].items[0].lines[0][0].text, "b");
        assert!(
            f.boxes[0]
                .clip
                .as_deref()
                .is_some_and(|c| c.starts_with("clip-path:polygon(evenodd,"))
        );
        assert_eq!(
            f.boxes[1].clip.as_deref(),
            Some("clip-path:inset(20px 1060px 600px 20px)")
        );
    }

    #[test]
    fn hostile_font_names_cannot_add_css() {
        assert_eq!(
            family("x';background:url(http://evil/)"),
            "'xbackgroundurlhttpevil',Arial,sans-serif"
        );
        assert_eq!(family("Noto Sans JP"), "'Noto Sans JP',Arial,sans-serif");
        assert_eq!(family("\";"), "Arial,sans-serif");
    }

    #[test]
    fn unscaled_borders_use_video_pixels() {
        let doc = HEAD.replace("ScaledBorderAndShadow: yes", "ScaledBorderAndShadow: no");
        let t = Track::parse(&format!(
            "{doc}Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,x\n"
        ));
        let view = Viewport {
            video_height: Some(1440.0),
            ..VIEW
        };
        // 2px outline in a 1440p video shown at 720px tall → 1px.
        let css = &t.frame(1.0, &view).boxes[0].items[0].lines[0][0].style;
        assert!(css.contains("text-shadow:1px 0px 0px"), "{css}");
    }

    #[test]
    fn empty_and_drawing_only_events_are_skipped() {
        let t = track(
            "Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,{\\p1}m 0 0 l 1 1{\\p0}\nDialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,\n",
        );
        assert!(t.frame(1.0, &VIEW).boxes.is_empty());
    }
}
