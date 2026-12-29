//! Override tags: the `{\tag...}` blocks inside event text.
//!
//! Tags come in two kinds:
//!
//! - **Whole-line** tags (`\pos`, `\move`, `\an`, `\fad`, `\org`, `\clip`,
//!   `\q`) describe the event as a whole. As in libass, the first one of each
//!   wins and later ones are ignored.
//! - **Inline** tags (`\b`, `\i`, `\c`, `\fs`, `\bord`...) change how the text
//!   after them looks, until the next tag or `\r` (reset).
//!
//! Not drawn, on purpose, and listed so nobody wonders whether it's a bug:
//! vector drawings (`\p`) are skipped, vector `\clip` is ignored, karaoke
//! (`\k`) shows the finished colours, `\t` animations keep their starting
//! values, and 3D rotation (`\frx`, `\fry`) and shearing (`\fax`, `\fay`) are
//! left flat. Tag reference:
//! <https://aegisub.org/docs/latest/ass_tags/>.

use super::script::{Colour, Script, Style, clean_font, legacy_align, parse_number_u32};

/// How a run of text looks.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Font family.
    pub font: String,
    /// Size in script pixels.
    pub size: f64,
    /// CSS weight.
    pub weight: u16,
    /// Italic.
    pub italic: bool,
    /// Underline.
    pub underline: bool,
    /// Strike-through.
    pub strike: bool,
    /// Horizontal scale in percent.
    pub scale_x: f64,
    /// Vertical scale in percent.
    pub scale_y: f64,
    /// Letter spacing in script pixels.
    pub spacing: f64,
    /// Rotation in degrees, counter-clockwise.
    pub rotation: f64,
    /// Fill.
    pub primary: Colour,
    /// Outline (or box) colour.
    pub outline_colour: Colour,
    /// Shadow colour.
    pub back: Colour,
    /// Outline width in script pixels.
    pub border: f64,
    /// Shadow distance in script pixels.
    pub shadow: f64,
    /// Edge blur in script pixels (`\be` and `\blur`).
    pub blur: f64,
    /// Solid box instead of an outline.
    pub opaque_box: bool,
}

impl Look {
    /// The look a style starts with.
    pub fn from_style(s: &Style) -> Self {
        Self {
            font: s.font.clone(),
            size: s.size,
            weight: s.weight,
            italic: s.italic,
            underline: s.underline,
            strike: s.strike,
            scale_x: s.scale_x,
            scale_y: s.scale_y,
            spacing: s.spacing,
            rotation: s.angle,
            primary: s.primary,
            outline_colour: s.outline_colour,
            back: s.back,
            border: s.outline,
            shadow: s.shadow,
            blur: 0.0,
            opaque_box: s.opaque_box,
        }
    }
}

/// A piece of text with one look.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The text (escapes already turned into characters).
    pub text: String,
    /// How it looks.
    pub look: Look,
}

/// `\move(x1,y1,x2,y2[,t1,t2])`, times in ms from the event start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// Start point.
    pub from: (f64, f64),
    /// End point.
    pub to: (f64, f64),
    /// When movement starts and ends (None = the whole event).
    pub between: Option<(f64, f64)>,
}

/// `\fad` or `\fade`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fade {
    /// `\fad(in,out)`: fade in over `in` ms and out over the last `out` ms.
    Simple(f64, f64),
    /// `\fade(a1,a2,a3,t1,t2,t3,t4)`: ASS alphas (0 opaque) and their times.
    Complex([f64; 3], [f64; 4]),
}

/// A rectangle clip in script pixels; `inverse` hides inside instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// Left, top, right, bottom.
    pub rect: (f64, f64, f64, f64),
    /// `\iclip`: show everything except the rectangle.
    pub inverse: bool,
}

/// An event's text, split into lines of runs, plus its whole-line tags.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    /// Lines (from `\N` breaks), each a list of runs.
    pub lines: Vec<Vec<Run>>,
    /// Keypad alignment override (`\an`, `\a`).
    pub align: Option<u8>,
    /// Fixed position.
    pub pos: Option<(f64, f64)>,
    /// Movement (takes the place of `pos`).
    pub moves: Option<Move>,
    /// Rotation origin.
    pub org: Option<(f64, f64)>,
    /// Fading.
    pub fade: Option<Fade>,
    /// Rectangle clip.
    pub clip: Option<Clip>,
    /// Wrap style override (`\q`).
    pub wrap_style: Option<u8>,
}

