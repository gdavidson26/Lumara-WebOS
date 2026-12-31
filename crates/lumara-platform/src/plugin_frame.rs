//! Another plugin's settings page, shown in a frame inside Lumara Web.
//!
//! The Companion plugin serves a host page (`/Lumara/PluginPage`) that runs
//! pages written for Jellyfin's own web app. That page needs the signed-in
//! admin's session, exactly as it has in the standard app: a plugin's page is
//! code the admin installed on their own server, and it already runs with
//! that session there.
//!
//! The session is only ever handed over with `postMessage`, to the frame
//! Lumara made and only while it shows a page of this same server (never in an
//! address, never to another origin). Messages coming back count only when
//! they're from that frame. They arrive in a browser callback, outside the
//! UI's runtime, so they go through a channel, as in [`crate::socket`].

use std::pin::Pin;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_core::Stream;

/// Listens to one frame. Dropping it stops listening.
pub struct PluginFrame {
    rx: UnboundedReceiver<String>,
    #[cfg(target_arch = "wasm32")]
    _web: web::Listening,
}

impl PluginFrame {
    /// Listens to the frame with the DOM id `id`, which may not exist yet.
    /// `None` off the web.
    pub fn listen(id: &str) -> Option<PluginFrame> {
        let (tx, rx) = unbounded::<String>();
        #[cfg(target_arch = "wasm32")]
        {
            Some(PluginFrame {
                rx,
                _web: web::listen(id, tx),
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (id, tx, rx);
            None
        }
    }

    /// The page's next message, as JSON.
    pub async fn recv(&mut self) -> Option<String> {
        std::future::poll_fn(|cx| Pin::new(&mut self.rx).poll_next(cx)).await
    }
}

/// Hands the frame `id` its session (`session`, a JSON object holding a
/// token: never log it) with Lumara's current colors and text size. Sent again
/// when the look changes, the page only takes on the new look. False when the
/// frame isn't there.
pub fn start(id: &str, session: &str, touch: bool) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web::lm_frame_start(id, session, touch)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (id, session, touch);
        false
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use futures_channel::mpsc::UnboundedSender;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
var COLORS = ['--lm-bg', '--lm-surface-rgb', '--lm-text', '--lm-text-2', '--lm-text-3', '--lm-line',
  '--lm-skeleton', '--lm-error', '--lm-danger', '--lm-danger-fill', '--lm-accent', '--lm-accent-rgb'];

export function lm_frame_listen(id, said) {
  function heard(e) {
    var f = document.getElementById(id);
    if (!f || e.source !== f.contentWindow || e.origin !== location.origin) return;
    if (!e.data || typeof e.data.lumara !== 'string') return;
    said(JSON.stringify(e.data));
  }
  window.addEventListener('message', heard);
  return function () { window.removeEventListener('message', heard); };
}

export function lm_frame_start(id, session, touch) {
  var f = document.getElementById(id);
  if (!f || !f.contentWindow) return false;
  var look = getComputedStyle(f);
  var colors = {};
  COLORS.forEach(function (name) {
    var value = look.getPropertyValue(name).trim();
    if (value) colors[name] = value;
  });
  var themed = f.closest('[data-theme]');
  f.contentWindow.postMessage({
    lumara: 'init',
    session: JSON.parse(session),
    colors: colors,
    theme: themed && themed.getAttribute('data-theme') === 'light' ? 'light' : 'dark',
    form: touch ? 'touch' : 'desktop',
    fontSize: getComputedStyle(document.documentElement).fontSize
  }, location.origin);
  return true;
}
"#)]
    extern "C" {
        fn lm_frame_listen(id: &str, said: &Closure<dyn FnMut(String)>) -> js_sys::Function;
        pub fn lm_frame_start(id: &str, session: &str, touch: bool) -> bool;
    }

    /// The listener, and the callback it calls (kept alive with it).
    pub struct Listening {
        stop: js_sys::Function,
        _said: Closure<dyn FnMut(String)>,
    }

    impl Drop for Listening {
        fn drop(&mut self) {
            let _ = self.stop.call0(&JsValue::NULL);
        }
    }

    pub fn listen(id: &str, tx: UnboundedSender<String>) -> Listening {
        let said = Closure::<dyn FnMut(String)>::new(move |text: String| {
            let _ = tx.unbounded_send(text);
        });
        Listening {
            stop: lm_frame_listen(id, &said),
            _said: said,
        }
    }
}
