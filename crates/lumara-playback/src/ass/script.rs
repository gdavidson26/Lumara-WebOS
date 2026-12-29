//! Reading an ASS/SSA file: script info, styles and dialogue events.
//!
//! The format is a simple INI-like text file. Each `[Section]` has lines of
//! `Key: value`; the style and event sections start with a `Format:` line
//! that names the comma-separated fields, so files written by different
//! tools (Aegisub, old SSA v4 editors, ffmpeg) can order or omit fields.
//! Reference: <https://github.com/libass/libass/wiki/ASS-File-Format-Guide>
//! and the original spec at <http://www.tcax.org/docs/ass-specs.htm>.
//!
//! Anything unknown or malformed is skipped rather than failing the file:
//! a subtitle with one broken line should still show the other thousand.

/// A colour as ASS stores it. `a` is ASS alpha: 0 is opaque, 255 is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Transparency (0 = opaque, 255 = invisible), the reverse of CSS.
    pub a: u8,
}

impl Colour {
    /// Opaque colour from red, green and blue.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 0 }
    }

    /// Parses `&HAABBGGRR`, `&HBBGGRR&` or a decimal number (SSA v4 files
    /// store colours as decimal `BBGGRR` integers, sometimes negative).
    /// Note the byte order: blue-green-red, not RGB.
    pub fn parse(s: &str) -> Option<Self> {
        let v = parse_number_u32(s)?;
        Some(Self {
            r: (v & 0xFF) as u8,
            g: ((v >> 8) & 0xFF) as u8,
            b: ((v >> 16) & 0xFF) as u8,
            a: ((v >> 24) & 0xFF) as u8,
        })
    }

    /// How opaque the colour is, 0.0 (clear) to 1.0 (solid).
    pub fn opacity(self) -> f64 {
        f64::from(255 - self.a) / 255.0
    }

    /// The colour fully transparent.
    pub fn is_clear(self) -> bool {
        self.a == 255
    }

    /// CSS `rgba(...)`, with the alpha multiplied by `fade` (0.0 to 1.0).
    pub fn css(self, fade: f64) -> String {
        let a = (self.opacity() * fade).clamp(0.0, 1.0);
        if a >= 0.999 {
            format!("rgb({},{},{})", self.r, self.g, self.b)
        } else {
            format!("rgba({},{},{},{:.3})", self.r, self.g, self.b, a)
        }
    }
}

/// Reads an ASS number that may be hex (`&H..&`, `H..`) or decimal.
pub(crate) fn parse_number_u32(s: &str) -> Option<u32> {
    let t = s.trim().trim_end_matches('&');
    let hex = t
        .strip_prefix("&H")
        .or_else(|| t.strip_prefix("&h"))
        .or_else(|| t.strip_prefix('H'))
        .or_else(|| t.strip_prefix('h'));
    match hex {
        Some(h) => u32::from_str_radix(h.trim(), 16).ok(),
        // Decimal values can be negative in old files (a signed 32-bit int).
        None => t.parse::<i64>().ok().map(|v| v as u32),
    }
}

/// One named style from the styles section.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// Style name events refer to.
    pub name: String,
    /// Font family.
    pub font: String,
    /// Font size in script pixels (relative to `PlayResY`).
    pub size: f64,
    /// Text fill.
    pub primary: Colour,
    /// Karaoke "not yet sung" colour (unused: karaoke shows as plain text).
    pub secondary: Colour,
    /// Outline, and the box colour when `opaque_box` is set.
    pub outline_colour: Colour,
    /// Shadow.
    pub back: Colour,
    /// CSS font weight (400 normal, 700 bold, or the weight the file gives).
    pub weight: u16,
    /// Italic.
    pub italic: bool,
    /// Underline.
    pub underline: bool,
    /// Strike-through.
    pub strike: bool,
    /// Horizontal glyph scale in percent.
    pub scale_x: f64,
    /// Vertical glyph scale in percent.
    pub scale_y: f64,
    /// Extra space between letters, in script pixels.
    pub spacing: f64,
    /// Rotation in degrees, counter-clockwise.
    pub angle: f64,
    /// `BorderStyle=3`: a solid box behind the text instead of an outline.
    pub opaque_box: bool,
    /// Outline width in script pixels.
    pub outline: f64,
    /// Shadow distance in script pixels.
    pub shadow: f64,
    /// Position on a numeric keypad: 1-3 bottom, 4-6 middle, 7-9 top.
    pub align: u8,
    /// Left margin in script pixels.
    pub margin_l: f64,
    /// Right margin in script pixels.
    pub margin_r: f64,
    /// Bottom (or top) margin in script pixels.
    pub margin_v: f64,
}

