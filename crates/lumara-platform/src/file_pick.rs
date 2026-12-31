//! Choosing a picture from this device (the Companion plugin's logo and
//! sign-in banner).
//!
//! The browser's own file window opens; Lumara only gets the one file the
//! person picked, as base64 text ready to go into a JSON request. Web only:
//! TVs have no files to pick from.

/// What came of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    /// The file's contents, base64.
    File(String),
    /// It's bigger than allowed.
    TooBig,
    /// It couldn't be read, or this device has no file window.
    Failed,
    /// The person closed the window.
    Nothing,
}

/// Opens the file window for a PNG, JPEG or WebP of at most `max_bytes`. Call
/// it straight from a press: browsers refuse to open the window otherwise.
pub async fn picture(max_bytes: usize) -> Picked {
    #[cfg(target_arch = "wasm32")]
    {
        let answer = wasm_bindgen_futures::JsFuture::from(web::lm_pick_picture(max_bytes as f64))
            .await
            .ok()
            .and_then(|v| v.as_string());
        match answer.as_deref() {
            Some("") => Picked::Nothing,
            Some("!big") => Picked::TooBig,
            Some("!") | None => Picked::Failed,
            Some(data) => Picked::File(data.to_string()),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = max_bytes;
        Picked::Failed
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    // "!" and "!big" can't be mistaken for a file: base64 has no "!".
    #[wasm_bindgen(inline_js = r#"
var pending = null;
export function lm_pick_picture(max) {
  // Older browsers don't say when the window was closed without a choice, so
  // the previous request is answered when the next one starts.
  if (pending) pending('');
  return new Promise(function (resolve) {
    pending = function (answer) { pending = null; resolve(answer); };
    var done = pending;
    var input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/png,image/jpeg,image/webp';
    input.addEventListener('cancel', function () { done(''); });
    input.addEventListener('change', function () {
      var file = input.files && input.files[0];
      if (!file) return done('');
      if (file.size > max) return done('!big');
      var reader = new FileReader();
      reader.onerror = function () { done('!'); };
      reader.onload = function () {
        var text = String(reader.result), at = text.indexOf(',');
        done(at < 0 || at === text.length - 1 ? '!' : text.slice(at + 1));
      };
      reader.readAsDataURL(file);
    });
    input.click();
  });
}
"#)]
    extern "C" {
        pub fn lm_pick_picture(max: f64) -> js_sys::Promise;
    }
}
