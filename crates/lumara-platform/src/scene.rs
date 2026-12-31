//! What carries over from one screen to the next: the card that was chosen
//! turning into the picture of the title's page, and where that page's picture
//! and name are drawn when Play is pressed.
//!
//! Both are drawn on top of the screens, and the screens are swapped only once
//! that is visible (two frames later). Only `transform` and `opacity` move,
//! which the graphics chip does by itself, so it goes on while the page behind
//! is built: that keeps a 2020 LG TV busy for half a second for a title's page
//! and up to a full second for the player.

/// The picture across the top of the page that's about to open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wide {
    /// Its address, the same one the page asks for.
    pub url: String,
    /// A tiny blurred stand-in (a `data:` address) until it's there.
    pub blur: Option<String>,
}

/// What a chosen card does while its page opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// It becomes the page's picture: an upright poster turns over like a
    /// playing card, with that picture on its back, and a wide card goes
    /// straight there. The page is to be opened `hold` milliseconds after it
    /// set off (see [`waiting`]).
    Turn {
        /// How long the old screen is still seen then, in milliseconds.
        hold: u32,
    },
    /// It comes closer and fades: the page has no picture to become.
    Closer,
}

/// Starts moving the picture on the control with the focus id `id`. It leaves
/// once the page has arrived ([`arrived`]). `None` when there's nothing to
/// move: no picture yet, or animations are off.
///
/// Call it just before opening the page, while the control still exists.
pub fn step_in(id: &str, wide: Option<&Wide>) -> Option<Move> {
    start(id, "", wide)
}

/// The same for a picture that isn't a control, found by a CSS selector.
pub fn step_in_from(selector: &str, wide: Option<&Wide>) -> Option<Move> {
    start("", selector, wide)
}

fn start(id: &str, selector: &str, wide: Option<&Wide>) -> Option<Move> {
    #[cfg(target_arch = "wasm32")]
    {
        let (url, blur) = wide.map_or(("", ""), |w| (&w.url, w.blur.as_deref().unwrap_or("")));
        // Negative: nothing moves. Whole milliseconds otherwise, or NaN for a
        // poster that only comes closer.
        match web::lm_step_in(id, selector, url, blur) {
            n if n.is_nan() => Some(Move::Closer),
            n if n < 0.0 => None,
            n => Some(Move::Turn { hold: n as u32 }),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (id, selector, wide);
        None
    }
}

/// Whether a card is still on its way. Back takes it off the screen, and the
/// page it was going to open isn't wanted any more.
pub fn moving() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_step_moving();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Whether that card is still at its place, being drawn for the first time. How
/// long that takes depends on the device: 50 ms, or 150 on a 2020 LG TV.
pub fn waiting() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_step_waiting();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Remembers the card that was just selected, for [`expect`].
pub fn select() {
    #[cfg(target_arch = "wasm32")]
    web::lm_step_select();
}

/// Fetches the picture of the selected card's page, so it's there when the card
/// is chosen. It starts only when there's `room` among the other downloads, and
/// stops when something else is selected. Answers whether to ask again in a
/// moment. An empty address stops whatever is still on its way.
pub fn expect(wide: &str, room: bool) -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::lm_step_expect(wide, room);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (wide, room);
        false
    }
}

/// The page the poster belongs to is drawn: the poster can melt into it.
pub fn arrived() {
    #[cfg(target_arch = "wasm32")]
    web::lm_step_arrived();
}