impl Parsed {
    /// Nothing to draw (empty text, or only a vector drawing).
    pub fn is_empty(&self) -> bool {
        self.lines
            .iter()
            .all(|l| l.iter().all(|r| r.text.trim().is_empty()))
    }

    /// The look of the first run, which sets whole-line rotation and
    /// scaling (see [`super::layout`]).
    pub fn first_look(&self) -> Option<&Look> {
        self.lines
            .iter()
            .flatten()
            .find(|r| !r.text.is_empty())
            .map(|r| &r.look)
    }
}

/// Parses an event's text with its style.
pub fn parse(text: &str, style: &Style, script: &Script) -> Parsed {
    let mut out = Parsed::default();
    let mut look = Look::from_style(style);
    let mut drawing = false;
    let mut line: Vec<Run> = Vec::new();
    let mut buf = String::new();
    let wrap2 = script.wrap_style == 2;

    // `\n` is a line break only with wrap style 2, from the script or a
    // `\q2` earlier in the line (it normally sits at the very start).
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(body) = rest.strip_prefix('{')
            && let Some(close) = body.find('}')
        {
            let block = &body[..close];
            rest = &body[close + 1..];
            if !block.contains('\\') {
                continue; // a comment, e.g. {TL note: ...}
            }
            let before = look.clone();
            for tag in tokens(block) {
                apply(tag, &mut look, &mut out, &mut drawing, style, script);
            }
            if look != before && !buf.is_empty() {
                line.push(Run {
                    text: std::mem::take(&mut buf),
                    look: before,
                });
            }
            continue;
        }
        // Plain text up to the next override block.
        // Skip the first character (it may be an unclosed `{`) by its UTF-8
        // length, so Japanese or Arabic text can't be cut mid-character.
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let end = rest[first..].find('{').map_or(rest.len(), |i| i + first);
        let chunk = &rest[..end];
        rest = &rest[end..];
        if drawing {
            continue; // vector drawing commands, not text
        }
        let q2 = out.wrap_style.map_or(wrap2, |q| q == 2);
        let mut chars = chunk.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                buf.push(c);
                continue;
            }
            match chars.peek() {
                Some('N') => {
                    chars.next();
                    push_line(&mut out, &mut line, &mut buf, &look);
                }
                Some('n') => {
                    chars.next();
                    if q2 {
                        push_line(&mut out, &mut line, &mut buf, &look);
                    } else {
                        buf.push(' ');
                    }
                }
                Some('h') => {
                    chars.next();
                    buf.push('\u{a0}');
                }
                _ => buf.push('\\'),
            }
        }
    }
    push_line(&mut out, &mut line, &mut buf, &look);
    // A trailing empty line from a final \N isn't drawn.
    while out.lines.last().is_some_and(|l| l.is_empty()) && out.lines.len() > 1 {
        out.lines.pop();
    }
    out
}

fn push_line(out: &mut Parsed, line: &mut Vec<Run>, buf: &mut String, look: &Look) {
    if !buf.is_empty() {
        line.push(Run {
            text: std::mem::take(buf),
            look: look.clone(),
        });
    }
    out.lines.push(std::mem::take(line));
}

/// Splits `\b1\pos(1,2)\t(0,100,\fs20)` into `b1`, `pos(1,2)`, `t(0,100,\fs20)`.
/// Backslashes inside parentheses belong to the tag (that's how `\t` nests).
fn tokens(block: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = block.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        let mut depth = 0i32;
        while j < bytes.len() {
            match bytes[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b'\\' if depth <= 0 => break,
                _ => {}
            }
            j += 1;
        }
        let t = block[start..j].trim();
        if !t.is_empty() {
            out.push(t);
        }
        i = j;
    }
    out
}

