//! # Artwork pipeline
//!
//! Premium-looking artwork without wasting bandwidth or TV memory:
//!
//! 1. **Exact size.** Images are requested at the width they're drawn × the
//!    device pixel ratio, rounded up to a small set of buckets so the browser
//!    and server caches get hits ([`request_width`]).
//! 2. **Instant placeholder.** Jellyfin sends a BlurHash for each image. We
//!    decode it in Rust to a tiny bitmap and show it immediately as a
//!    stretched background ([`placeholder_data_url`]). The browser's smooth
//!    scaling turns those few pixels into a soft blur of the real colours.
//! 3. **Fade in.** The real image fades in over the placeholder once loaded
//!    (CSS, `.lm-art[data-loaded]`), never popping in.
//!
//! Decoded placeholders are cached per hash, so scrolling back through a row
//! costs nothing.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// Width buckets in physical pixels. Requests snap up to the next bucket.
/// 2560 and 3840 are for full-width art on 1440p and 4K screens (or 2x ones).
const BUCKETS: [u32; 11] = [120, 180, 240, 320, 400, 540, 720, 1080, 1920, 2560, 3840];

thread_local! {
    static PLACEHOLDERS: RefCell<BTreeMap<String, String>> =
        const { RefCell::new(BTreeMap::new()) };
    /// The screen as last measured, and when (see [`Screen::current`]).
    static SCREEN: Cell<Option<(f64, Screen)>> = const { Cell::new(None) };
}

/// How long a measured screen is good for, in milliseconds. A row of posters
/// asks 20 times in a moment, and reading the text size makes the browser work
/// out its styles again each time.
const SCREEN_KEPT_MS: f64 = 1000.0;

/// Device facts needed to size images.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// CSS pixels across the viewport.
    pub width_css: f64,
    /// Pixels really drawn per CSS pixel, see
    /// [`lumara_platform::perf::drawn_pixel_ratio`].
    pub pixel_ratio: f64,
    /// The root font size the browser computed (CSS px per rem), when known.
    /// It already includes the text-size setting and the form factor.
    pub rem_css: Option<f64>,
}

impl Screen {
    /// The current screen (web), at most a second old, or a 1080p TV natively.
    pub fn current() -> Self {
        let now = crate::time::now_ms();
        match SCREEN.get() {
            Some((at, screen)) if (0.0..SCREEN_KEPT_MS).contains(&(now - at)) => screen,
            _ => {
                let screen = Self::measure();
                SCREEN.set(Some((now, screen)));
                screen
            }
        }
    }

    fn measure() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(w) = web_sys::window() {
                let width = w
                    .inner_width()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1920.0);
                let rem_css = w
                    .document()
                    .and_then(|d| d.document_element())
                    .and_then(|el| w.get_computed_style(&el).ok().flatten())
                    .and_then(|cs| cs.get_property_value("font-size").ok())
                    .and_then(|v| v.trim_end_matches("px").parse::<f64>().ok())
                    .filter(|px| *px > 0.0);
                return Self {
                    width_css: width,
                    pixel_ratio: lumara_platform::perf::drawn_pixel_ratio(&w),
                    rem_css,
                };
            }
        }
        Self {
            width_css: 1920.0,
            pixel_ratio: 1.0,
            rem_css: None,
        }
    }

    /// CSS pixels per `rem`: the measured root font size, or the TV formula
    /// (1rem = 1.25vw × text scale) when it couldn't be read.
    pub fn rem_px(&self, text_scale: f64) -> f64 {
        self.rem_css.unwrap_or(self.width_css * 0.0125 * text_scale)
    }
}

/// How much a card grows while it has focus, at most (`--lm-focus-scale`). Its
/// picture is the one being looked at, so it has the pixels for that size.
const FOCUS_SCALE: f64 = 1.07;

/// Physical width to request for an element `width_rem` wide.
pub fn request_width(width_rem: f64, screen: Screen, text_scale: f64) -> u32 {
    bucket((width_rem * screen.rem_px(text_scale) * screen.pixel_ratio * FOCUS_SCALE).ceil() as u32)
}

/// Physical width to request for art that spans the whole screen (hero and
/// title-page backdrops): the viewport times the pixel ratio. Sizing these in
/// rem undershoots wide monitors (1440p, 4K at 100%), where the backdrop is
/// drawn 2-3x wider than a rem-based request, and overshoots phones.
/// `zoom` is how much the art grows while it's on screen (1.1 for the slow
/// drift of the cinematic motion tiers).
pub fn full_width_request(screen: Screen, zoom: f64) -> u32 {
    bucket((screen.width_css * screen.pixel_ratio * zoom).ceil() as u32)
}