impl Default for Style {
    /// libass's built-in "Default" style, used for events whose style is
    /// missing from the file.
    fn default() -> Self {
        Self {
            name: "Default".into(),
            font: "Arial".into(),
            size: 18.0,
            primary: Colour::rgb(255, 255, 255),
            secondary: Colour::rgb(255, 0, 0),
            outline_colour: Colour::rgb(0, 0, 0),
            back: Colour::rgb(0, 0, 0),
            weight: 400,
            italic: false,
            underline: false,
            strike: false,
            scale_x: 100.0,
            scale_y: 100.0,
            spacing: 0.0,
            angle: 0.0,
            opaque_box: false,
            outline: 2.0,
            shadow: 2.0,
            align: 2,
            margin_l: 10.0,
            margin_r: 10.0,
            margin_v: 10.0,
        }
    }
}

/// One `Dialogue:` line.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Higher layers draw on top.
    pub layer: i32,
    /// Start in seconds.
    pub start: f64,
    /// End in seconds.
    pub end: f64,
    /// Index into [`Script::styles`].
    pub style: usize,
    /// Margin overrides (None = use the style's).
    pub margin_l: Option<f64>,
    /// Right margin override.
    pub margin_r: Option<f64>,
    /// Vertical margin override.
    pub margin_v: Option<f64>,
    /// Text with override tags, e.g. `{\an8\pos(640,50)}Sign`.
    pub text: String,
    /// Position in the file, for stable ordering and collision priority.
    pub order: usize,
}

/// A whole subtitle file.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// Width of the coordinate space positions are given in.
    pub play_res_x: f64,
    /// Height of the coordinate space; font sizes are relative to it.
    pub play_res_y: f64,
    /// 0/3 = wrap lines, 1 = wrap at end of line, 2 = never wrap (`\n` breaks).
    pub wrap_style: u8,
    /// Outline and shadow sizes scale with the picture (`ScaledBorderAndShadow: yes`).
    pub scaled_border: bool,
    /// Styles in file order. Index 0 is always present (libass's default
    /// style when the file has none named "Default").
    pub styles: Vec<Style>,
    /// Dialogue events sorted by start time.
    pub events: Vec<Event>,
}

