//! Copying text to the clipboard (the Server screen's "Copy" for a new API
//! key).
//!
//! Lumara Web is often opened over plain http on a home network, where
//! `navigator.clipboard` doesn't exist, so the text is first selected in a
//! hidden, read-only textarea and copied with `execCommand('copy')` (still
//! supported for exactly this, and it says at once whether it worked);
//! `navigator.clipboard` is the fallback on secure pages. The text never goes
//! anywhere but the system clipboard.

/// Copies `text`. Returns false when the browser refused (the caller then
/// leaves the text on screen to copy by hand). Does nothing off the web.
pub fn copy_text(text: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web::lm_copy_text(text)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = text;
        false
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_copy_text(text) {
  // execCommand first: it answers at once whether the copy happened.
  // navigator.clipboard (secure pages only) answers later, so it's the
  // fallback and counted as done.
  try {
    var t = document.createElement('textarea');
    t.value = text;
    t.setAttribute('readonly', '');
    t.style.position = 'fixed';
    t.style.opacity = '0';
    document.body.appendChild(t);
    t.select();
    var ok = document.execCommand('copy');
    document.body.removeChild(t);
    if (ok) return true;
  } catch (e) {}
  try {
    if (window.isSecureContext && navigator.clipboard) {
      navigator.clipboard.writeText(text);
      return true;
    }
  } catch (e) {}
  return false;
}
"#)]
    extern "C" {
        pub fn lm_copy_text(text: &str) -> bool;
    }
}
