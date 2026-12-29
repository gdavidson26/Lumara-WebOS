//! What a picture needs from the browser beyond `<img>`: knowing when its
//! place comes near the screen, and giving up a download nobody waits for.

/// Resolves once `slot` is on screen or about to be (within about a screen of
/// it). For engines with lazy pictures, where Lumara decides itself which
/// picture loads next and still wants far ones left alone.
#[cfg(target_arch = "wasm32")]
pub async fn near(slot: web_sys::Element) {
    use wasm_bindgen::{JsCast as _, closure::Closure};

    /// Stops watching when the page goes away first: the browser must not call
    /// a closure that no longer exists.
    struct Watch(web_sys::Element, #[allow(dead_code)] Closure<dyn FnMut()>);
    impl Drop for Watch {
        fn drop(&mut self) {
            web::lm_near_forget(&self.0);
        }
    }

    let (tell, told) = futures_channel::oneshot::channel::<()>();
    let mut tell = Some(tell);
    let call = Closure::<dyn FnMut()>::new(move || {
        if let Some(tell) = tell.take() {
            // Fails only when nobody waits any more, which is fine.
            let _ = tell.send(());
        }
    });
    web::lm_near(&slot, call.as_ref().unchecked_ref());
    let _watch = Watch(slot, call);
    let _ = told.await;
}

/// Stops downloading `img` unless it's already in. Taking an unfinished
/// picture off the page isn't enough: the browser keeps downloading it, on a
/// connection the next page needs.
#[cfg(target_arch = "wasm32")]
pub fn stop(img: &web_sys::Element) {
    web::lm_picture_stop(img);
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
let watcher;
const calls = new WeakMap();
export function lm_near(slot, call) {
  // The distance is what Chromium uses for its own lazy pictures.
  watcher = watcher || new IntersectionObserver((seen) => seen.forEach((s) => {
    const found = s.isIntersecting && calls.get(s.target);
    if (!found) return;
    lm_near_forget(s.target);
    found();
  }), { rootMargin: '1250px' });
  calls.set(slot, call);
  watcher.observe(slot);
}
export function lm_near_forget(slot) {
  calls.delete(slot);
  if (watcher) watcher.unobserve(slot);
}
export function lm_picture_stop(img) {
  if (!img.complete) img.removeAttribute('src');
}
"#)]
    extern "C" {
        pub fn lm_near(slot: &web_sys::Element, call: &js_sys::Function);
        pub fn lm_near_forget(slot: &web_sys::Element);
        pub fn lm_picture_stop(img: &web_sys::Element);
    }
}
