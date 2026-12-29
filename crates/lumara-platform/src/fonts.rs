//! Fonts attached to a video, registered with the browser for its subtitles.
//!
//! The file is downloaded into a JavaScript `ArrayBuffer` and stays there:
//! Rust reads only the few header bytes it needs ([`FontFile::read`]) to
//! learn the font's names, then [`FontFile::register`] hands the same buffer
//! to the CSS Font Loading API (`new FontFace(name, buffer)`, Chromium 35+).
//! A font made from a buffer isn't fetched by URL, so the strict
//! `font-src 'self'` policy still holds; the download itself goes to the
//! user's own server like every other request.
//!
//! Fonts are removed again with [`LoadedFont::remove`] when the player closes,
//! so one show's fonts don't pile up for the rest of the session.

/// A downloaded font file.
pub struct FontFile {
    #[cfg(target_arch = "wasm32")]
    buf: js_sys::ArrayBuffer,
}

/// A font registered with the page.
pub struct LoadedFont {
    #[cfg(target_arch = "wasm32")]
    face: wasm_bindgen::JsValue,
}

/// Downloads a font file. `url` is a full server address (with its access
/// key, as for video streams).
#[cfg(target_arch = "wasm32")]
pub async fn fetch(url: &str) -> Result<FontFile, String> {
    use wasm_bindgen::JsCast;
    let buf = wasm_bindgen_futures::JsFuture::from(web::lm_font_fetch(url))
        .await
        .map_err(|_| "font download failed".to_string())?;
    buf.dyn_into::<js_sys::ArrayBuffer>()
        .map(|buf| FontFile { buf })
        .map_err(|_| "font download failed".to_string())
}

/// Native builds have no page to add fonts to.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unused_async)]
pub async fn fetch(_url: &str) -> Result<FontFile, String> {
    Err("fonts load only in a browser".into())
}

impl FontFile {
    /// `len` bytes from `offset`, or None past the end of the file.
    pub fn read(&self, offset: usize, len: usize) -> Option<Vec<u8>> {
        #[cfg(target_arch = "wasm32")]
        {
            let total = self.buf.byte_length() as usize;
            let end = offset.checked_add(len)?;
            if end > total {
                return None;
            }
            // Checked above, so the view can't throw a RangeError.
            let view = js_sys::Uint8Array::new_with_byte_offset_and_length(
                &self.buf,
                offset as u32,
                len as u32,
            );
            Some(view.to_vec())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (offset, len);
            None
        }
    }

    /// Adds the font to the page as `family` with the given weight and
    /// style. None if the browser has no Font Loading API or rejects the name.
    pub fn register(&self, family: &str, weight: u16, italic: bool) -> Option<LoadedFont> {
        #[cfg(target_arch = "wasm32")]
        {
            let face = web::lm_font_add(&self.buf, family, weight, italic);
            (!face.is_null() && !face.is_undefined()).then_some(LoadedFont { face })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (family, weight, italic);
            None
        }
    }
}

impl LoadedFont {
    /// Takes the font off the page.
    pub fn remove(&self) {
        #[cfg(target_arch = "wasm32")]
        web::lm_font_remove(&self.face);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_font_fetch(url) {
  return fetch(url, { credentials: 'omit' }).then((r) => {
    if (!r.ok) throw new Error('font ' + r.status);
    return r.arrayBuffer();
  });
}

export function lm_font_add(buf, family, weight, italic) {
  if (!window.FontFace || !document.fonts) return null;
  try {
    const face = new FontFace(family, buf, { weight: String(weight), style: italic ? 'italic' : 'normal' });
    document.fonts.add(face);
    // A broken file just isn't used; the text falls back to another font.
    face.load().catch(() => {});
    return face;
  } catch (e) {
    return null;
  }
}

export function lm_font_remove(face) {
  if (face && document.fonts) document.fonts.delete(face);
}
"#)]
    extern "C" {
        pub fn lm_font_fetch(url: &str) -> js_sys::Promise;
        pub fn lm_font_add(
            buf: &js_sys::ArrayBuffer,
            family: &str,
            weight: u16,
            italic: bool,
        ) -> JsValue;
        pub fn lm_font_remove(face: &JsValue);
    }
}
