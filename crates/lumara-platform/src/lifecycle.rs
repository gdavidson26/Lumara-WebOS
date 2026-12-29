//! Leaving Lumara and coming back to it on a TV.
//!
//! A TV app isn't closed when someone presses Home, changes the input or
//! switches the set off: it's hidden, stops running soon after, and may come
//! back hours later exactly as it was. Two things follow:
//!
//! - The TV has one video decoder for all apps, so a hidden app has to let go
//!   of it. [`Visibility`] tells the player when.
//! - TV apps have no close button of their own. Back on the first screen hands
//!   over to the system instead ([`leave_app`]).
//!
//! LG's rules: <https://webostv.developer.lge.com/develop/guides/app-lifecycle-management>
//! and <https://webostv.developer.lge.com/develop/guides/back-button>.

use futures_channel::mpsc::UnboundedReceiver;
use lumara_core::Platform;

/// Whether `platform` stops an app that's hidden. In a browser a hidden tab
/// carries on (people listen to a film in the background), so nothing there
/// reacts to [`Visibility`]. Android decides this in its own shell.
pub fn suspends_hidden_apps(platform: Platform) -> bool {
    matches!(platform, Platform::WebOs | Platform::Tizen)
}

/// Reports when the app is hidden and shown again, until it's dropped.
///
/// The browser's event arrives outside the UI's runtime, so it goes through a
/// channel that the app reads in its own task (like the socket).
pub struct Visibility {
    rx: UnboundedReceiver<bool>,
    #[cfg(target_arch = "wasm32")]
    _listener: Option<web::Listener>,
    // Keeps the channel open where nothing ever sends on it.
    #[cfg(not(target_arch = "wasm32"))]
    _tx: futures_channel::mpsc::UnboundedSender<bool>,
}

impl Visibility {
    /// Starts listening. Off the web nothing ever arrives.
    pub fn listen() -> Self {
        let (tx, rx) = futures_channel::mpsc::unbounded::<bool>();
        Self {
            rx,
            #[cfg(target_arch = "wasm32")]
            _listener: web::Listener::new(tx),
            #[cfg(not(target_arch = "wasm32"))]
            _tx: tx,
        }
    }

    /// The next change: `true` when the app is on screen again.
    pub async fn next(&mut self) -> Option<bool> {
        use futures_core::Stream;
        std::future::poll_fn(|cx| std::pin::Pin::new(&mut self.rx).poll_next(cx)).await
    }
}

/// Whether the app is on screen right now, rather than hidden behind another
/// app or the TV's Home.
pub fn on_screen() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.document())
            .is_none_or(|d| !d.hidden())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

/// Hands Back over to the TV: webOS 6 and newer asks whether to leave the app,
/// webOS 5 goes to the TV's Home screen. Returns false where there's no such
/// system call (every browser), and Back then does nothing.
pub fn leave_app() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web::platform_back()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use futures_channel::mpsc::UnboundedSender;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    /// The page's `visibilitychange` listener, removed when dropped.
    pub struct Listener {
        document: web_sys::Document,
        callback: Closure<dyn Fn()>,
    }

    impl Listener {
        pub fn new(tx: UnboundedSender<bool>) -> Option<Self> {
            let document = web_sys::window()?.document()?;
            let page = document.clone();
            let callback = Closure::<dyn Fn()>::new(move || {
                let _ = tx.unbounded_send(!page.hidden());
            });
            document
                .add_event_listener_with_callback(
                    "visibilitychange",
                    callback.as_ref().unchecked_ref(),
                )
                .ok()?;
            Some(Self { document, callback })
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = self.document.remove_event_listener_with_callback(
                "visibilitychange",
                self.callback.as_ref().unchecked_ref(),
            );
        }
    }

    /// Calls LG's `platformBack()` if this is an LG TV app.
    pub fn platform_back() -> bool {
        let Some(system) = webos_system() else {
            return false;
        };
        js_sys::Reflect::get(&system, &JsValue::from_str("platformBack"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .is_some_and(|f| f.call0(&system).is_ok())
    }

    /// LG's system object, which only installed apps get. `webOSSystem` is the
    /// current name, `PalmSystem` the one old versions have.
    pub fn webos_system() -> Option<JsValue> {
        let window = web_sys::window()?;
        ["webOSSystem", "PalmSystem"]
            .iter()
            .filter_map(|name| js_sys::Reflect::get(&window, &JsValue::from_str(name)).ok())
            .find(|v| v.is_object())
    }
}

/// LG's system object, for the other modules that ask it something.
#[cfg(target_arch = "wasm32")]
pub(crate) use web::webos_system;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tvs_that_stop_hidden_apps_count() {
        assert!(suspends_hidden_apps(Platform::WebOs));
        assert!(suspends_hidden_apps(Platform::Tizen));
        assert!(!suspends_hidden_apps(Platform::Desktop));
        assert!(!suspends_hidden_apps(Platform::AndroidMobile));
    }

    #[test]
    fn outside_a_tv_back_has_nowhere_to_go() {
        assert!(!leave_app());
    }
}
