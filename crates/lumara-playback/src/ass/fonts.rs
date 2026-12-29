//! Reading the names inside a font file.
//!
//! Anime releases attach the fonts their subtitles use to the MKV. A script
//! asks for a font by family name ("Gandhi Sans"), but an attachment is just
//! a file ("gandhisans-bold.otf"), so to register it with the browser under
//! the right name we read the font's own `name` table. Only the few bytes
//! needed are read, through a callback, so the player never copies whole
//! fonts (often several MB each) into WebAssembly memory.
//!
//! Format reference: the OpenType spec,
//! <https://learn.microsoft.com/en-us/typography/opentype/spec/name>,
//! `.../otff` (table directory), `.../os2` and `.../head`.

/// What a font file says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontInfo {
    /// Every name a script might use for it: family, typographic family and
    /// full name, in all languages the file carries (libass matches any of
    /// them, and Japanese fonts are often named in Japanese).
    pub names: Vec<String>,
    /// CSS weight (100 to 900).
    pub weight: u16,
    /// An italic face.
    pub italic: bool,
}

impl FontInfo {
    /// The font's names that the script asks for (`wanted` lower-cased,
    /// from [`super::Script::font_names`]); empty when it isn't used.
    pub fn wanted_names<'a>(&'a self, wanted: &'a [String]) -> impl Iterator<Item = &'a str> {
        self.names
            .iter()
            .filter(|n| wanted.iter().any(|w| *w == n.to_lowercase()))
            .map(String::as_str)
    }
}

/// Font files are at most this large in practice; anything past it is
/// treated as a broken table offset rather than read.
const MAX_TABLE: usize = 1 << 20;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

/// Reads a font's names and style. `read(offset, len)` returns those bytes
/// of the file, or None past its end. Collections (`.ttc`) give the first
/// font's details, which is the face browsers load from them.
pub fn read_font(read: &dyn Fn(usize, usize) -> Option<Vec<u8>>) -> Option<FontInfo> {
    let head = read(0, 16)?;
    let base = if head.get(0..4)? == b"ttcf" {
        u32_at(&head, 12)? as usize
    } else {
        0
    };
    let dir = read(base, 12)?;
    let count = usize::from(u16_at(&dir, 4)?);
    let records = read(base + 12, count * 16)?;
    let mut tables = std::collections::HashMap::new();
    for i in 0..count {
        let r = i * 16;
        let tag: [u8; 4] = records.get(r..r + 4)?.try_into().ok()?;
        let offset = u32_at(&records, r + 8)? as usize;
        let len = u32_at(&records, r + 12)? as usize;
        tables.insert(tag, (offset, len));
    }

    let &(name_at, name_len) = tables.get(b"name")?;
    if name_len > MAX_TABLE {
        return None;
    }
    let names = names(&read(name_at, name_len)?);
    if names.is_empty() {
        return None;
    }

    // Weight and italic from OS/2, with head's flags when OS/2 is missing.
    let os2 = tables.get(b"OS/2").and_then(|&(at, _)| read(at, 64));
    let mac_style = tables
        .get(b"head")
        .and_then(|&(at, _)| read(at, 46))
        .and_then(|h| u16_at(&h, 44))
        .unwrap_or(0);
    let weight = os2
        .as_ref()
        .and_then(|b| u16_at(b, 4))
        .filter(|w| (1..=1000).contains(w))
        .map(|w| (w.clamp(100, 900) + 50) / 100 * 100)
        .unwrap_or(if mac_style & 1 != 0 { 700 } else { 400 });
    let italic = os2
        .as_ref()
        .and_then(|b| u16_at(b, 62))
        .map_or(mac_style & 2 != 0, |sel| sel & 1 != 0);
    Some(FontInfo {
        names,
        weight: weight.min(900),
        italic,
    })
}

