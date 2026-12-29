//! Small movements that answer a key press: the items of a row sliding to a new
//! place when one of them changes size, a control giving way under OK, and a
//! push against the end of a list.
//!
//! Animating a width makes the browser lay out and paint every frame: on a
//! 2020 LG TV (Chromium 68) the top bar ran at 40 frames a second that way.
//! Here the widths change at once, and each item then starts from where it was
//! and slides home with a transform, which the graphics chip does by itself.

/// Slides the direct children of `row` whenever their places change. The
/// browser drops the watchers together with the row.
#[cfg(target_arch = "wasm32")]
pub fn glide(row: &web_sys::Element, ms: u32) {
    web::lm_glide(row, ms);
}

/// The control with the focus id `id` gives way under OK and comes back.
pub fn press(id: &str) {
    #[cfg(target_arch = "wasm32")]
    web::lm_answer(id, 0, 0);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// The control with the focus id `id` moves a little towards (`x`, `y`), each
/// -1, 0 or 1, and back: there's nothing further that way.
pub fn nudge(id: &str, x: i32, y: i32) {
    #[cfg(target_arch = "wasm32")]
    web::lm_answer(id, x, y);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (id, x, y);
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    // A ResizeObserver runs after layout and before paint, so an item is never
    // seen in its new place before it slides there. `offsetLeft` leaves
    // transforms out: it's where an item belongs, wherever it is drawn now.
    #[wasm_bindgen(inline_js = r#"
export function lm_glide(row, ms) {
  if (typeof ResizeObserver === 'undefined' || !row.animate) return;
  const places = new WeakMap(), slides = new WeakMap();
  const calm = window.matchMedia('(prefers-reduced-motion: reduce)');
  let width = 0;
  const settle = () => {
    // Another window size moves everything at once: nothing to slide from.
    const still = width !== window.innerWidth || calm.matches || row.closest('[data-motion="off"]');
    width = window.innerWidth;
    for (const item of row.children) {
      const home = row.offsetLeft + item.offsetLeft, before = places.get(item), slide = slides.get(item);
      places.set(item, home);
      if (before === undefined || (before === home && !still)) continue;
      let from = before - home;
      if (slide && slide.playState === 'running') {
        // Still sliding: carry on from where it's drawn, not from its old goal.
        from += new DOMMatrix(getComputedStyle(item).transform).m41;
      }
      if (slide) slide.cancel();
      if (still || Math.abs(from) < 1) continue;
      slides.set(item, item.animate(
        [{ transform: 'translateX(' + from + 'px)' }, { transform: 'none' }],
        { duration: ms, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' }));
    }
  };
  const sizes = new ResizeObserver(settle);
  const watch = () => { for (const item of row.children) sizes.observe(item); };
  watch();
  new MutationObserver(watch).observe(row, { childList: true });
}
// One at a time: a second press starts over instead of adding up.
let answer = null;
export function lm_answer(id, x, y) {
  const el = document.querySelector('[data-focus-id="' + CSS.escape(id) + '"]');
  if (!el || !el.animate || el.closest('[data-motion="off"]')) return;
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  if (answer) answer.cancel();
  // On top of whatever the control's own style does (a selected poster is
  // already larger).
  const now = getComputedStyle(el).transform, own = now === 'none' ? '' : now + ' ';
  const push = x || y ? 'translate(' + x * 0.3 + 'rem, ' + y * 0.3 + 'rem)' : 'scale(0.965)';
  const rest = own || 'none';
  answer = el.animate(
    [{ transform: rest }, { transform: own + push, offset: 0.35 }, { transform: rest }],
    { duration: x || y ? 220 : 180, easing: 'cubic-bezier(0.3, 0, 0.3, 1)' });
}
"#)]
    extern "C" {
        pub fn lm_glide(row: &web_sys::Element, ms: u32);
        pub fn lm_answer(id: &str, x: i32, y: i32);
    }
}
