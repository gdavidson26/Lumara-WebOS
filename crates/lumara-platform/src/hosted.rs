//! Hosted mode: Lumara Web served by the Lumara Companion plugin.
//!
//! When the plugin serves Lumara Web it adds
//! `<meta name="lumara-server" content="/base">` to the page, where the
//! content is the server's base URL (often empty). The app then already knows
//! its server: the page's own origin plus that base. Connect is skipped, and
//! the browser can switch back to the standard Jellyfin web app.
//!
//! Outside a browser, or on a page without the tag (TV packages, the dev
//! server), [`hosted_server`] returns `None` and the app works as usual.

/// Cookie the plugin reads to decide which web app opens in Replace mode.
/// The name and values are shared with the plugin's `WebModeDecider`.
pub const CHOICE_COOKIE: &str = "lumara-ui";

/// The server that is hosting this copy of Lumara Web.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedServer {
    /// Full server address, e.g. `https://media.example.com/jellyfin`.
    pub address: String,
    /// The server's base URL ("" or `/name`), for building links back to it.
    pub base_path: String,
}

impl HostedServer {
    /// Where the standard Jellyfin web app lives on this server.
    pub fn standard_app_path(&self) -> String {
        format!("{}/web/", self.base_path)
    }
}

/// Builds the hosted server from the page origin and the meta tag's content.
///
/// Returns `None` for anything that isn't a plain path made of URL-safe
/// characters, so a tampered tag can't send the app somewhere else
/// (`//evil.example` would otherwise read as a different host).
pub fn from_parts(origin: &str, base: &str) -> Option<HostedServer> {
    let base = base.trim().trim_end_matches('/');
    let ok_char = |c: char| c.is_ascii_alphanumeric() || "-._~/".contains(c);
    if !(origin.starts_with("http://") || origin.starts_with("https://")) {
        return None;
    }
    if !base.is_empty()
        && (!base.starts_with('/') || base.starts_with("//") || !base.chars().all(ok_char))
    {
        return None;
    }
    Some(HostedServer {
        address: format!("{}{}", origin.trim_end_matches('/'), base),
        base_path: base.to_string(),
    })
}

/// The hosting server, if this page was served by the Companion plugin.
pub fn hosted_server() -> Option<HostedServer> {
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window()?;
        let doc = window.document()?;
        let meta = doc.query_selector("meta[name=\"lumara-server\"]").ok()??;
        let base = meta.get_attribute("content").unwrap_or_default();
        let origin = window.location().origin().ok()?;
        from_parts(&origin, &base)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// The Quick Connect code in a page address's fragment
/// (`#/quickconnect?code=350218`, the form Jellyfin's own web app uses too).
/// Anything but a short run of digits is ignored.
pub fn quick_connect_code(fragment: &str) -> Option<&str> {
    let code = fragment.strip_prefix("#/quickconnect?code=")?;
    let plain = (1..=12).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit());
    plain.then_some(code)
}

/// The code another device's QR code opened this page with, if any.
///
/// Also takes it out of the address bar, so reloading or bookmarking the page
/// opens plain Lumara instead of asking about an expired code again.
pub fn take_quick_connect_code() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        hosted_server()?;
        let window = web_sys::window()?;
        let location = window.location();
        let code = quick_connect_code(&location.hash().ok()?)?.to_string();
        if let (Ok(history), Ok(path)) = (window.history(), location.pathname()) {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
        }
        Some(code)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Switches this browser to the standard Jellyfin web app and goes there.
///
/// In Replace mode the cookie makes the server keep opening the standard app
/// in this browser; its page gets a "Back to Lumara" button. In Side-by-side
/// mode the cookie is ignored and this is just a link.
///
/// `always` decides how long the choice lasts. `false` (the sign-in and
/// Accounts buttons) sets a session cookie that ends when the browser closes:
/// a single click there, by anyone using the browser, used to keep it on the
/// standard app for a year, which looked like Lumara "turning itself off".
/// `true` is the deliberate Settings > About choice and lasts a year.
pub fn open_standard_app(server: &HostedServer, always: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let Some(window) = web_sys::window() else {
            return;
        };
        if let Some(doc) = window
            .document()
            .and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok())
        {
            let path = if server.base_path.is_empty() {
                "/"
            } else {
                server.base_path.as_str()
            };
            let lifetime = if always { "; max-age=31536000" } else { "" };
            let _ = doc.set_cookie(&format!(
                "{CHOICE_COOKIE}=stock; path={path}{lifetime}; samesite=lax"
            ));
        }
        let _ = window.location().set_href(&server.standard_app_path());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (server, always);
    }
}

/// Opens an address of the user's own server in a new browser tab (the
/// standard Jellyfin dashboard, for admin pages Lumara doesn't have yet).
/// `noopener` so the new page can't reach back into Lumara's window. Does
/// nothing off the web.
pub fn open_in_new_tab(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window() {
            let _ = window.open_with_url_and_target_and_features(url, "_blank", "noopener");
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = url;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_prefixed_servers() {
        let s = from_parts("https://media.example.com", "").unwrap();
        assert_eq!(s.address, "https://media.example.com");
        assert_eq!(s.standard_app_path(), "/web/");

        let s = from_parts("http://192.168.1.20:8096", "/jellyfin/").unwrap();
        assert_eq!(s.address, "http://192.168.1.20:8096/jellyfin");
        assert_eq!(s.base_path, "/jellyfin");
        assert_eq!(s.standard_app_path(), "/jellyfin/web/");
    }

    #[test]
    fn quick_connect_codes_are_digits_only() {
        assert_eq!(
            quick_connect_code("#/quickconnect?code=000123"),
            Some("000123")
        );
        for other in [
            "",
            "#/home",
            "#/quickconnect",
            "#/quickconnect?code=",
            "#/quickconnect?code=12a",
            "#/quickconnect?code=123&x=1",
            "#/quickconnect?code=1234567890123",
        ] {
            assert_eq!(quick_connect_code(other), None, "{other}");
        }
    }

    #[test]
    fn tampered_tags_are_ignored() {
        for base in [
            "//evil.example",
            "jellyfin",
            "/a b",
            "/a?x=1",
            "/a#x",
            "/a\"b",
            "/a\\b",
        ] {
            assert!(
                from_parts("https://media.example.com", base).is_none(),
                "{base}"
            );
        }
        assert!(from_parts("file://", "").is_none());
        assert!(from_parts("null", "").is_none());
    }
}