/// Dims the picture described by `lit` (JSON of `lumara_ui::scene::Lit`) and
/// moves its name to the player's top corner, on top of everything.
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
///
/// Also measures where the player will draw the name: the logo when `logo`
/// says it has one, else `title`, above the line `under` it.
pub fn measure(ids: &[&str], logo: bool, title: &str, under: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::lm_scene(
        ids.iter().map(|i| i.to_string()).collect(),
        logo,
        title,
        under,
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (ids, logo, title, under);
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

const root = document.documentElement.classList;

// The card on its way: { box, since, fading, timer }, and for one that turns
// into the page's picture also { wide, dim, card, base, length, waiting, arrived, words }.
let poster = null;
export function lm_step_clear() {
  lm_lights_clear();
  if (!poster) return;
  const p = poster;
  poster = null;
  clearTimeout(p.timer);
  clearTimeout(p.dark);
  p.box.remove();
  root.remove('lm-stepping', 'lm-step-words');
  if (p.card) p.card.style.visibility = '';
  for (const a of p.words || []) a.cancel();
}
export function lm_step_moving() { return !!poster; }
export function lm_step_waiting() { return !!poster && !!poster.waiting; }

// The page picture of the card that's selected, and that card.
let expected = null, wanted = '', chosen = null;
export function lm_step_select() { chosen = document.activeElement; }
export function lm_step_expect(url, room) {
  const drop = () => { if (expected && !expected.complete) { expected.src = ''; expected = null; } };
  if (!url || still() || !chosen || chosen !== document.activeElement) {
    // Not while its card is on the way: the page wants the same picture.
    if (!poster) drop();
    return false;
  }
  if (expected && wanted === url) return !expected.complete;
  if (!room) return true;
  drop();
  const img = expected = new Image();
  img.src = wanted = url;
  // Unpacked ahead of time too: a slow TV would do that as it starts moving.
  if (img.decode) img.decode().catch(() => {});
  return true;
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
export function lm_step_arrived() {
  const p = poster;
  if (!p) return;
  if (!p.wide) { fade(); return; }
  if (p.arrived) return;
  p.arrived = performance.now();
  setTimeout(() => land(p), Math.max(0, p.length - (p.arrived - p.since)));
}

// Where an image is drawn in a box it covers: its middle and its width.
function covering(ratio, r, at) {
  const width = Math.max(r.width, r.height * ratio), height = width / ratio;
  return { x: r.left + (r.width - width) * at[0] + width / 2, y: r.top + (r.height - height) * at[1] + height / 2, width };
}
// Where the page is going to have its picture: the page's own boxes, laid out
// unseen for a moment. A long text makes the real one a little higher, which
// `land` puts right.
function landing(ratio) {
  const make = (name, into) => { const e = document.createElement('div'); e.className = name; into.appendChild(e); return e; };
  const page = make('lm-details', document.querySelector('.lm-app') || document.body);
  page.style.cssText = 'position: fixed; visibility: hidden; margin: 0; top: 0; left: 0; right: 0;';
  const r = make('lm-art', make('lm-details-banner', page)).getBoundingClientRect();
  page.remove();
  // `object-position` of `.lm-spotlight-art img`.
  return covering(ratio, { left: 0, top: 0, width: r.width, height: r.height }, [0.5, 0.25]);
}

// The picture is in place and the page is there: they change over, and the
// page's words come in on top.
function land(p) {
  if (poster !== p || p.fading) return;
  const img = document.querySelector('.lm-details-banner img');
  // Its own picture may only just be asked for, and fades in when it has
  // loaded. Not waited for long: the blurred stand-in is under it.
  if (!(loaded(img) && Number(getComputedStyle(img).opacity) > 0.98) && performance.now() - p.arrived < 700) {
    requestAnimationFrame(() => land(p));
    return;
  }
  let late = 0;
  if (loaded(img)) {
    const at = place(img), to = covering(at.size[0] / at.size[1], img.getBoundingClientRect(), at.at);
    const x = to.x - p.base.x, y = to.y - p.base.y, by = to.width / p.base.width;
    if (at.cover && (Math.abs(x) > 1 || Math.abs(y) > 1 || Math.abs(by - 1) > 0.002)) {
      p.wide.animate([{ transform: 'scale(' + p.k + ')' }, { transform: 'translate(' + x + 'px, ' + y + 'px) scale(' + p.k * by + ')' }],
        { duration: 160, easing: EASE, fill: 'forwards' });
      late = 100;
    }
  }
  leave(p, late);
}
function leave(p, late) {
  p.fading = true;
  clearTimeout(p.timer);
  clearTimeout(p.dark);
  p.copy.remove();
  p.wide.style.borderRadius = '0';
  const out = { duration: 240, delay: late, easing: 'linear', fill: 'both' };
  p.dim.animate([{ opacity: 1 }, { opacity: 0 }], out);
  p.wide.animate([{ opacity: 1 }, { opacity: 0 }], out).onfinish = () => {
    // The words finish by themselves.
    if (poster === p) { p.words = null; lm_step_clear(); }
  };
  const body = document.querySelector('.lm-details-body');
  if (body) {
    const row = document.querySelector('.lm-details + *');
    // Both ends name the same properties: Chromium 68 (LG 2020) refuses less.
    const come = (e, from, delay) => e.animate([{ opacity: 0, transform: from }, { opacity: 1, transform: 'none' }],
      { duration: 270, delay: late + delay, easing: 'cubic-bezier(0.16, 0.8, 0.3, 1)', fill: 'backwards' });
    // They come from in front of the picture, a little too large at first (the
    // stylesheet keeps their left edge in place). One fade for all of them where
    // every layer counts (2020 TVs).
    const parts = p.lite ? [body] : [].slice.call(body.children);
    p.words = parts.map((e, i) => come(e, p.lite ? 'none' : 'scale(1.09)', 40 + Math.min(i, 7) * 25));
    if (row) p.words.push(come(row, 'none', p.lite ? 40 : 215));
  }
  root.remove('lm-stepping', 'lm-step-words');
}

// How long it takes. An upright poster is edge-on after two sevenths of it and
// lies flat in the middle, its picture up, after three fifths; a wide card has
// nothing to turn.
const TURN = 700, STRAIGHT = 440;
// Shorter on a slow TV, where the page can't be built meanwhile (see `turn`).
const TURN_LITE = 560, STRAIGHT_LITE = 380;
// From here on nothing of the old screen shows.
const DARK = 330;
// The card sets off once it has been drawn this many times where it was. Its
// layers are new to the graphics chip, and preparing them kept a 65UN6950 (LG
// 2020) from showing anything for 0.15 to 0.25 s. Animations run by the clock,
// so without this the first half of the way was over by then. Frames and not a
// time: they come late for as long as the chip is busy.
const DRAWN = 1, DRAWN_LITE = 3;
function turn(img, frame, r, corner, url, blur) {
  const known = expected && expected.src === url && loaded(expected) ? expected : null;
  const upright = r.height > r.width * 1.1;
  // A poster has to become something in the middle of its turn. A wide card
  // can stand in for the page's picture itself.
  if (!known && !blur && upright) return NaN;
  const w = window.innerWidth, h = window.innerHeight, lite = !!document.querySelector('[data-motion="lite"]');
  const ratio = known ? known.naturalWidth / known.naturalHeight : 16 / 9, base = landing(ratio), high = base.width / ratio;
  const make = (tag, name, css) => { const e = document.createElement(tag); e.className = name; e.style.cssText = css; return e; };
  const px = (n) => n + 'px';
  // A slow TV gets the moving picture at half the size, enlarged: preparing all
  // of it held up the first 0.2 s (a 2020 LG). The page's own is sharp.
  const k = lite ? 2 : 1;
  const app = document.querySelector('.lm-app');
  const box = make('div', 'lm-step', ''), dim = make('div', 'lm-step-dim', '');
  if (app) dim.style.background = getComputedStyle(app).getPropertyValue('--lm-bg');
  box.setAttribute('aria-hidden', 'true');
  const wide = make('div', 'lm-step-wide', 'left:' + px(base.x - base.width / 2 / k) + ';top:' + px(base.y - high / 2 / k) + ';width:' + px(base.width / k) + ';height:' + px(high / k));
  if (blur) wide.style.backgroundImage = 'url("' + blur + '")';
  const picture = (src, into) => { const e = new Image(); e.decoding = 'sync'; e.alt = ''; e.src = src; into.appendChild(e); return e; };
  // A wide card's own picture under the page's, for as long as that isn't there.
  if (!upright && !blur) picture(img.currentSrc || img.src, wide);
  if (known) {
    known.alt = '';
    wide.appendChild(known);
    expected = null;
  } else {
    // It joins on the way, or once it's there.
    const full = picture(url, wide);
    full.decoding = 'async';
    full.style.opacity = '0';
    full.onload = () => { full.style.opacity = ''; full.animate([{ opacity: 0 }, { opacity: 1 }], 180); };
  }
  const copy = make('div', 'lm-step-poster', 'left:' + px(r.left) + ';top:' + px(r.top) + ';width:' + px(r.width) + ';height:' + px(r.height) + ';border-radius:' + corner);
  picture(img.currentSrc || img.src, copy);
  box.appendChild(dim); box.appendChild(copy); box.appendChild(wide);

  const from = { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  const to = (x, y, by) => 'translate(' + x + 'px, ' + y + 'px) scale(' + by + ')';
  const moves = [];
  const run = (e, frames, duration, delay, fill) => {
    const a = e.animate(frames, { duration, delay: delay || 0, easing: 'linear', fill: fill || 'both' });
    a.pause();
    moves.push(a);
  };
  // What can't be seen at all isn't prepared either, and then holds everything
  // up when it's needed. One percent of it is enough for that, and too little
  // to notice.
  const unseen = lite ? 0.011 : 0;
  const length = upright ? (lite ? TURN_LITE : TURN) : (lite ? STRAIGHT_LITE : STRAIGHT);
  document.body.appendChild(box);
  if (upright) {
    // The size in the middle: half a TV's width, most of a phone's.
    const middle = Math.min(w > h ? w * 0.5 : w * 0.86, h * 0.6 * ratio), edge = length * 2 / 7, rest = length - edge;
    wide.style.borderRadius = px(parseFloat(corner) * base.width / middle / k);
    // Both sides are equally high where they change over, or the card would
    // seem to shrink. The depth is applied around the card itself (after the
    // way it has gone), so there it really is seen from the edge: no wider than a
    // line. Not quite 90 degrees, because an engine may leave out a layer
    // without any width and then has to prepare it when it comes round.
    const tall = (r.height + middle / ratio) / 2, gone = 0.58;
    const over = (x, y, deg, by) => 'translate(' + x + 'px, ' + y + 'px) perspective(' + middle * 3 + 'px) rotateY(' + deg + 'deg) scale(' + by + ')';
    const at = { x: from.x + (w / 2 - from.x) * gone, y: from.y + (h / 2 - from.y) * gone };
    run(copy, [{ transform: over(0, 0, 0, 1), easing: 'cubic-bezier(0.45, 0.05, 0.8, 0.7)' }, { transform: over(at.x - from.x, at.y - from.y, 89.9, tall / r.height) }], edge);
    // At one moment, not across it: a frame in between would show both sides.
    run(copy, [{ opacity: 1, easing: 'step-end' }, { opacity: 0 }], edge);
    run(wide, [{ opacity: unseen, easing: 'step-end' }, { opacity: 1 }], edge);
    // Facing us until its turn comes: from the edge there's nothing to prepare.
    const ready = over(at.x - base.x, at.y - base.y, 0, k * tall / high);
    run(wide, [{ transform: ready }, { transform: ready }], edge);
    run(wide, [{ transform: over(at.x - base.x, at.y - base.y, -89.9, k * tall / high), easing: 'cubic-bezier(0.2, 0.4, 0.3, 1)' },
      { transform: over(w / 2 - base.x, h / 2 - base.y, 0, k * middle / base.width), offset: 0.44, easing: 'cubic-bezier(0.5, 0, 0.15, 1)' },
      { transform: over(0, 0, 0, k) }], rest, edge, 'forwards');
  } else {
    // As wide as the card, or as high where the card is the less wide of the two.
    const by = Math.max(r.width / base.width, r.height / high), pull = 'cubic-bezier(0.45, 0.05, 0.15, 1)';
    // Not the card's own, enlarged with it: that looks far too round up close.
    wide.style.borderRadius = px(parseFloat(corner) / Math.sqrt(by) / k);
    run(copy, [{ transform: 'none', easing: pull }, { transform: to(base.x - from.x, base.y - from.y, base.width / r.width) }], length);
    run(copy, [{ opacity: 1 }, { opacity: 0 }], 120, 100);
    run(wide, [{ opacity: unseen }, { opacity: 1 }], 140, 20);
    run(wide, [{ transform: to(from.x - base.x, from.y - base.y, k * by), easing: pull }, { transform: to(0, 0, k) }], length);
  }
  // The rest of the screen steps back, and is gone when the page takes its place.
  const dark = lite || !upright ? 200 : DARK;
  run(dim, lite || !upright ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 0 }, { opacity: 0.8, offset: 0.7 }, { opacity: 1 }], dark);
  frame.style.visibility = 'hidden';
  // A page this one is opened from came in the same way: it's not the one
  // to wait for.
  [].forEach.call(document.querySelectorAll('.lm-details[data-step]'), (e) => e.removeAttribute('data-step'));
  root.add('lm-stepping');
  const p = { box, copy, wide, dim, k, base, length, lite, card: frame, since: performance.now(), waiting: true, fading: false, arrived: 0 };
  poster = p;
  const go = () => {
    p.waiting = false;
    p.since = performance.now();
    for (const a of moves) a.play();
    // Under the dark the page may be drawn, all but its words.
    // Not while it still moves on a slow TV, which works the styles out again.
    p.dark = setTimeout(() => { root.add('lm-step-words'); root.remove('lm-stepping'); }, lite ? length : dark + 20);
    // A page that takes this long has a line of its own to show.
    p.timer = setTimeout(() => leave(p, 0), 2300);
  };
  let left = lite ? DRAWN_LITE : DRAWN;
  const drawn = () => {
    if (poster !== p) return;
    if (left-- > 0 && performance.now() - p.since < 500) requestAnimationFrame(drawn); else go();
  };
  requestAnimationFrame(drawn);
  // Building the page keeps a slow TV from drawing for 0.2 s at a time (seen in
  // a GPU trace of a 2020 LG), so there the picture arrives first and stands
  // still over the work.
  return lite ? length : dark;
}
// -1: nothing moves. NaN: it only comes closer. Else how long after it set off
// to open the page.
export function lm_step_in(id, selector, url, blur) {
  lm_step_clear();
  if (still()) return -1;
  const at = document.querySelector(id ? '[data-focus-id="' + CSS.escape(id) + '"] .lm-card-art' : selector);
  const img = at && at.querySelector('img');
  if (!loaded(img) || !img.animate) return -1;
  const frame = at.closest('.lm-card-frame') || at, r = frame.getBoundingClientRect();
  const w = window.innerWidth, h = window.innerHeight;
  if (!r.width || !r.height || r.right < 0 || r.bottom < 0 || r.left > w || r.top > h) return -1;
  // Whichever box around the picture rounds its corners.
  let corner = '0px';
  for (let e = img, n = 0; e && n < 4; e = e.parentElement, n++) {
    const c = getComputedStyle(e).borderTopLeftRadius;
    if (parseFloat(c) > 0) { corner = c; break; }
  }
  if (url) {
    const hold = turn(img, frame, r, corner, url, blur);
    if (hold >= 0) return hold;
  }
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
  box.style.borderRadius = corner;
  box.appendChild(copy);
  document.body.appendChild(box);
  // Twice as large, but never past the edges of the screen.
  const grow = Math.max(1.05, Math.min(2, 0.94 * h / r.height, 0.94 * w / r.width));
  const x = (w / 2 - (r.left + r.width / 2)) * 0.55, y = (h / 2 - (r.top + r.height / 2)) * 0.55;
  box.animate([{ transform: 'none' }, { transform: 'translate(' + x + 'px, ' + y + 'px) scale(' + grow + ')' }],
    { duration: 420, easing: EASE, fill: 'both' });
  poster = { box, since: performance.now(), fading: false, timer: setTimeout(fade, 2000) };
  return NaN;
}

// The dimmed scene on top: { box, since, moving, ready, leaving, timer }.
let lights = null;
function lm_lights_clear() {
  if (!lights) return;
  clearTimeout(lights.timer);
  lights.box.remove();
  lights = null;
}
// Once the lights are down (450 ms) and the player is there. What's under it
// looks the same, so fading it brings in the controls and nothing else. That's
// only true once the name has arrived: a busy device draws its first frame
// late, and by the clock alone the name was still a few pixels off and seen
// twice.
function lights_leave() {
  const l = lights;
  if (!l || l.leaving) return;
  l.ready = true;
  if (l.moving && performance.now() - l.since < 2500) return;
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
  const write = (name, to, words) => {
    if (!name) return;
    if (name[0].Logo) add('img', to, name[1], name[0].Logo);
    // As text: it comes from the server.
    else add('div', to + ' ' + words, name[1]).textContent = name[0].Text;
  };
  write(lit.name, 'lm-lights-name', 'lm-lights-words');
  write(lit.stays, 'lm-lights-left', 'lm-spotlight-title');
  document.body.appendChild(box);
  // A player that never comes may not leave the screen covered.
  const l = lights = { box, since: performance.now(), moving: false, ready: false, leaving: false, timer: setTimeout(lights_leave, 3000) };
  const name = box.querySelector('.lm-lights-name');
  if (name && getComputedStyle(name).animationName !== 'none') {
    l.moving = true;
    name.addEventListener('animationend', () => {
      l.moving = false;
      if (l.ready && lights === l) lights_leave();
    });
  }
}

const rect = (r) => [r.left, r.top, r.width, r.height];
const inView = (r) => r.width > 0 && r.height > 0 && r.top >= 0 && r.left >= 0
  && r.bottom <= window.innerHeight && r.right <= window.innerWidth;
function place(img) {
  const css = getComputedStyle(img), at = css.objectPosition.split(' ').map((v) => v.endsWith('%') ? parseFloat(v) / 100 : 0.5);
  return { src: img.currentSrc || img.src, size: [img.naturalWidth, img.naturalHeight],
    space: rect(img.getBoundingClientRect()), at: [at[0], at.length > 1 ? at[1] : 0.5], cover: css.objectFit === 'cover' };
}
// The box around the words of `e`, and whether they take more than one line.
function ink(e) {
  const range = document.createRange();
  range.selectNodeContents(e);
  const lines = new Set([].map.call(range.getClientRects(), (r) => Math.round(r.top)));
  return { box: rect(range.getBoundingClientRect()), wraps: lines.size > 1 };
}
// Where the player will draw the name: its own top bar, laid out unseen for a
// moment. Working it out from the styles instead would go wrong the day one of
// them changes, and the name would jump when the player's own takes over.
function seat(logo, title, under) {
  const make = (tag, name, into, text) => {
    const e = document.createElement(tag);
    e.className = name;
    if (text) e.textContent = text;
    into.appendChild(e);
    return e;
  };
  const player = make('div', 'lm-player', document.querySelector('.lm-app') || document.body);
  player.style.visibility = 'hidden';
  const top = make('div', 'lm-player-top', player);
  make('div', 'lm-icon-button', top);
  const block = make('div', 'lm-player-title', top);
  const e = logo ? make('div', 'lm-player-logo', block) : make('h1', '', block, title);
  if (logo) {
    // As large as the picture gets: its own size, or what the player allows.
    const css = getComputedStyle(e), w = logo.naturalWidth, h = logo.naturalHeight;
    const by = Math.min(1, parseFloat(css.maxWidth) / w || 1, parseFloat(css.maxHeight) / h || 1);
    e.style.width = w * by + 'px';
    e.style.height = h * by + 'px';
  }
  if (under) make('p', '', block, under);
  const box = rect(e.getBoundingClientRect()), words = logo ? { box, wraps: false } : ink(e);
  const out = { space: box, ink: words.box, wraps: words.wraps, color: getComputedStyle(e).color };
  player.remove();
  return out;
}
export function lm_scene(ids, has_logo, name, under) {
  if (still()) return undefined;
  // Play can be pressed while the page's words are still coming in: everything
  // goes to its place first.
  lm_step_clear();
  const scene = [].find.call(document.querySelectorAll('[data-scene]'), (e) => ids.includes(e.getAttribute('data-scene')));
  const img = scene && scene.querySelector('img');
  if (!loaded(img)) return undefined;
  // Scrolled away for the most part: there's nothing to carry on from.
  const r = img.getBoundingClientRect(), h = window.innerHeight;
  if (Math.min(r.bottom, h) - Math.max(r.top, 0) < h * 0.4) return undefined;
  const out = { view: [window.innerWidth, h], picture: place(img), logo: null, title: null, seat: null };
  const words = scene.closest('.lm-details, .lm-spotlight');
  const text = words && (words.querySelector('.lm-details-body') || words.querySelector('.lm-hero-text[data-state="active"]'));
  const logo = text && text.querySelector('.lm-logo'), title = text && text.querySelector('.lm-spotlight-title');
  if (loaded(logo) && inView(logo.getBoundingClientRect())) {
    out.logo = place(logo);
    if (has_logo) out.seat = seat(logo, name, under);
  } else if (!logo && title) {
    // As wide as its words, not as the column they stand in.
    const words = ink(title), [x, y, w, tall] = words.box;
    if (inView({ left: x, top: y, width: w, height: tall, right: x + w, bottom: y + tall })) {
      out.title = { text: title.textContent, space: words.box, wraps: words.wraps };
      if (!has_logo && title.textContent === name) out.seat = seat(null, name, under);
    }
  }
  return JSON.stringify(out);
}
"#)]
    extern "C" {
        pub fn lm_step_in(id: &str, selector: &str, wide: &str, blur: &str) -> f64;
        pub fn lm_step_moving() -> bool;
        pub fn lm_step_waiting() -> bool;
        pub fn lm_step_select();
        pub fn lm_step_expect(wide: &str, room: bool) -> bool;
        pub fn lm_step_arrived();
        pub fn lm_step_clear();
        pub fn lm_lights(lit: &str);
        pub fn lm_lights_ready();
        pub fn lm_scene(ids: Vec<String>, logo: bool, title: &str, under: &str) -> Option<String>;
    }
}
