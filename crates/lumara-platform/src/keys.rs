//! Keeps the keyboard and remote working when nothing has focus.
//!
//! Lumara handles keys on its root element, so they only arrive while focus
//! is somewhere inside the app. Clicking empty space, or an element going
//! away, can leave focus on `<body>`, and then arrow keys and shortcuts would
//! do nothing until the next click. [`bridge_body_keys`] listens on the
//! document for exactly that case and hands the key press to the app's root.

/// Routes key presses that land on `<body>` to the first element matching
/// `selector` (which must be focusable, e.g. `tabindex="-1"`). Safe to call
/// more than once; only the first call installs the listener.
pub fn bridge_body_keys(selector: &str) {
    #[cfg(target_arch = "wasm32")]
    web::lm_bridge_body_keys(selector);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = selector;
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_bridge_body_keys(selector) {
  if (window.__lmKeyBridge) return;
  window.__lmKeyBridge = true;
  document.addEventListener('keydown', (e) => {
    if (e.target !== document.body && e.target !== document.documentElement) return;
    const root = document.querySelector(selector);
    if (!root) return;
    e.preventDefault();
    root.focus({ preventScroll: true });
    const again = new KeyboardEvent('keydown', {
      key: e.key, code: e.code, location: e.location, repeat: e.repeat,
      shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey,
      bubbles: true, cancelable: true,
    });
    // A new event always has key code 0, and that code is all some TV remote
    // buttons have: LG's Back can be named "Unidentified" with code 461.
    Object.defineProperty(again, 'keyCode', { get: () => e.keyCode });
    root.dispatchEvent(again);
  });
}
"#)]
    extern "C" {
        pub fn lm_bridge_body_keys(selector: &str);
    }
}