/// Tag names, longest first so `\bord` isn't read as `\b` + "ord".
const NAMES: [&str; 52] = [
    "alpha", "iclip", "xbord", "ybord", "xshad", "yshad", "clip", "fade", "fscx", "fscy", "move",
    "blur", "bord", "shad", "fad", "fax", "fay", "fsp", "frx", "fry", "frz", "org", "pos", "pbo",
    "an", "be", "fe", "fn", "fr", "fs", "kf", "ko", "1c", "2c", "3c", "4c", "1a", "2a", "3a", "4a",
    "a", "b", "c", "i", "k", "K", "p", "q", "r", "s", "t", "u",
];

/// Splits a token into its name and argument.
fn split_tag(tag: &str) -> Option<(&'static str, &str)> {
    NAMES
        .iter()
        .find(|n| tag.starts_with(**n))
        .map(|n| (*n, tag[n.len()..].trim()))
}

/// Numbers inside `(...)`.
fn args(arg: &str) -> Vec<f64> {
    let inner = arg.trim().trim_start_matches('(').trim_end_matches(')');
    inner
        .split(',')
        .filter_map(|a| a.trim().parse::<f64>().ok())
        .collect()
}

fn number(arg: &str) -> Option<f64> {
    arg.trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim()
        .parse()
        .ok()
}

/// Reads an inline colour (`&HBBGGRR&`), keeping the current alpha. An
/// empty argument (`{\c}`) goes back to the style's colour.
fn colour(arg: &str, current: Colour, style: Colour) -> Colour {
    let rgb = if arg.trim().is_empty() {
        Some(style)
    } else {
        Colour::parse(arg)
    };
    match rgb {
        Some(c) => Colour { a: current.a, ..c },
        None => current,
    }
}

fn alpha(arg: &str) -> Option<u8> {
    parse_number_u32(arg).map(|v| (v & 0xFF) as u8)
}

