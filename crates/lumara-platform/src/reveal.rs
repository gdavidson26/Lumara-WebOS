//! Scrolling the selected thing into view with room around it.
//!
//! The browser's own `focus()` and `scrollIntoView()` stop as soon as the
//! element's box is visible, flush with the edge of the row or the screen. The
//! focus glow reaches further, so it was cut off in a straight line there. CSS
//! has `scroll-padding` for this, but not in Chromium 68 (webOS 5).
//!
//! On a TV the page also lands in the same place every time: the row that
//! holds the selection sits in the middle of the screen, so the eyes stay
//! where they are while the rows move past. Whatever fits on the screen with
//! the page at its top is shown that way.

/// Scrolls the rows, lists and page around the element with the focus id `id`
/// so that it's in view with `room` (in rem) free on every side of it, or as
/// much as there is. Instant: for putting a screen back as it was.
pub fn reveal(id: &str, room: f64) {
    #[cfg(target_arch = "wasm32")]
    web::lm_reveal(id, room, false);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (id, room);
}

/// Like [`reveal`], gliding there: for a press of an arrow key. Jumps where
/// motion is off or the system asks for less of it.
pub fn glide(id: &str, room: f64) {
    #[cfg(target_arch = "wasm32")]
    web::lm_reveal(id, room, true);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (id, room);
}

/// Puts the page at its top: every screen starts there.
pub fn to_top() {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        w.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

/// How far the page is scrolled down, in screen heights (0 at its top).
pub fn scrolled() -> f64 {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let high = w.inner_height().ok().and_then(|h| h.as_f64());
        let down = w.scroll_y().unwrap_or(0.0);
        return high.filter(|h| *h > 0.0).map_or(0.0, |h| down / h);
    }
    0.0
}

/// Gives the element with the focus id `id` the browser's focus without
/// scrolling anything, so [`glide`] can start from where the page is. `false`
/// if there is no such element (or no page, in a native build).
pub fn focus_in_place(id: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_focus_in_place(id);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
        false
    }
}

/// Where the element with the focus id `id` is in the window right now, as
/// `[left, top, width, height]`; empty when it isn't on the page. At once,
/// unlike the browser events' own measuring, so it also answers for an element
/// that is about to be taken away.
pub fn place(id: &str) -> Vec<f64> {
    #[cfg(target_arch = "wasm32")]
    return web::lm_place(id);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
        Vec::new()
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
function find(id) {
  return document.querySelector('[data-focus-id="' + CSS.escape(id) + '"]');
}
// How far to scroll. `before` and `after` are how far the element's start and
// end are from the start and end of what shows it (`after` > 0: cut off).
function step(before, after, room) {
  if (before < room && after > -room) return 0;
  if (before < room) return Math.max(before - room, after + room);
  if (after > -room) return Math.min(after + room, before - room);
  return 0;
}
// Where each scroller is on its way to. A second press while it glides starts
// from there, not from halfway.
const going = new WeakMap();
function pending(box, axis, now) {
  const g = going.get(box);
  return g && g.axis === axis && performance.now() < g.until ? g.to - now : 0;
}
function move(box, axis, now, by, max, smooth) {
  const to = Math.max(0, Math.min(max, Math.round(now + by)));
  if (Math.abs(to - now) < 1 && !pending(box, axis, now)) return;
  if (smooth) going.set(box, { axis: axis, to: to, until: performance.now() + 450 });
  else going.delete(box);
  const at = axis === 'x' ? { left: to } : { top: to };
  at.behavior = smooth ? 'smooth' : 'auto';
  box.scrollTo(at);
}
export function lm_place(id) {
  const el = find(id);
  if (!el) return new Float64Array(0);
  const b = el.getBoundingClientRect();
  return new Float64Array([b.left, b.top, b.width, b.height]);
}
export function lm_focus_in_place(id) {
  const el = find(id);
  if (!el) return false;
  el.focus({ preventScroll: true });
  return true;
}
export function lm_reveal(id, rem, smooth) {
  const el = find(id);
  if (!el) return;
  const app = document.querySelector('.lm-app'), look = app ? app.dataset : {};
  if (look.motion === 'off' || window.matchMedia('(prefers-reduced-motion: reduce)').matches) smooth = false;
  const tv = look.form === 'tv';
  const room = rem * parseFloat(getComputedStyle(document.documentElement).fontSize);
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const wide = p.scrollWidth > p.clientWidth, tall = p.scrollHeight > p.clientHeight;
    if (!wide && !tall && !/fixed|sticky/.test(getComputedStyle(p).position)) continue;
    const style = getComputedStyle(p), a = p.getBoundingClientRect(), b = el.getBoundingClientRect();
    if (wide && /auto|scroll/.test(style.overflowX)) {
      // A row's own side padding is the page's margin: its first card goes
      // back to that line.
      const side = Math.max(room, parseFloat(style.paddingLeft) || 0), late = pending(p, 'x', p.scrollLeft);
      move(p, 'x', p.scrollLeft, late + step(b.left - late - a.left, b.right - late - a.right, side), p.scrollWidth - p.clientWidth, smooth);
    }
    if (tall && /auto|scroll/.test(style.overflowY)) {
      const late = pending(p, 'y', p.scrollTop);
      move(p, 'y', p.scrollTop, late + step(b.top - late - a.top, b.bottom - late - a.bottom, room), p.scrollHeight - p.clientHeight, smooth);
    }
    if (style.position === 'fixed') return; // A dialog: the page behind stays put.
    // A side menu that stays on screen by itself.
    if (style.position === 'sticky') return;
  }
  const page = document.scrollingElement || document.documentElement;
  const now = page.scrollTop, high = window.innerHeight, max = page.scrollHeight - high;
  if (!tv) {
    const b = el.getBoundingClientRect(), late = pending(page, 'y', now);
    const by = step(b.top - late, b.bottom - late - high, room);
    if (by || late) move(page, 'y', now, late + by, max, smooth);
    return;
  }
  // The whole row (its title too), or one line of a grid.
  const b = (el.closest('.lm-row, .lm-grid-cell') || el).getBoundingClientRect();
  const top = b.top + now, bottom = b.bottom + now;
  let to;
  if (bottom + room / 2 <= high) to = 0;
  else if (el.closest('.lm-row, .lm-grid-cell')) to = top - Math.max(room, (high - b.height) / 2);
  else {
    // Buttons and lists: only as far as needed, with some of what's next.
    const late = pending(page, 'y', now), ease = Math.max(room, high * 0.16);
    to = now + late + step(b.top - late, b.bottom - late - high, ease);
  }
  move(page, 'y', now, to - now, max, smooth);
}
"#)]
    extern "C" {
        pub fn lm_reveal(id: &str, rem: f64, smooth: bool);
        pub fn lm_focus_in_place(id: &str) -> bool;
        pub fn lm_place(id: &str) -> Vec<f64>;
    }
}