impl Script {
    /// Parses a whole file. Never fails: a file with nothing usable gives a
    /// script with no events.
    pub fn parse(doc: &str) -> Self {
        let doc = doc.trim_start_matches('\u{feff}');
        let mut info = Info::default();
        let mut styles = vec![Style::default()];
        let mut raw_events = Vec::new();
        let mut section = Section::Other;
        let mut style_format: Vec<String> = Vec::new();
        let mut event_format: Vec<String> = Vec::new();
        let mut legacy = false;

        for line in doc.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with("!:") {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let name = line[1..line.len() - 1].trim().to_ascii_lowercase();
                section = match name.as_str() {
                    "script info" => Section::Info,
                    "v4+ styles" => Section::Styles,
                    "v4 styles" => {
                        legacy = true;
                        Section::Styles
                    }
                    "events" => Section::Events,
                    _ => Section::Other,
                };
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim_start();
            match section {
                Section::Info => info.set(key, value),
                Section::Styles if key.eq_ignore_ascii_case("format") => {
                    style_format = format_fields(value);
                }
                Section::Styles if key.eq_ignore_ascii_case("style") => {
                    let fields = split_fields(value, style_format.len().max(1));
                    if let Some(s) = parse_style(&style_format, &fields, legacy) {
                        // A file's own "Default" replaces libass's.
                        if s.name.eq_ignore_ascii_case("default") {
                            styles[0] = s;
                        } else {
                            styles.push(s);
                        }
                    }
                }
                Section::Events if key.eq_ignore_ascii_case("format") => {
                    event_format = format_fields(value);
                }
                Section::Events if key.eq_ignore_ascii_case("dialogue") => {
                    let fields = split_fields(value, event_format.len().max(1));
                    raw_events.push((event_format.clone(), fields));
                }
                _ => {}
            }
        }

        let mut events: Vec<Event> = raw_events
            .iter()
            .enumerate()
            .filter_map(|(order, (format, fields))| parse_event(format, fields, &styles, order))
            .collect();
        events.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.order.cmp(&b.order)));

        let (play_res_x, play_res_y) = info.play_res();
        Self {
            play_res_x,
            play_res_y,
            wrap_style: info.wrap_style,
            scaled_border: info.scaled_border,
            styles,
            events,
        }
    }

    /// Events showing at `t` seconds, in file order within each start time.
    pub fn active(&self, t: f64) -> impl Iterator<Item = &Event> {
        // Sorted by start, so nothing after `t` can be showing. Long events
        // (signs held on screen) mean earlier ones still need the end check.
        let upto = self.events.partition_point(|e| e.start <= t);
        self.events[..upto].iter().filter(move |e| e.end > t)
    }

    /// The style an event uses.
    pub fn style_of(&self, e: &Event) -> &Style {
        self.styles.get(e.style).unwrap_or(&self.styles[0])
    }

    /// Index of a style by name (case-insensitive, like VSFilter), for `\r`.
    pub fn style_index(&self, name: &str) -> Option<usize> {
        find_style(&self.styles, name)
    }

    /// Every font family the script asks for (styles and `\fn` tags),
    /// lower-cased, so only attached fonts that are used get loaded.
    pub fn font_names(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .styles
            .iter()
            .map(|s| clean_font(&s.font).to_lowercase())
            .collect();
        for e in &self.events {
            let mut rest = e.text.as_str();
            while let Some(at) = rest.find("\\fn") {
                rest = &rest[at + 3..];
                let end = rest.find(['\\', '}']).unwrap_or(rest.len());
                let name = clean_font(&rest[..end]).to_lowercase();
                if !name.is_empty() {
                    out.push(name);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// Strips a font name to what CSS and font matching need: `@` (vertical
/// text in VSFilter) and surrounding space removed.
pub(crate) fn clean_font(name: &str) -> String {
    name.trim().trim_start_matches('@').trim().to_string()
}

fn find_style(styles: &[Style], name: &str) -> Option<usize> {
    let name = name.trim().trim_start_matches('*');
    styles
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy)]
enum Section {
    Info,
    Styles,
    Events,
    Other,
}

#[derive(Default)]
struct Info {
    x: Option<f64>,
    y: Option<f64>,
    wrap_style: u8,
    scaled_border: bool,
}

impl Info {
    fn set(&mut self, key: &str, value: &str) {
        let v = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "playresx" => self.x = v.parse().ok().filter(|n: &f64| *n > 0.0),
            "playresy" => self.y = v.parse().ok().filter(|n: &f64| *n > 0.0),
            "wrapstyle" => self.wrap_style = v.parse().unwrap_or(0),
            "scaledborderandshadow" => self.scaled_border = v.eq_ignore_ascii_case("yes"),
            _ => {}
        }
    }

    /// libass's rules for missing sizes (ass.c, `ass_process_header`): both
    /// missing → 384×288; one missing → derived at 4:3, with the 1280×1024
    /// special case VSFilter has.
    fn play_res(&self) -> (f64, f64) {
        match (self.x, self.y) {
            (Some(x), Some(y)) => (x, y),
            (Some(x), None) if x == 1280.0 => (x, 1024.0),
            (Some(x), None) => (x, x * 3.0 / 4.0),
            (None, Some(y)) if y == 1024.0 => (1280.0, y),
            (None, Some(y)) => (y * 4.0 / 3.0, y),
            (None, None) => (384.0, 288.0),
        }
    }
}

fn format_fields(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|f| f.trim().to_ascii_lowercase())
        .collect()
}

/// Splits into at most `n` fields; the last (the event text) keeps its commas.
fn split_fields(value: &str, n: usize) -> Vec<String> {
    value.splitn(n, ',').map(str::to_string).collect()
}

fn field<'a>(format: &[String], fields: &'a [String], name: &str) -> Option<&'a str> {
    let i = format.iter().position(|f| f == name)?;
    fields.get(i).map(|s| s.trim())
}

fn num(format: &[String], fields: &[String], name: &str) -> Option<f64> {
    field(format, fields, name)?.parse::<f64>().ok()
}

fn flag(format: &[String], fields: &[String], name: &str) -> Option<bool> {
    // -1 is true in the spec; some tools write 1.
    num(format, fields, name).map(|v| v != 0.0)
}

/// SSA v4 alignment (1-3 bottom, +4 top, +8 middle) to keypad numbering.
pub(crate) fn legacy_align(a: u8) -> u8 {
    let h = match a & 3 {
        0 => 2,
        h => h,
    };
    if a & 4 != 0 {
        h + 6
    } else if a & 8 != 0 {
        h + 3
    } else {
        h
    }
}