fn apply(
    tag: &str,
    look: &mut Look,
    out: &mut Parsed,
    drawing: &mut bool,
    style: &Style,
    script: &Script,
) {
    let Some((name, arg)) = split_tag(tag) else {
        return;
    };
    let base = Look::from_style(style);
    // An empty argument resets that property to the style's value.
    let or_base = |v: Option<f64>, b: f64| v.unwrap_or(b);
    match name {
        "b" => {
            look.weight = match number(arg) {
                None => base.weight,
                Some(0.0) => 400,
                Some(1.0) => 700,
                Some(v) if v >= 100.0 => v.min(900.0) as u16,
                Some(_) => look.weight,
            }
        }
        "i" => look.italic = number(arg).map_or(base.italic, |v| v != 0.0),
        "u" => look.underline = number(arg).map_or(base.underline, |v| v != 0.0),
        "s" => look.strike = number(arg).map_or(base.strike, |v| v != 0.0),
        "fn" => {
            let f = clean_font(arg);
            look.font = if f.is_empty() || f == "0" {
                base.font
            } else {
                f
            };
        }
        "fs" => {
            let a = arg.trim();
            look.size = match number(a) {
                // \fs+2 / \fs-2 change the size relative to the current one.
                Some(v) if a.starts_with('+') || a.starts_with('-') => (look.size + v).max(1.0),
                Some(v) if v > 0.0 => v,
                _ => base.size,
            }
        }
        "fscx" => look.scale_x = or_base(number(arg), base.scale_x).max(0.0),
        "fscy" => look.scale_y = or_base(number(arg), base.scale_y).max(0.0),
        "fsp" => look.spacing = or_base(number(arg), base.spacing),
        "frz" | "fr" => look.rotation = or_base(number(arg), base.rotation),
        "bord" => look.border = or_base(number(arg), base.border).max(0.0),
        "shad" => look.shadow = or_base(number(arg), base.shadow).max(0.0),
        "be" | "blur" => look.blur = number(arg).unwrap_or(0.0).max(0.0),
        "c" | "1c" => look.primary = colour(arg, look.primary, base.primary),
        "3c" => look.outline_colour = colour(arg, look.outline_colour, base.outline_colour),
        "4c" => look.back = colour(arg, look.back, base.back),
        "alpha" => {
            if let Some(a) = alpha(arg) {
                look.primary.a = a;
                look.outline_colour.a = a;
                look.back.a = a;
            } else {
                look.primary.a = base.primary.a;
                look.outline_colour.a = base.outline_colour.a;
                look.back.a = base.back.a;
            }
        }
        "1a" => look.primary.a = alpha(arg).unwrap_or(base.primary.a),
        "3a" => look.outline_colour.a = alpha(arg).unwrap_or(base.outline_colour.a),
        "4a" => look.back.a = alpha(arg).unwrap_or(base.back.a),
        "r" => {
            let s = if arg.is_empty() {
                style
            } else {
                script
                    .style_index(arg)
                    .and_then(|i| script.styles.get(i))
                    .unwrap_or(style)
            };
            *look = Look::from_style(s);
        }
        "p" => *drawing = number(arg).is_some_and(|v| v > 0.0),
        "an" if out.align.is_none() => {
            out.align = number(arg).map(|v| v as u8).filter(|a| (1..=9).contains(a));
        }
        "a" if out.align.is_none() => {
            out.align = number(arg)
                .map(|v| legacy_align(v as u8))
                .filter(|a| (1..=9).contains(a));
        }
        "pos" if out.pos.is_none() && out.moves.is_none() => {
            if let [x, y, ..] = args(arg)[..] {
                out.pos = Some((x, y));
            }
        }
        "move" if out.pos.is_none() && out.moves.is_none() => match args(arg)[..] {
            [x1, y1, x2, y2, t1, t2, ..] => {
                out.moves = Some(Move {
                    from: (x1, y1),
                    to: (x2, y2),
                    between: (t1 != 0.0 || t2 != 0.0).then_some((t1, t2)),
                });
            }
            [x1, y1, x2, y2] => {
                out.moves = Some(Move {
                    from: (x1, y1),
                    to: (x2, y2),
                    between: None,
                });
            }
            _ => {}
        },
        "org" if out.org.is_none() => {
            if let [x, y, ..] = args(arg)[..] {
                out.org = Some((x, y));
            }
        }
        "fad" if out.fade.is_none() => {
            if let [a, b, ..] = args(arg)[..] {
                out.fade = Some(Fade::Simple(a.max(0.0), b.max(0.0)));
            }
        }
        "fade" if out.fade.is_none() => match args(arg)[..] {
            [a1, a2, a3, t1, t2, t3, t4, ..] => {
                out.fade = Some(Fade::Complex([a1, a2, a3], [t1, t2, t3, t4]));
            }
            // Some files write \fade with two numbers, meaning \fad.
            [a, b] => out.fade = Some(Fade::Simple(a.max(0.0), b.max(0.0))),
            _ => {}
        },
        "clip" | "iclip" if out.clip.is_none() => {
            // Only the rectangle form; \clip(drawing) is a vector mask.
            if let [x1, y1, x2, y2] = args(arg)[..] {
                out.clip = Some(Clip {
                    rect: (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)),
                    inverse: name == "iclip",
                });
            }
        }
        "q" if out.wrap_style.is_none() => {
            out.wrap_style = number(arg).map(|v| v as u8).filter(|q| *q <= 3);
        }
        // Parsed so they don't fall through to a shorter name, but not drawn.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> Script {
        Script::parse(
            "[Script Info]\nPlayResX: 1280\nPlayResY: 720\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Bold, Outline, Shadow, Alignment\nStyle: Default,Arial,48,&H00FFFFFF,0,2,1,2\nStyle: Alt,Georgia,30,&H0000FF00,0,0,0,8\n",
        )
    }

    fn p(text: &str) -> Parsed {
        let s = script();
        parse(text, &s.styles[0], &s)
    }

    fn texts(p: &Parsed) -> Vec<Vec<String>> {
        p.lines
            .iter()
            .map(|l| l.iter().map(|r| r.text.clone()).collect())
            .collect()
    }

    #[test]
    fn plain_text_and_breaks() {
        let x = p("One\\NTwo\\nsoft\\hspace");
        assert_eq!(
            texts(&x),
            vec![
                vec!["One".to_string()],
                vec!["Two soft\u{a0}space".to_string()]
            ]
        );
    }

    #[test]
    fn inline_tags_make_runs() {
        let x = p("Hi {\\i1\\c&H0000FF&}there{\\i0} again");
        assert_eq!(texts(&x), vec![vec!["Hi ", "there", " again"]]);
        let runs = &x.lines[0];
        assert!(!runs[0].look.italic);
        assert!(runs[1].look.italic);
        assert_eq!(runs[1].look.primary, Colour::rgb(255, 0, 0));
        assert!(!runs[2].look.italic);
        assert_eq!(
            runs[2].look.primary,
            Colour::rgb(255, 0, 0),
            "colour carries on"
        );
        let reset = p("{\\c&H0000FF&}red{\\c}white");
        assert_eq!(reset.lines[0][1].look.primary, Colour::rgb(255, 255, 255));
    }

    #[test]
    fn longest_tag_name_wins() {
        let x = p("{\\bord4\\blur2\\b1\\fscx120\\fs60}x");
        let l = &x.lines[0][0].look;
        assert_eq!(l.border, 4.0);
        assert_eq!(l.blur, 2.0);
        assert_eq!(l.weight, 700);
        assert_eq!(l.scale_x, 120.0);
        assert_eq!(l.size, 60.0);
    }

    #[test]
    fn whole_line_tags_first_wins() {
        let x = p("{\\an8\\pos(100,200)\\an2\\pos(1,1)\\fad(200,300)}Sign");
        assert_eq!(x.align, Some(8));
        assert_eq!(x.pos, Some((100.0, 200.0)));
        assert_eq!(x.fade, Some(Fade::Simple(200.0, 300.0)));
        let m = p("{\\move(0,0,100,50,500,1500)\\pos(9,9)}x");
        assert_eq!(m.pos, None, "\\pos after \\move is ignored");
        assert_eq!(
            m.moves,
            Some(Move {
                from: (0.0, 0.0),
                to: (100.0, 50.0),
                between: Some((500.0, 1500.0))
            })
        );
    }

    #[test]
    fn t_keeps_inner_tags_out() {
        // \t's inner \fs200 must not change the size (animations aren't drawn).
        let x = p("{\\fs40\\t(0,500,\\fs200\\c&H00FF00&)\\i1}x");
        let l = &x.lines[0][0].look;
        assert_eq!(l.size, 40.0);
        assert!(l.italic);
        assert_eq!(l.primary, Colour::rgb(255, 255, 255));
    }

    #[test]
    fn reset_to_style() {
        let x = p("{\\i1\\fs20}a{\\r}b{\\rAlt}c");
        let r = &x.lines[0];
        assert!(r[0].look.italic);
        assert!(!r[1].look.italic);
        assert_eq!(r[1].look.size, 48.0);
        assert_eq!(r[2].look.font, "Georgia");
    }

    #[test]
    fn drawings_and_comments_are_skipped() {
        let x = p("{\\p1}m 0 0 l 100 0 100 100{\\p0}{TL: pun}Text");
        assert_eq!(texts(&x), vec![vec!["Text"]]);
        assert!(p("{\\p1}m 0 0 l 10 10").is_empty());
    }

    #[test]
    fn alpha_and_clip() {
        let x = p("{\\alpha&H80&\\1a&HFF&\\clip(10,20,5,40)}x");
        let l = &x.lines[0][0].look;
        assert_eq!(l.primary.a, 0xFF);
        assert_eq!(l.outline_colour.a, 0x80);
        assert_eq!(
            x.clip,
            Some(Clip {
                rect: (5.0, 20.0, 10.0, 40.0),
                inverse: false
            })
        );
        assert_eq!(
            p("{\\clip(m 0 0 l 1 1)}x").clip,
            None,
            "vector clips ignored"
        );
    }

    #[test]
    fn wrap_style_two_breaks_on_soft_newline() {
        let x = p("{\\q2}a\\nb");
        assert_eq!(texts(&x), vec![vec!["a"], vec!["b"]]);
    }

    #[test]
    fn unclosed_brace_is_text() {
        assert_eq!(texts(&p("a {b")), vec![vec!["a {b"]]);
        assert_eq!(texts(&p("日本{\\i1}語")), vec![vec!["日本", "語"]]);
    }
}
