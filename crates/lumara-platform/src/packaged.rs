//! Packaged mode: the app's files sit inside a TV package, not on a web server.
//!
//! The TV shell (`crates/lumara-app/tv/index.html`) carries
//! `<meta name="lumara-shell" content="packaged">`. Two things differ there:
//!
//! - **Paths.** Dioxus' `asset!()` addresses are absolute (`/assets/...`) and
//!   hashed by the `dx` CLI. TV bundles are built without `dx`, so those names
//!   don't exist, and on a `file://` page `/assets` would be the root of the
//!   TV's disk. Packaged builds use fixed names relative to `index.html`,
//!   copied there by `cargo xtask web-tv`.
//! - **Scripts.** Chromium refuses `import()` and file-based workers on
//!   `file://`, so player libraries load as classic scripts (see
//!   [`crate::player::PlayerLibrary`]). LG staff confirm this for packaged apps:
//!   <https://forum.webostv.developer.lge.com/t/module-script-loads-blocked-under-file-origin-for-installed-webos-app-no-cors-workaround-found/28351>
//!
//! A tag rather than a `file:` check, so the same bundle behaves the same when
//! the compatibility tests or a TV's browser open it over HTTP.

/// The version of the installed TV app, from `<meta name="lumara-version">`.
/// `cargo xtask package <os>` fills it in, because each TV app has its own
/// version (`platforms/<os>/VERSION`). `None` in a browser and in a bundle
/// that isn't packaged yet.
pub fn version() -> Option<String> {
    stamped("lumara-version")
}

/// Whether this is the package made for the TV maker's own store, from
/// `<meta name="lumara-store">` (`cargo xtask package webos --store`). Store
/// rules leave updates to the store, so such a copy never looks for one.
pub fn from_store() -> bool {
    stamped("lumara-store").is_some()
}

/// What packaging wrote into one of the page's tags, `None` if left empty.
fn stamped(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()?
            .document()?
            .query_selector(&format!("meta[name=\"{name}\"]"))
            .ok()??
            .get_attribute("content")
            .filter(|v| !v.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        None
    }
}

/// Whether this page is the TV shell. Read once: it can't change while the
/// app runs.
pub fn is_packaged() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        static PACKAGED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *PACKAGED.get_or_init(|| {
            web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| {
                    d.query_selector("meta[name=\"lumara-shell\"][content=\"packaged\"]")
                        .ok()
                        .flatten()
                })
                .is_some()
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}
