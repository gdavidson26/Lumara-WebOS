//! What carries over from one screen to the next: the poster that was chosen
//! coming towards the viewer while the title's page opens, and where that
//! page's picture and name are drawn when Play is pressed.
//!
//! Both are drawn on top of the screens, and the screens are swapped only once
//! that is visible (two frames later). Only `transform` and `opacity` move,
//! which the graphics chip does by itself, so it goes on while the page behind
//! is built: that keeps a 2020 LG TV busy for half a second for a title's page
//! and up to a full second for the player.

/// The poster on the control with the focus id `id` comes towards the viewer
/// and fades once the page has arrived ([`arrived`]). `false` when there's
/// nothing to move: no picture yet, or animations are off.
///
/// Call it just before opening the page, while the control still exists.
pub fn step_in(id: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_step_in(id, "");
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
        false
    }
}

/// The same for a picture that isn't a control, found by a CSS selector.
pub fn step_in_from(selector: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_step_in("", selector);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = selector;
        false
    }
}

/// The page the poster belongs to is drawn: the poster can melt into it.
pub fn arrived() {
    #[cfg(target_arch = "wasm32")]
    web::lm_step_arrived();
}

/// Dims the picture described by `lit` (JSON of `lumara_ui::scene::Lit`) and
/// moves its name to the middle, on top of everything.
pub fn lights(lit: &str) {
    #[cfg(target_arch = "wasm32")]
    web::lm_lights(lit);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = lit;
}

/// The player shows the same dimmed picture: what's on top can go.
pub fn lights_ready() {
    #[cfg(target_arch = "wasm32")]
    web::lm_lights_ready();
}

/// Takes all of it away at once (Back was pressed while it still moved).
pub fn clear() {
    #[cfg(target_arch = "wasm32")]
    web::lm_step_clear();
}

/// Where the picture and the name of a title are drawn right now, as JSON, or
/// `None` when they aren't on screen or animations are off. The title is
/// recognized by `data-scene`, which holds one of `ids`.
pub fn measure(ids: &[&str]) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::lm_scene(ids.iter().map(|i| i.to_string()).collect());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ids;
        None
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
const EASE = 'cubic-bezier(0.3, 0, 0.1, 1)';
const still = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches
  || !!document.querySelector('[data-motion="off"]');
const loaded = (img) => !!img && img.complete && img.naturalWidth > 0;

// The poster on its way: { box, since, fading, timer }.
let poster = null;
export function lm_step_clear() {
  lm_lights_clear();
  if (!poster) return;
  clearTimeout(poster.timer);
  poster.box.remove();
  poster = null;
}
// It moves for 420 ms and stays solid for the first 126 of them. A page that
// takes longer finds it waiting, up to 2 s (a 2020 TV needs one or two for a
// title it hasn't shown before); then the page's own loading line has to be
// seen.
function fade() {
  const p = poster;
  if (!p || p.fading) return;
  p.fading = true;
  clearTimeout(p.timer);
  p.box.animate([{ opacity: 1 }, { opacity: 0 }], {
    duration: 294, delay: Math.max(0, 126 - (performance.now() - p.since)), easing: EASE, fill: 'both',
  }).onfinish = () => { if (poster === p) lm_step_clear(); };
}
export function lm_step_arrived() { fade(); }
export function lm_step_in(id, selector) {
  lm_step_clear();
  if (still()) return false;
  const at = document.querySelector(id ? '[data-focus-id="' + CSS.escape(id) + '"] .lm-card-art' : selector);
  const img = at && at.querySelector('img');
  if (!loaded(img) || !img.animate) return false;
  const frame = at.closest('.lm-card-frame') || at, r = frame.getBoundingClientRect();
  const w = window.innerWidth, h = window.innerHeight;
  if (!r.width || !r.height || r.right < 0 || r.bottom < 0 || r.left > w || r.top > h) return false;
  // A picture of its own: the page under it is taken down in a moment. The
  // same address comes straight from memory.
  const box = document.createElement('div'), copy = new Image();
  copy.decoding = 'sync';
  copy.alt = '';
  copy.src = img.currentSrc || img.src;
  box.className = 'lm-step-poster';
  box.setAttribute('aria-hidden', 'true');
  box.style.left = r.left + 'px';
  box.style.top = r.top + 'px';
  box.style.width = r.width + 'px';
  box.style.height = r.height + 'px';
  // Whichever box around the picture rounds its corners.
  for (let e = img, n = 0; e && n < 4; e = e.parentElement, n++) {
    const corner = getComputedStyle(e).borderTopLeftRadius;
    if (parseFloat(corner) > 0) { box.style.borderRadius = corner; break; }
  }
  box.appendChild(copy);
  document.body.appendChild(box);
  // Twice as large, but never past the edges of the screen.
  const grow = Math.max(1.05, Math.min(2, 0.94 * h / r.height, 0.94 * w / r.width));
  const x = (w / 2 - (r.left + r.width / 2)) * 0.55, y = (h / 2 - (r.top + r.height / 2)) * 0.55;
  box.animate([{ transform: 'none' }, { transform: 'translate(' + x + 'px, ' + y + 'px) scale(' + grow + ')' }],
    { duration: 420, easing: EASE, fill: 'both' });
  poster = { box, since: performance.now(), fading: false, timer: setTimeout(fade, 2000) };
  return true;
}