fn parse_style(format: &[String], fields: &[String], legacy: bool) -> Option<Style> {
    let d = Style::default();
    let name = field(format, fields, "name")?
        .trim_start_matches('*')
        .to_string();
    let colour = |n: &str, def: Colour| {
        field(format, fields, n)
            .and_then(Colour::parse)
            .unwrap_or(def)
    };
    let mut back = colour("backcolour", d.back);
    if legacy {
        // SSA v4 keeps one transparency for the whole style.
        if let Some(a) = field(format, fields, "alphalevel").and_then(parse_number_u32) {
            back.a = a as u8;
        }
    }
    let weight = match num(format, fields, "bold") {
        Some(0.0) => 400,
        Some(v) if v == -1.0 || v == 1.0 => 700,
        Some(v) if v > 1.0 => v.min(900.0) as u16,
        _ => d.weight,
    };
    let align_raw = num(format, fields, "alignment").map(|a| a as u8);
    let align = match align_raw {
        Some(a) if legacy => legacy_align(a),
        Some(a @ 1..=9) => a,
        _ => d.align,
    };
    Some(Style {
        name,
        font: field(format, fields, "fontname")
            .map(clean_font)
            .filter(|f| !f.is_empty())
            .unwrap_or(d.font),
        size: num(format, fields, "fontsize")
            .filter(|s| *s > 0.0)
            .unwrap_or(d.size),
        primary: colour("primarycolour", d.primary),
        secondary: colour("secondarycolour", d.secondary),
        // SSA v4 calls the outline colour "TertiaryColour".
        outline_colour: field(format, fields, "outlinecolour")
            .or_else(|| field(format, fields, "tertiarycolour"))
            .and_then(Colour::parse)
            .unwrap_or(d.outline_colour),
        back,
        weight,
        italic: flag(format, fields, "italic").unwrap_or(false),
        underline: flag(format, fields, "underline").unwrap_or(false),
        strike: flag(format, fields, "strikeout").unwrap_or(false),
        scale_x: num(format, fields, "scalex")
            .filter(|v| *v > 0.0)
            .unwrap_or(100.0),
        scale_y: num(format, fields, "scaley")
            .filter(|v| *v > 0.0)
            .unwrap_or(100.0),
        spacing: num(format, fields, "spacing").unwrap_or(0.0),
        angle: num(format, fields, "angle").unwrap_or(0.0),
        opaque_box: num(format, fields, "borderstyle") == Some(3.0),
        outline: num(format, fields, "outline").unwrap_or(d.outline).max(0.0),
        shadow: num(format, fields, "shadow").unwrap_or(d.shadow).max(0.0),
        align,
        margin_l: num(format, fields, "marginl").unwrap_or(d.margin_l),
        margin_r: num(format, fields, "marginr").unwrap_or(d.margin_r),
        margin_v: num(format, fields, "marginv").unwrap_or(d.margin_v),
    })
}

/// `H:MM:SS.cc` (centiseconds) to seconds.
pub(crate) fn parse_time(s: &str) -> Option<f64> {
    let mut parts = s.trim().split(':');
    let h: f64 = parts.next()?.trim().parse().ok()?;
    let m: f64 = parts.next()?.trim().parse().ok()?;
    let sec: f64 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + sec)
}

