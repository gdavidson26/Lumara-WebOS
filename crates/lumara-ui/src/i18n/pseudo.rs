//! Pseudo-language for UI review (dev builds only).
//!
//! With `lumara.dev.pseudo` = `1` in local storage, every catalog string is
//! shown accented, about 40% longer and wrapped in brackets: "Settings" becomes
//! "[Šéttíñgš ·····]". Real translations (German, French) often run 30-40%
//! longer than English, so this finds labels that would be cut off or overlap
//! before any translation exists. A missing closing bracket on screen means the
//! text was clipped. `{n}`-style placeholders are kept as they are so counts
//! still fill in.

use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Read once: switching needs a reload, like a real language change.
    static ON: bool = lumara_platform::storage::default_store()
        .get("lumara.dev.pseudo")
        .is_some_and(|v| v == "1");
    /// Each catalog string is transformed once and kept for the session (the
    /// catalog is a fixed set, so this can't grow without bound).
    static CACHE: RefCell<HashMap<&'static str, &'static str>> = RefCell::new(HashMap::new());
}

/// Whether the pseudo-language is switched on.
pub fn on() -> bool {
    ON.with(|on| *on)
}

/// The pseudo-language form of a catalog string.
pub fn of(text: &'static str) -> &'static str {
    CACHE.with(|cache| {
        *cache
            .borrow_mut()
            .entry(text)
            // Leaked on purpose: `t` returns `&'static str`, and the catalog is finite.
            .or_insert_with(|| Box::leak(transform(text).into_boxed_str()))
    })
}

/// Accents letters (outside `{placeholders}`), pads to about 140% length and
/// brackets the result.
pub fn transform(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut in_placeholder = false;
    let mut letters = 0usize;
    for c in text.chars() {
        match c {
            '{' => in_placeholder = true,
            '}' => in_placeholder = false,
            _ => {}
        }
        if c.is_alphabetic() {
            letters += 1;
        }
        out.push(if in_placeholder { c } else { accent(c) });
    }
    let pad = (letters * 2).div_ceil(5); // 40% of the letters
    if pad > 0 {
        out.push(' ');
        out.extend(std::iter::repeat_n('·', pad));
    }
    format!("[{out}]")
}

fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'c' => 'ç',
        'e' => 'é',
        'i' => 'í',
        'n' => 'ñ',
        'o' => 'ö',
        's' => 'š',
        'u' => 'ü',
        'y' => 'ý',
        'A' => 'Å',
        'C' => 'Ç',
        'E' => 'É',
        'I' => 'Í',
        'N' => 'Ñ',
        'O' => 'Ö',
        'S' => 'Š',
        'U' => 'Ü',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_text_is_longer_bracketed_and_keeps_placeholders() {
        assert_eq!(transform("Settings"), "[Šéttíñgš ····]");
        let counted = transform("{n} titles");
        assert!(counted.starts_with("[{n} títléš"), "{counted}");
        assert!(counted.replace("{n}", "3").contains('3'));
        assert_eq!(transform(""), "[]");
        // Roughly 40% longer than the original.
        let long = "Plays files as-is and never asks the server to convert video.";
        assert!(transform(long).chars().count() as f32 >= long.chars().count() as f32 * 1.3);
    }
}
