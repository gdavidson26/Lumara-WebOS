//! Makes the browser's Back button (and a mouse's back button) step back
//! through Lumara's screens.
//!
//! Lumara keeps its screen history in memory (see `lumara-ui`'s `App`:
//! the browser history API broke Lumara Web when hosted under `/web/`), so
//! the browser's own Back would otherwise leave the app or do nothing.
//! [`bridge_browser_back`] keeps one extra entry in the browser's history.
//! When the browser goes back, the app gets a `BrowserBack` key press,
//! sent to whatever has focus (so an open dialog or menu closes first, just
//! like the remote's Back), and the entry is put back.
//!
//! On Home with nothing open the entry isn't put back, so pressing Back
//! again leaves Lumara the way people expect.
//!
//! Packaged TV apps (loaded from `file://`) are left alone: webOS and Tizen
//! deliver their remote's Back as a key press already, and webOS also walks
//! the history API on Back, which would step back twice. How Back leaves the
//! app there is in [`crate::lifecycle`].

/// Installs the bridge. `root_selector` finds the element that receives the
/// Back key when nothing inside the app has focus (e.g. `.lm-player,
/// .lm-root`); it carries `data-home="true"` while on Home with nothing to
/// close. Safe to call more than once; only the first call installs it.
pub fn bridge_browser_back(root_selector: &str) {
    #[cfg(target_arch = "wasm32")]
    web::lm_bridge_back(root_selector);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = root_selector;
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_bridge_back(selector) {
  if (window.__lmBackBridge || location.protocol === 'file:') return;
  window.__lmBackBridge = true;
  const arm = () => history.pushState({ lumara: true }, '');
  arm();
  window.addEventListener('popstate', () => {
    const root = document.querySelector(selector);
    if (!root) return;
    const active = document.activeElement;
    // Home with no dialog open: let this Back leave the page.
    const dialog = document.querySelector('.lm-dialog-layer, .lm-player-menu');
    if (root.dataset.home === 'true' && !dialog) {
      history.back();
      return;
    }
    const target = active && root.contains(active) ? active : root;
    if (target === root) root.focus({ preventScroll: true });
    target.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'BrowserBack', bubbles: true, cancelable: true,
    }));
    arm();
  });
}
"#)]
    extern "C" {
        pub fn lm_bridge_back(selector: &str);
    }
}