fn bucket(px: u32) -> u32 {
    BUCKETS
        .iter()
        .copied()
        .find(|b| *b >= px)
        .unwrap_or(BUCKETS[BUCKETS.len() - 1])
}

/// Decodes a BlurHash into a tiny BMP `data:` URL for use as a CSS background.
///
/// Returns `None` for an invalid hash (the card then shows the plain skeleton
/// colour). `aspect` is width / height of the slot (2:3 poster ≈ 0.667).
pub fn placeholder_data_url(hash: &str, aspect: f64) -> Option<String> {
    if let Some(hit) = PLACEHOLDERS.with(|c| c.borrow().get(hash).cloned()) {
        return Some(hit);
    }
    // A handful of pixels is all a blur needs; more only costs decode time.
    let (w, h) = if aspect >= 1.0 {
        (32u32, (32.0 / aspect).round().max(4.0) as u32)
    } else {
        ((24.0 * aspect).round().max(4.0) as u32, 24u32)
    };
    let rgb = crate::blur::decode(hash, w as usize, h as usize)?;
    let url = format!("data:image/bmp;base64,{}", base64(&bmp(w, h, &rgb)));
    PLACEHOLDERS.with(|c| {
        let mut c = c.borrow_mut();
        // Keep memory bounded on TVs: a simple wipe is enough at this size.
        if c.len() > 800 {
            c.clear();
        }
        c.insert(hash.to_string(), url.clone());
    });
    Some(url)
}

/// Encodes RGB pixels as a 24-bit bottom-up BMP (supported by every browser,
/// trivial to write, no compression library needed for a few hundred bytes).
fn bmp(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            let (r, g, b) = (
                rgb.get(i).copied().unwrap_or(0),
                rgb.get(i + 1).copied().unwrap_or(0),
                rgb.get(i + 2).copied().unwrap_or(0),
            );
            out.extend_from_slice(&[b, g, r]);
        }
        while out.len() - start < row as usize {
            out.push(0);
        }
    }
    out
}

/// Standard base64 (no dependency needed for this one use).
fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_width_art_follows_the_screen() {
        let at = |w: f64, r: f64| {
            full_width_request(
                Screen {
                    width_css: w,
                    pixel_ratio: r,
                    rem_css: Some(24.0),
                },
                1.0,
            )
        };
        let drifting = Screen {
            width_css: 1920.0,
            pixel_ratio: 1.0,
            rem_css: Some(24.0),
        };
        assert_eq!(full_width_request(drifting, 1.1), 2560);
        assert_eq!(at(1920.0, 1.0), 1920); // 1080p TV or desktop
        assert_eq!(at(2560.0, 1.0), 2560); // 1440p monitor at 100%
        assert_eq!(at(3840.0, 1.0), 3840); // 4K monitor at 100%
        assert_eq!(at(1920.0, 2.0), 3840); // 4K at 200%
        assert_eq!(at(390.0, 2.0), 1080); // phone
        assert_eq!(at(7680.0, 1.0), 3840); // capped at 4K
    }

    #[test]
    fn widths_snap_to_buckets() {
        let tv = Screen {
            width_css: 1920.0,
            pixel_ratio: 1.0,
            rem_css: None,
        };
        // 9rem poster at 24px/rem = 216px → 240 bucket.
        assert_eq!(request_width(9.0, tv, 1.0), 240);
        let phone = Screen {
            width_css: 400.0,
            pixel_ratio: 3.0,
            rem_css: None,
        };
        assert_eq!(request_width(9.0, phone, 1.0), 180);
        // Anything larger than the biggest bucket asks for the biggest.
        assert_eq!(request_width(500.0, tv, 1.0), 3840);
        // A phone with a measured 16px rem: 9rem × 16 × 3 = 432 → 540 bucket.
        let measured = Screen {
            rem_css: Some(16.0),
            ..phone
        };
        assert_eq!(request_width(9.0, measured, 1.0), 540);
    }

    #[test]
    fn decodes_blurhash_to_bmp_data_url() {
        let url = placeholder_data_url("LEHV6nWB2yk8pyo0adR*.7kCMdnj", 2.0 / 3.0).unwrap();
        assert!(url.starts_with("data:image/bmp;base64,Qk"));
        assert!(placeholder_data_url("not a hash", 1.0).is_none());
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"f"), "Zg==");
    }
}