// The dimmed scene on top: { box, since, leaving, timer }.
let lights = null;
function lm_lights_clear() {
  if (!lights) return;
  clearTimeout(lights.timer);
  lights.box.remove();
  lights = null;
}
// Once the lights are down (450 ms) and the player is there. What's under it
// looks the same, so fading it brings in the controls and nothing else.
function lights_leave() {
  const l = lights;
  if (!l || l.leaving) return;
  l.leaving = true;
  clearTimeout(l.timer);
  l.box.animate([{ opacity: 1 }, { opacity: 0 }], {
    duration: 160, delay: Math.max(0, 450 - (performance.now() - l.since)), fill: 'both',
  }).onfinish = () => { if (lights === l) lm_lights_clear(); };
}
export function lm_lights_ready() { lights_leave(); }
export function lm_lights(json) {
  lm_step_clear();
  const lit = JSON.parse(json), box = document.createElement('div'), app = document.querySelector('.lm-app');
  // The styles depend on what the app's root says about theme and device.
  for (const name of ['data-theme', 'data-form', 'data-motion']) {
    const value = app && app.getAttribute(name);
    if (value) box.setAttribute(name, value);
  }
  if (app) box.style.fontFamily = getComputedStyle(app).fontFamily;
  box.classList.add('lm-scene-over');
  box.setAttribute('aria-hidden', 'true');
  const add = (tag, name, css, src) => {
    const e = document.createElement(tag);
    e.className = name;
    e.style.cssText = css;
    if (src) { e.decoding = 'sync'; e.alt = ''; e.src = src; }
    box.appendChild(e);
    return e;
  };
  add('img', 'lm-opening-back', lit.place, lit.picture).setAttribute('data-grows', String(lit.grows));
  add('div', 'lm-lights-shade', lit.foot);
  if (lit.name && lit.name[0].Logo) add('img', 'lm-lights-name', lit.name[1], lit.name[0].Logo);
  // As text: it comes from the server.
  if (lit.name && lit.name[0].Text) add('div', 'lm-lights-name lm-spotlight-title', lit.name[1]).textContent = lit.name[0].Text;
  document.body.appendChild(box);
  // A player that never comes may not leave the screen covered.
  lights = { box, since: performance.now(), leaving: false, timer: setTimeout(lights_leave, 3000) };
}

const rect = (r) => [r.left, r.top, r.width, r.height];
const inView = (r) => r.width > 0 && r.height > 0 && r.top >= 0 && r.left >= 0
  && r.bottom <= window.innerHeight && r.right <= window.innerWidth;
function place(img) {
  const css = getComputedStyle(img), at = css.objectPosition.split(' ').map((v) => v.endsWith('%') ? parseFloat(v) / 100 : 0.5);
  return { src: img.currentSrc || img.src, size: [img.naturalWidth, img.naturalHeight],
    space: rect(img.getBoundingClientRect()), at: [at[0], at.length > 1 ? at[1] : 0.5], cover: css.objectFit === 'cover' };
}
export function lm_scene(ids) {
  if (still()) return undefined;
  const scene = [].find.call(document.querySelectorAll('[data-scene]'), (e) => ids.includes(e.getAttribute('data-scene')));
  const img = scene && scene.querySelector('img');
  if (!loaded(img)) return undefined;
  // Scrolled away for the most part: there's nothing to carry on from.
  const r = img.getBoundingClientRect(), h = window.innerHeight;
  if (Math.min(r.bottom, h) - Math.max(r.top, 0) < h * 0.4) return undefined;
  const out = { view: [window.innerWidth, h], picture: place(img), logo: null, title: null };
  const words = scene.closest('.lm-details, .lm-spotlight');
  const text = words && (words.querySelector('.lm-details-body') || words.querySelector('.lm-hero-text[data-state="active"]'));
  const logo = text && text.querySelector('.lm-logo'), title = text && text.querySelector('.lm-spotlight-title');
  if (loaded(logo) && inView(logo.getBoundingClientRect())) {
    out.logo = place(logo);
  } else if (!logo && title) {
    // As wide as its words, not as the column they stand in.
    const range = document.createRange();
    range.selectNodeContents(title);
    const box = range.getBoundingClientRect();
    if (inView(box)) out.title = { text: title.textContent, space: rect(box) };
  }
  return JSON.stringify(out);
}
"#)]
    extern "C" {
        pub fn lm_step_in(id: &str, selector: &str) -> bool;
        pub fn lm_step_arrived();
        pub fn lm_step_clear();
        pub fn lm_lights(lit: &str);
        pub fn lm_lights_ready();
        pub fn lm_scene(ids: Vec<String>) -> Option<String>;
    }
}
