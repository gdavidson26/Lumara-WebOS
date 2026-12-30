//! The QR code beside a Quick Connect code, so a phone can approve a TV
//! without anyone typing six digits.
//!
//! The code is drawn on the device. It holds the address of the person's own
//! server and the short-lived Quick Connect code that is on screen next to it,
//! nothing else.

use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};
use url::{Host, Url};

/// Quiet space around the pattern, in modules. The standard asks for four.
const QUIET: i32 = 4;

/// Largest version worth drawing (57 modules a side). Beyond it the squares
/// get too small for a phone to read from the sofa.
const MAX_VERSION: u8 = 10;

/// A QR code as one SVG path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrPath {
    /// Side of the square `viewBox`, quiet space included.
    pub size: i32,
    /// Path data: one filled rectangle per run of dark modules in a row.
    pub path: String,
}

/// The page that approves `code`, on the web app this server gives people.
///
/// On a server without Lumara Web that's the standard Jellyfin app's own Quick
/// Connect screen, which reads the code from its address. Where Lumara Web is
/// the web app, `qc=1` tells the Companion plugin to open Lumara, which has the
/// same screen (`crate::approve`). `stock=1` is for plugins older than that
/// (up to the first 1.4.0): their Lumara Web can't read the code, so they get the
/// standard app.
///
/// `None` when a phone couldn't open the address (this device's own loopback
/// name) or the code isn't the plain digits Jellyfin hands out.
pub fn quick_connect_link(server: &Url, code: &str) -> Option<String> {
    let loopback = match server.host()? {
        Host::Domain(d) => d.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    if loopback || code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = server.as_str().trim_end_matches('/');
    Some(format!(
        "{base}/web/?stock=1&qc=1#/quickconnect?code={code}"
    ))
}

/// Draws `text`, or `None` if it's too long to scan comfortably.
pub fn draw(text: &str) -> Option<QrPath> {
    let qr = QrCode::encode_segments_advanced(
        &QrSegment::make_segments(text),
        QrCodeEcc::Medium,
        Version::MIN,
        Version::new(MAX_VERSION),
        None,
        true,
    )
    .ok()?;
    let mut path = String::new();
    for y in 0..qr.size() {
        let mut x = 0;
        while x < qr.size() {
            let from = x;
            while x < qr.size() && qr.get_module(x, y) {
                x += 1;
            }
            let run = x - from;
            if run > 0 {
                path.push_str(&format!("M{} {}h{run}v1h-{run}z", from + QUIET, y + QUIET));
            }
            x += 1;
        }
    }
    Some(QrPath {
        size: qr.size() + 2 * QUIET,
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn link_keeps_the_base_path_and_works_with_any_plugin() {
        assert_eq!(
            quick_connect_link(&url("http://192.168.1.20:8096/"), "350218").as_deref(),
            Some("http://192.168.1.20:8096/web/?stock=1&qc=1#/quickconnect?code=350218")
        );
        assert_eq!(
            quick_connect_link(&url("https://media.example.com/jellyfin"), "000001").as_deref(),
            Some("https://media.example.com/jellyfin/web/?stock=1&qc=1#/quickconnect?code=000001")
        );
    }

    #[test]
    fn no_link_a_phone_could_not_use() {
        for server in [
            "http://localhost:8096",
            "http://127.0.0.1:8096",
            "http://[::1]:8096",
        ] {
            assert_eq!(quick_connect_link(&url(server), "350218"), None, "{server}");
        }
        for code in ["", "12 34", "12&userId=x"] {
            assert_eq!(
                quick_connect_link(&url("http://nas:8096"), code),
                None,
                "{code}"
            );
        }
    }

    #[test]
    fn draws_the_finder_patterns_inside_the_quiet_space() {
        let qr =
            draw("http://192.168.1.20:8096/web/?stock=1&qc=1#/quickconnect?code=350218").unwrap();
        // Version 5 at least for 68 characters; always 17 + 4 x version + 8.
        assert_eq!((qr.size - 8 - 17) % 4, 0);
        // The top row starts with a finder pattern: seven dark modules.
        assert!(qr.path.starts_with("M4 4h7v1h-7z"), "{}", &qr.path[..20]);
        // Nothing is drawn in the quiet space.
        assert!(!qr.path.contains("M3 ") && !qr.path.contains(" 3h"));
    }

    #[test]
    fn too_long_is_not_drawn() {
        assert!(draw(&"x".repeat(200)).is_some());
        assert!(draw(&"x".repeat(400)).is_none());
    }
}