/// Family (1), full (4) and typographic family (16) names from a `name`
/// table, de-duplicated ignoring case.
fn names(t: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (Some(count), Some(strings)) = (u16_at(t, 2), u16_at(t, 4)) else {
        return out;
    };
    for i in 0..usize::from(count) {
        let r = 6 + i * 12;
        let (Some(platform), Some(encoding), Some(id), Some(len), Some(off)) = (
            u16_at(t, r),
            u16_at(t, r + 2),
            u16_at(t, r + 6),
            u16_at(t, r + 8),
            u16_at(t, r + 10),
        ) else {
            break;
        };
        if !matches!(id, 1 | 4 | 16) {
            continue;
        }
        let start = usize::from(strings) + usize::from(off);
        let Some(bytes) = t.get(start..start + usize::from(len)) else {
            continue;
        };
        let text = match (platform, encoding) {
            // Unicode and Windows platforms store UTF-16 big-endian.
            (0, _) | (3, 0 | 1 | 10) => {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            // Mac Roman: ASCII names read correctly as Latin-1.
            (1, 0) => bytes.iter().map(|&b| char::from(b)).collect(),
            _ => continue,
        };
        let text = text.trim().to_string();
        if !text.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&text)) {
            out.push(text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal font with a name table and optionally OS/2.
    fn font(names: &[(u16, u16, u16, &str)], weight: u16, italic: bool) -> Vec<u8> {
        // name table: format 0, records, then UTF-16BE strings.
        let mut strings = Vec::new();
        let mut recs = Vec::new();
        for &(platform, encoding, id, text) in names {
            let bytes: Vec<u8> = if platform == 1 {
                text.bytes().collect()
            } else {
                text.encode_utf16().flat_map(u16::to_be_bytes).collect()
            };
            for v in [
                platform,
                encoding,
                0x409,
                id,
                bytes.len() as u16,
                strings.len() as u16,
            ] {
                recs.extend_from_slice(&v.to_be_bytes());
            }
            strings.extend(bytes);
        }
        let mut name = Vec::new();
        for v in [0u16, names.len() as u16, (6 + recs.len()) as u16] {
            name.extend_from_slice(&v.to_be_bytes());
        }
        name.extend(recs);
        name.extend(strings);
        let mut os2 = vec![0u8; 64];
        os2[4..6].copy_from_slice(&weight.to_be_bytes());
        os2[62..64].copy_from_slice(&u16::from(italic).to_be_bytes());

        let tables: [(&[u8; 4], &Vec<u8>); 2] = [(b"OS/2", &os2), (b"name", &name)];
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        let mut at = 12 + tables.len() * 16;
        let mut body = Vec::new();
        for (tag, data) in tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&(at as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            at += data.len();
            body.extend_from_slice(data);
        }
        out.extend(body);
        out
    }

    fn info(bytes: &[u8]) -> Option<FontInfo> {
        read_font(&|at, len| bytes.get(at..at + len).map(<[u8]>::to_vec))
    }

    #[test]
    fn reads_names_weight_and_italic() {
        let f = font(
            &[
                (3, 1, 1, "Gandhi Sans"),
                (3, 1, 4, "Gandhi Sans Bold Italic"),
                (1, 0, 1, "Gandhi Sans"),
                (3, 1, 2, "Bold Italic"),
                (3, 1, 16, "ガンジー"),
            ],
            700,
            true,
        );
        let i = info(&f).unwrap();
        assert_eq!(
            i.names,
            vec!["Gandhi Sans", "Gandhi Sans Bold Italic", "ガンジー"],
            "duplicates and the subfamily name are left out"
        );
        assert_eq!(i.weight, 700);
        assert!(i.italic);
        let wanted = ["gandhi sans bold italic".to_string(), "arial".to_string()];
        assert_eq!(
            i.wanted_names(&wanted).collect::<Vec<_>>(),
            vec!["Gandhi Sans Bold Italic"]
        );
        assert_eq!(i.wanted_names(&["arial".to_string()]).count(), 0);
    }

    #[test]
    fn odd_weights_round_to_css_steps() {
        let f = font(&[(3, 1, 1, "X")], 350, false);
        assert_eq!(info(&f).unwrap().weight, 400);
    }

    #[test]
    fn collections_use_the_first_font() {
        let inner = font(&[(3, 1, 1, "Inner")], 400, false);
        // ttcf header pointing at the font 16 bytes in; the font's own
        // offsets are absolute, so shift them by 16.
        let mut f = b"ttcf".to_vec();
        f.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 16]);
        let mut shifted = inner.clone();
        for t in 0..2 {
            let at = 12 + t * 16 + 8;
            let v = u32::from_be_bytes(shifted[at..at + 4].try_into().unwrap()) + 16;
            shifted[at..at + 4].copy_from_slice(&v.to_be_bytes());
        }
        f.extend(shifted);
        assert_eq!(info(&f).unwrap().names, vec!["Inner"]);
    }

    #[test]
    fn garbage_is_none() {
        assert_eq!(info(b"not a font at all"), None);
        assert_eq!(info(&[]), None);
    }
}
