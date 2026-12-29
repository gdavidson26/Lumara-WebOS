//! # BlurHash decoder for slow TVs
//!
//! Turns the short BlurHash text Jellyfin sends with each picture into the few
//! hundred pixels shown until the real one arrives.
//!
//! **Why not the `blurhash` crate:** it works in `f32` and multiplies every
//! colour component by both cosines for every pixel. The LG app is the WASM
//! module translated to JavaScript, where each `f32` step is a `Math.fround`
//! call, so a Home screen of 53 cards spent about 3 s here on a 2020 LG TV.
//! This version works in `f64` (JavaScript's own number type) and folds the
//! vertical cosines in once per line, about a seventh of the arithmetic.
//! The crate stays as a dev-dependency: tests compare the two pictures.
//!
//! Format: <https://github.com/woltapp/blurhash/blob/master/Algorithm.md>

use std::f64::consts::PI;

/// Digits of the format's base 83, in order.
const DIGITS: &[u8; 83] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";

/// Steps in the linear light → sRGB table. They are spaced by square root,
/// close to the sRGB curve itself, so 512 of them stay within one level.
const STEPS: usize = 512;

thread_local! {
    /// Built once: `powf` is far too slow to call per pixel on a TV.
    static SRGB: [u8; STEPS + 1] = std::array::from_fn(|i| {
        let root = i as f64 / STEPS as f64;
        to_srgb(root * root)
    });
}

/// Linear light (0 to 1) to an sRGB level (0 to 255).
fn to_srgb(v: f64) -> u8 {
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    // `as` saturates, so a rounding error can't wrap around.
    (s * 255.0 + 0.5) as u8
}

/// An sRGB level (0 to 255) to linear light (0 to 1).
fn to_linear(level: u32) -> f64 {
    let s = f64::from(level) / 255.0;
    if s <= 0.040_45 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Reads a base 83 number; `None` when a character isn't one of the digits.
fn number(text: &[u8]) -> Option<u32> {
    text.iter().try_fold(0u32, |n, c| {
        let digit = DIGITS.iter().position(|d| d == c)?;
        Some(n * 83 + digit as u32)
    })
}

/// Cosines for `size` pixels × `parts` components, one pixel after another.
fn cosines(size: usize, parts: usize) -> Vec<f64> {
    (0..size * parts)
        .map(|n| ((n / parts) as f64 * (n % parts) as f64 * PI / size as f64).cos())
        .collect()
}

/// Decodes `hash` to `width` × `height` RGB pixels, top line first, three
/// bytes each. `None` when the text isn't a valid BlurHash (it comes from the
/// server, so nothing about it is assumed).
pub fn decode(hash: &str, width: usize, height: usize) -> Option<Vec<u8>> {
    let text = hash.as_bytes();
    let size = number(text.get(..1)?)? as usize;
    let (nx, ny) = (size % 9 + 1, size / 9 + 1);
    if text.len() != 4 + 2 * nx * ny {
        return None;
    }
    let strongest = f64::from(number(&text[1..2])? + 1) / 166.0;
    let average = number(&text[2..6])?;
    let mut colors = Vec::with_capacity(nx * ny);
    colors.push([16, 8, 0].map(|shift| to_linear((average >> shift) & 255)));
    for pair in text[6..].chunks(2) {
        let v = number(pair)?;
        colors.push([v / 361, v / 19 % 19, v % 19].map(|q| {
            let q = (f64::from(q) - 9.0) / 9.0;
            q * q.abs() * strongest
        }));
    }

    let (across, down) = (cosines(width, nx), cosines(height, ny));
    let mut out = Vec::with_capacity(width * height * 3);
    let mut line = vec![[0.0f64; 3]; nx];
    SRGB.with(|srgb| {
        for down in down.chunks(ny) {
            // The vertical half is the same for the whole line.
            for (i, sum) in line.iter_mut().enumerate() {
                *sum = [0.0; 3];
                for (j, cos) in down.iter().enumerate() {
                    let color = &colors[j * nx + i];
                    for c in 0..3 {
                        sum[c] += color[c] * cos;
                    }
                }
            }
            for across in across.chunks(nx) {
                let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
                for (cos, sum) in across.iter().zip(&line) {
                    r += sum[0] * cos;
                    g += sum[1] * cos;
                    b += sum[2] * cos;
                }
                for v in [r, g, b] {
                    let step = v.clamp(0.0, 1.0).sqrt() * STEPS as f64 + 0.5;
                    out.push(srgb[(step as usize).min(STEPS)]);
                }
            }
        }
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_decoder() {
        // Different component counts, a portrait and a landscape slot.
        for hash in [
            "LEHV6nWB2yk8pyo0adR*.7kCMdnj",
            "LGF5]+Yk^6#M@-5c,1J5@[or[Q6.",
            "00TI:j",
        ] {
            for (w, h) in [(16, 24), (32, 18)] {
                let ours = decode(hash, w, h).unwrap();
                let theirs = blurhash::decode(hash, w as u32, h as u32, 1.0).unwrap();
                assert_eq!(ours.len(), w * h * 3);
                for (i, px) in theirs.chunks(4).enumerate() {
                    for c in 0..3 {
                        let off = i32::from(ours[i * 3 + c]) - i32::from(px[c]);
                        // The crate's own table is coarse in the darkest tones.
                        assert!(off.abs() <= 6, "{hash} pixel {i} color {c}: {off}");
                    }
                }
            }
        }
    }

    #[test]
    fn refuses_text_that_is_not_a_blurhash() {
        for bad in [
            "",
            "L",
            "LEHV6nWB",
            "not a hash",
            "LEHV6nWB2yk8pyo0adR*.7kCMd\u{e9}",
            "~~~~~~",
        ] {
            assert!(decode(bad, 16, 24).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_color_table_stays_within_one_level() {
        SRGB.with(|t| {
            for i in 0..=10_000 {
                let v = f64::from(i) / 10_000.0;
                let step = (v.sqrt() * STEPS as f64 + 0.5) as usize;
                assert!(
                    (i32::from(t[step]) - i32::from(to_srgb(v))).abs() <= 1,
                    "{v}"
                );
            }
        });
    }
}