fn parse_event(
    format: &[String],
    fields: &[String],
    styles: &[Style],
    order: usize,
) -> Option<Event> {
    let start = parse_time(field(format, fields, "start")?)?;
    let end = parse_time(field(format, fields, "end")?)?;
    if end <= start {
        return None;
    }
    // Text is the last field and keeps its leading spaces, so read it raw.
    let text_at = format.iter().position(|f| f == "text")?;
    let text = fields.get(text_at)?.clone();
    let margin = |n: &str| num(format, fields, n).filter(|v| *v > 0.0);
    Some(Event {
        layer: num(format, fields, "layer").map_or(0, |l| l as i32),
        start,
        end,
        style: field(format, fields, "style")
            .and_then(|n| find_style(styles, n))
            .unwrap_or(0),
        margin_l: margin("marginl"),
        margin_r: margin("marginr"),
        margin_v: margin("marginv"),
        text,
        order,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "\u{feff}[Script Info]\n; comment\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Open Sans Semibold,72,&H00FFFFFF,&H000000FF,&H00020713,&H80000000,-1,0,0,0,100,100,0,0,1,3.6,1.5,2,150,150,60,1\nStyle: Sign,@Arial,40,&H0000FFFF,&H000000FF,&H00000000,&H00000000,0,-1,0,0,90,110,2,5,3,2,0,8,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:05.00,0:00:07.50,Default,,0,0,0,,Hello, world\nComment: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,not shown\nDialogue: 1,0:00:01.00,0:00:09.00,sign,,0,0,80,,{\\fnComic Sans\\pos(960,100)}Sign\nDialogue: 0,0:00:03.00,0:00:02.00,Default,,0,0,0,,ends before it starts\n";

    #[test]
    fn reads_info_styles_and_events() {
        let s = Script::parse(DOC);
        assert_eq!((s.play_res_x, s.play_res_y), (1920.0, 1080.0));
        assert!(s.scaled_border);
        assert_eq!(s.styles.len(), 2, "file Default replaces the built-in one");
        let d = &s.styles[0];
        assert_eq!(d.font, "Open Sans Semibold");
        assert_eq!(d.weight, 700);
        assert_eq!(d.outline_colour, Colour::rgb(0x13, 0x07, 0x02));
        assert_eq!(d.back.a, 0x80);
        assert_eq!((d.margin_l, d.margin_v), (150.0, 60.0));
        let sign = &s.styles[1];
        assert_eq!(sign.font, "Arial", "vertical-text @ is dropped");
        assert_eq!(sign.primary, Colour::rgb(255, 255, 0));
        assert!(sign.italic && sign.opaque_box);
        assert_eq!(sign.align, 8);
        // Sorted by start; the comment and the backwards event are dropped.
        assert_eq!(s.events.len(), 2);
        assert_eq!(s.events[0].text, "{\\fnComic Sans\\pos(960,100)}Sign");
        assert_eq!(s.events[0].style, 1, "style names match case-insensitively");
        assert_eq!(s.events[0].margin_v, Some(80.0));
        assert_eq!(s.events[0].layer, 1);
        assert_eq!(s.events[1].text, "Hello, world", "text keeps its commas");
        assert_eq!(s.events[1].start, 5.0);
        assert_eq!(s.events[1].end, 7.5);
        assert_eq!(s.events[1].margin_l, None, "0 means use the style");
    }

    #[test]
    fn active_events_include_long_ones() {
        let s = Script::parse(DOC);
        assert_eq!(s.active(0.5).count(), 0);
        assert_eq!(s.active(6.0).count(), 2);
        assert_eq!(s.active(8.0).count(), 1);
        assert_eq!(s.active(9.0).count(), 0, "end is exclusive");
    }

    #[test]
    fn colours() {
        assert_eq!(
            Colour::parse("&H80112233"),
            Some(Colour {
                r: 0x33,
                g: 0x22,
                b: 0x11,
                a: 0x80
            })
        );
        assert_eq!(Colour::parse("&HFF&"), Some(Colour::rgb(255, 0, 0)));
        // Decimal BBGGRR as SSA v4 writes it: 65535 is yellow.
        assert_eq!(Colour::parse("65535"), Some(Colour::rgb(255, 255, 0)));
        assert_eq!(Colour::parse("junk"), None);
        assert_eq!(Colour::rgb(1, 2, 3).css(1.0), "rgb(1,2,3)");
        assert_eq!(
            Colour::parse("&H80FFFFFF").unwrap().css(1.0),
            "rgba(255,255,255,0.498)"
        );
    }

    #[test]
    fn play_res_defaults_follow_libass() {
        let only_x = Script::parse("[Script Info]\nPlayResX: 640\n");
        assert_eq!((only_x.play_res_x, only_x.play_res_y), (640.0, 480.0));
        let only_y = Script::parse("[Script Info]\nPlayResY: 1024\n");
        assert_eq!((only_y.play_res_x, only_y.play_res_y), (1280.0, 1024.0));
        let none = Script::parse("");
        assert_eq!((none.play_res_x, none.play_res_y), (384.0, 288.0));
        assert!(none.events.is_empty());
    }

    #[test]
    fn legacy_ssa_v4() {
        let doc = "[Script Info]\nScriptType: v4.00\n[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: Default,Tahoma,24,16777215,65535,255,0,0,0,1,2,1,6,30,30,10,0,0\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0000,0000,0000,,Hi\n";
        let s = Script::parse(doc);
        let d = &s.styles[0];
        assert_eq!(d.font, "Tahoma");
        assert_eq!(d.outline_colour, Colour::rgb(255, 0, 0));
        assert_eq!(d.align, 8, "SSA 6 = top centre");
        assert_eq!(s.events.len(), 1);
        assert_eq!(s.events[0].text, "Hi");
    }

    #[test]
    fn legacy_alignment_mapping() {
        assert_eq!(legacy_align(1), 1);
        assert_eq!(legacy_align(3), 3);
        assert_eq!(legacy_align(5), 7);
        assert_eq!(legacy_align(10), 5);
        assert_eq!(legacy_align(11), 6);
    }

    #[test]
    fn font_names_from_styles_and_tags() {
        let s = Script::parse(DOC);
        assert_eq!(
            s.font_names(),
            vec!["arial", "comic sans", "open sans semibold"]
        );
    }
}
