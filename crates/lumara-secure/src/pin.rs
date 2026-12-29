//! The device PIN that guards kid profiles.
//!
//! Jellyfin 10.9+ has no server-side PIN, so the PIN lives on the device and
//! protects only what's on the device: switching away from a kid profile to
//! another saved account, opening Settings, Requests or the Server screen, and
//! signing out. Content limits are the server's job (Jellyfin's parental
//! controls on the kid's account); this lock never replaces them.
//!
//! What's stored is a salted PBKDF2-HMAC-SHA256 hash, never the PIN. A short
//! numeric PIN can't resist someone who copies the browser's storage and tries
//! every combination, so the hash only keeps the PIN from being read at a
//! glance; the real protection against guessing at the screen is the back-off
//! after wrong tries ([`wait_after`]), which survives a reload because the
//! failure count is stored with the hash.

use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

/// Shortest PIN.
pub const MIN_LEN: usize = 4;
/// Longest PIN.
pub const MAX_LEN: usize = 8;
/// PBKDF2 rounds. Kept low enough for a 2020 TV's WebAssembly to check a PIN
/// in well under a second (around 10 ms on a desktop); more rounds would add
/// little against an offline search of at most 10^8 PINs anyway (see the
/// module notes).
pub const ITERATIONS: u32 = 10_000;
/// Wrong tries allowed before the first wait.
pub const FREE_TRIES: u32 = 5;

/// Whether `pin` is acceptable: 4 to 8 digits (0-9) and nothing else.
pub fn valid_pin(pin: &str) -> bool {
    (MIN_LEN..=MAX_LEN).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// The stored hash of `pin` with `salt`.
pub fn hash_pin(pin: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(pin.as_bytes(), salt, iterations.max(1), &mut out);
    out
}

/// Whether `pin` matches `expected`, compared in constant time so the time a
/// wrong guess takes says nothing about how close it was.
pub fn verify_pin(pin: &str, salt: &[u8], iterations: u32, expected: &[u8]) -> bool {
    let got = hash_pin(pin, salt, iterations);
    if expected.len() != got.len() {
        return false;
    }
    got.iter()
        .zip(expected)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// Seconds to wait before the next try after `failures` wrong tries in a row:
/// none for the first [`FREE_TRIES`], then 30 s, doubling up to 15 minutes.
pub fn wait_after(failures: u32) -> u64 {
    if failures < FREE_TRIES {
        return 0;
    }
    let steps = (failures - FREE_TRIES).min(5);
    (30u64 << steps).min(15 * 60)
}

/// Lowercase hex of `bytes` (how salts and hashes are stored).
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes from lowercase or uppercase hex, or `None` if it isn't hex.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_short_digit_strings_are_pins() {
        assert!(valid_pin("0000"));
        assert!(valid_pin("12345678"));
        assert!(!valid_pin("123"));
        assert!(!valid_pin("123456789"));
        assert!(!valid_pin("12a4"));
        assert!(!valid_pin("１２３４")); // full-width digits
        assert!(!valid_pin(""));
    }

    #[test]
    fn the_right_pin_matches_and_others_dont() {
        let salt = b"0123456789abcdef";
        let stored = hash_pin("2468", salt, 1000);
        assert!(verify_pin("2468", salt, 1000, &stored));
        assert!(!verify_pin("2469", salt, 1000, &stored));
        assert!(!verify_pin("2468", b"another salt....", 1000, &stored));
        assert!(!verify_pin("2468", salt, 1000, &stored[..31]));
        // Same PIN, different salt: different hash.
        assert_ne!(stored, hash_pin("2468", b"fedcba9876543210", 1000));
    }

    #[test]
    fn known_pbkdf2_vector() {
        // RFC 7914 section 11, PBKDF2-HMAC-SHA256 ("passwd", "salt", c = 1), first 32 bytes.
        let out = hash_pin("passwd", b"salt", 1);
        assert_eq!(
            to_hex(&out),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
        );
    }

    #[test]
    fn waits_grow_after_the_free_tries() {
        assert_eq!(wait_after(0), 0);
        assert_eq!(wait_after(4), 0);
        assert_eq!(wait_after(5), 30);
        assert_eq!(wait_after(6), 60);
        assert_eq!(wait_after(9), 480);
        assert_eq!(wait_after(10), 900);
        assert_eq!(wait_after(50), 900);
    }

    #[test]
    fn hex_round_trips() {
        let b = [0u8, 15, 16, 255];
        assert_eq!(to_hex(&b), "000f10ff");
        assert_eq!(from_hex("000F10ff").as_deref(), Some(&b[..]));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
    }
}
