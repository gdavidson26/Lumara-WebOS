//! Generated artwork for fixtures: SVG images plus a matching BlurHash.
//!
//! Each item gets two colours derived from its id, so the same item always
//! looks the same and the BlurHash placeholder matches the image that
//! replaces it.

/// Two RGB colours for an item.
pub fn palette(id: &str) -> ([u8; 3], [u8; 3]) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let hue = (h % 360) as f32;
    (hsl(hue, 0.55, 0.42), hsl((hue + 40.0) % 360.0, 0.50, 0.16))
}

fn hsl(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to(r), to(g), to(b)]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Escapes text for SVG.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// SVG for an image slot.
pub fn svg(id: &str, title: &str, kind: &str) -> String {
    let (a, b) = palette(id);
    let (w, h) = match kind {
        "Primary" => (400, 600),
        "Logo" => (800, 300),
        _ => (1280, 720),
    };
    if kind == "Logo" {
        // A long name gets smaller letters: a real logo isn't cut off either.
        let size = (1200 / title.chars().count().max(1)).clamp(24, 96);
        return format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><text x="50%" y="58%" text-anchor="middle" font-family="Georgia, serif" font-size="{size}" font-weight="700" fill="#ffffff" letter-spacing="2">{}</text></svg>"##,
            esc(title)
        );
    }
    let label = if kind == "Primary" {
        format!(
            r##"<text x="28" y="{}" font-family="Helvetica, Arial, sans-serif" font-size="34" font-weight="700" fill="#ffffff" opacity="0.92">{}</text>"##,
            h - 40,
            esc(title)
        )
    } else {
        String::new()
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient><radialGradient id="r" cx="0.75" cy="0.2" r="0.7"><stop offset="0" stop-color="#ffffff" stop-opacity="0.18"/><stop offset="1" stop-color="#ffffff" stop-opacity="0"/></radialGradient></defs><rect width="100%" height="100%" fill="url(#g)"/><rect width="100%" height="100%" fill="url(#r)"/>{label}</svg>"##,
        hex(a),
        hex(b)
    )
}

/// BlurHash approximating [`svg`] (diagonal gradient between the two colours).
pub fn blurhash(id: &str, kind: &str) -> Option<String> {
    let (a, b) = palette(id);
    let (w, h) = if kind == "Primary" {
        (8u32, 12u32)
    } else {
        (16, 9)
    };
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let t = (x as f32 / w as f32 + y as f32 / h as f32) / 2.0;
            for i in 0..3 {
                rgba.push((a[i] as f32 * (1.0 - t) + b[i] as f32 * t) as u8);
            }
            rgba.push(255);
        }
    }
    blurhash::encode(4, 3, w, h, &rgba).ok()
}

/// Stable image tag (changes would bust caches; ours never change).
pub fn tag(id: &str, kind: &str) -> String {
    format!("{id}-{}", kind.to_ascii_lowercase())
}
