//! The start-up splash drawn by the HTML shell.
//!
//! `index.html` (web) and `tv/index.html` (TV packages) both contain a
//! `<div id="lm-boot">` showing the full Lumara logo. It is plain HTML, so it
//! is on screen while the WebAssembly module is still downloading, which is
//! the slow part of opening Lumara Web from a server for the first time. The
//! app keeps it up while it signs back in to the saved server and then takes
//! it away in one of two ways:
//!
//! - [`dismiss_splash`] fades it out, for a person who is signed in already;
//! - [`leave_splash`] moves from the logo into the server and profile screens
//!   (user decision 2026-12-26: Glide on TVs, Press play everywhere else).
//!
//! The element lives outside the Dioxus root on purpose: Dioxus never renders
//! or diffs it, so the splash can't flicker when the first screen mounts.

/// Id of the splash element in both HTML shells.
pub const SPLASH_ID: &str = "lm-boot";

/// How long the fade-out takes. Must match the `transition` on `#lm-boot` in
/// both HTML shells; the element is removed once it has finished.
pub const FADE_MS: i32 = 320;

/// How many times slower than its natural 460 ms Glide runs: 2.3 seconds, the
/// "Slow" speed the user picked for TVs (2026-12-26). The remote works from
/// the first frame, and the first key press brings the rest up to full speed.
pub const GLIDE_SLOWDOWN: f64 = 5.0;

/// How the splash gives way to the first screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplashExit {
    /// "Glide": the big logo shrinks and moves up to the small one's place
    /// while the screen rises into the room it leaves.
    Glide,
    /// "Press play": the view moves forward through the logo's play triangle.
    PressPlay,
    /// A plain fade, when motion is off or reduced.
    Fade,
}

/// Addresses of the splash art in layers (see `make_brand.py`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplashArt {
    /// The art without the logo.
    pub plate: String,
    /// The L.
    pub mark: String,
    /// The wordmark.
    pub word: String,
}

/// Fades the start-up splash out and removes it. Safe to call more than once,
/// while [`leave_splash`] is running (it carries on), and when there is no
/// splash (native shells, tests).
pub fn dismiss_splash() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        use wasm_bindgen::closure::Closure;

        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(el) = window
            .document()
            .and_then(|d| d.get_element_by_id(SPLASH_ID))
        else {
            return;
        };
        // Already on its way out: a second call must not schedule a second removal.
        if el.class_list().contains("lm-boot-out") || el.has_attribute("data-leaving") {
            return;
        }
        let _ = el.class_list().add_1("lm-boot-out");
        let remove = Closure::once_into_js(move || el.remove());
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            remove.unchecked_ref(),
            FADE_MS + 40,
        );
    }
}

/// Animates from the splash into the entry screen that is already mounted
/// underneath (`.lm-entry`, see lumara-ui's `screens::entry`). Does nothing
/// when the splash is gone or on its way out. Falls back to the plain fade
/// if the art doesn't load in time or the engine can't animate.
pub fn leave_splash(exit: SplashExit, art: &SplashArt) {
    if exit == SplashExit::Fade {
        dismiss_splash();
        return;
    }
    #[cfg(target_arch = "wasm32")]
    js::lm_leave_splash(
        exit == SplashExit::Glide,
        if exit == SplashExit::Glide {
            GLIDE_SLOWDOWN
        } else {
            1.0
        },
        &art.plate,
        &art.mark,
        &art.word,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = art;
}

/// The animations, in JavaScript because they are a few Web Animations
/// calls on elements outside Dioxus. Only `transform` and `opacity` move.
///
/// What the TVs taught us (measured on a 2020 and a 2023 LG, 2026-12-26):
/// - every layer is set up paused at its first frame, which looks like the
///   splash at rest, and starts once the TV has drawn a few frames on time.
///   Otherwise it draws the layers for the first time while they move, with
///   the app's own start-up still going on, and drops those frames;
/// - the soft light is a 256 px canvas. Scaling a CSS gradient redraws it at
///   its largest size and froze the 2023 TV for up to 183 ms.
#[cfg(target_arch = "wasm32")]
mod js {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_leave_splash(glide, slowdown, plateUrl, markUrl, wordUrl) {
  const splash = document.getElementById('lm-boot');
  if (!splash || splash.classList.contains('lm-boot-out') || splash.hasAttribute('data-leaving')) return;
  splash.setAttribute('data-leaving', '');
  // The app underneath is usable from here on.
  splash.style.pointerEvents = 'none';
  const fade = () => {
    splash.classList.add('lm-boot-out');
    setTimeout(() => splash.remove(), 360);
  };

  const runs = [], moved = [], extras = [];
  let left = 0, over = false;
  // Sets up one movement, paused at its first frame. Times are at natural speed.
  const run = (node, frames, delay, time, easing) => {
    const a = node.animate(frames, { delay: delay * slowdown, duration: time * slowdown, easing: easing || 'linear', fill: 'both' });
    a.pause();
    a.onfinish = () => { if (--left === 0) finish(); };
    node.style.willChange = 'transform, opacity';
    runs.push(a); moved.push(node); left++;
  };
  // A key or a touch during a slowed run: the rest goes at natural speed.
  const hurry = () => runs.forEach((a) => { a.playbackRate = slowdown; });
  // The logo flies above everything. If its screen closes on the way (someone
  // picked a profile at once), it goes with it instead of lying over Home.
  let gone = null;
  const finish = () => {
    if (over) return;
    over = true;
    if (gone) gone.disconnect();
    window.removeEventListener('keydown', hurry, true);
    window.removeEventListener('pointerdown', hurry, true);
    splash.remove();
    extras.forEach((n) => n.remove());
    moved.forEach((n) => { n.style.willChange = ''; });
    runs.forEach((a) => { a.onfinish = null; a.cancel(); });
  };

  // The splash art is one 1536 x 1024 picture, drawn like background-size:
  // cover (150% of the width on portrait screens; see the HTML shell). The
  // layers go exactly over it, in the art's own pixels.
  const W = 1536, H = 1024, MARK = [588, 207, 376, 378], WORD = [349, 630, 848, 104];
  // The middle of the play triangle, which Press play moves through.
  const PLAY = [824, 379.4];
  const box = splash.getBoundingClientRect();
  const portrait = matchMedia('(max-aspect-ratio: 1/1)').matches;
  const scale = portrait ? 1.5 * box.width / W : Math.max(box.width / W, box.height / H);
  const ox = (box.width - W * scale) / 2, oy = (box.height - H * scale) / 2;
  const layer = (url, r, z) => {
    const i = new Image();
    i.src = url; i.alt = '';
    const l = Math.round(ox + r[0] * scale), t = Math.round(oy + r[1] * scale);
    i.style.cssText = 'position:absolute;z-index:' + z + ';left:' + l + 'px;top:' + t
      + 'px;width:' + (Math.round(ox + (r[0] + r[2]) * scale) - l)
      + 'px;height:' + (Math.round(oy + (r[1] + r[3]) * scale) - t)
      + 'px;transform-origin:' + (PLAY[0] - r[0]) / r[2] * 100 + '% ' + (PLAY[1] - r[1]) / r[3] * 100 + '%';
    return i;
  };
  const plate = layer(plateUrl, [0, 0, W, H], 0), mark = layer(markUrl, MARK, 2), word = layer(wordUrl, WORD, 2);
  const ready = Promise.all([plate, mark, word].map((i) => i.decode()));
  const late = new Promise((_, no) => setTimeout(() => no(new Error('late')), 1500));

  Promise.race([ready, late]).then(() => {
    const entry = document.querySelector('.lm-entry');
    const brand = entry && entry.querySelector('.lm-entry-brand');
    const stage = entry && entry.querySelector('.lm-entry-stage');
    if (!brand || !stage || !stage.children.length || !splash.animate) { fade(); return; }
    const foot = entry.querySelector('.lm-entry-foot');
    const app = document.querySelector('.lm-app');
    const light = app.getAttribute('data-theme') === 'light';
    [plate, mark, word].forEach((n) => splash.appendChild(n));
    gone = new MutationObserver(() => { if (!entry.isConnected) finish(); });
    gone.observe(app, { childList: true, subtree: true });

    if (glide) {
      const at = (x, y, sx, sy) => ({ transform: 'translate(' + x + 'px,' + y + 'px) scale(' + sx + ',' + sy + ')' });
      const path = 'cubic-bezier(.2,.7,.1,1)';
      const m = mark.getBoundingClientRect(), b = brand.getBoundingClientRect();
      // The big mark's picture has a clear margin (16 px) that the small one lacks.
      const x = m.width * 16 / 376, y = m.height * 16 / 378, w = m.width - 2 * x, h = m.height - 2 * y;
      const sx = b.width / w, sy = b.height / h;
      // Both logos fly outside their parents, so neither fades with them. The
      // small one is a copy: the original belongs to Dioxus and stays put.
      const small = brand.cloneNode();
      small.removeAttribute('class');
      const place = (n, r, z) => {
        n.style.cssText = 'position:fixed;margin:0;pointer-events:none;transform-origin:0 0;z-index:' + z
          + ';left:' + r.left + 'px;top:' + r.top + 'px;width:' + r.width + 'px;height:' + r.height + 'px';
        document.body.appendChild(n);
        extras.push(n);
      };
      place(mark, m, 2147483001);
      place(small, b, 2147483002);
      run(brand, [{ opacity: 0 }, { opacity: 0 }], 0, 460);
      // One path and one easing for both, so they overlap on every frame.
      run(mark, [at(0, 0, 1, 1), at(b.left - m.left - x * sx, b.top - m.top - y * sy, sx, sy)], 0, 440, path);
      run(small, [at(m.left + x - b.left, m.top + y - b.top, 1 / sx, 1 / sy), at(0, 0, 1, 1)], 0, 440, path);
      // The small logo covers the big one before that one leaves, so nothing
      // dips. Earlier on Light, where pale glass vanishes against the screen.
      run(small, [{ opacity: 0 }, { opacity: 1 }], light ? 20 : 60, light ? 90 : 140);
      run(mark, [{ opacity: 1 }, { opacity: 0 }], light ? 80 : 170, 70);
      run(word, [{ opacity: 1 }, { opacity: 0 }], 0, 80);
      // Dark: the same art lies underneath, so only the extra light leaves.
      // Light: fading dark into light turns grey, so the splash drops away as
      // one sheet instead.
      if (light) run(splash, [at(0, 0, 1, 1), at(0, box.height, 1, 1)], 0, 320, 'cubic-bezier(.45,0,.2,1)');
      else run(splash, [{ opacity: 1 }, { opacity: 0 }], 0, 220);
      // The higher the first piece sits, the longer the logo needs to clear it.
      const top = stage.children[0].getBoundingClientRect().top;
      const start = 40 + 100 * Math.min(1, Math.max(0, (m.bottom - y - top) / (m.bottom - y - b.bottom)));
      Array.from(stage.children).concat(foot ? [foot] : []).forEach((n, i) => {
        run(n, [{ opacity: 0, transform: 'translateY(.75rem)' }, { opacity: 1, transform: 'none' }], start + i * 22, 200, 'cubic-bezier(.2,.6,.3,1)');
      });
    } else {
      const near = 'cubic-bezier(.2,.7,.2,1)';
      // The logo comes at the viewer as one object; the art behind it stays
      // still, as the door frame.
      const push = [{ transform: 'none' }, { transform: 'scale(1.55)' }];
      [mark, word].forEach((n) => run(n, push, 0, 240, 'cubic-bezier(.4,.15,.7,.8)'));
      run(mark, [{ opacity: 1 }, { opacity: 0 }], 50, 130);
      run(word, [{ opacity: 1 }, { opacity: 0 }], 10, 110);
      if (light) {
        // Light opens from the triangle and swallows the logo, until the
        // splash is the screen's own color; only then does it fade.
        const bg = getComputedStyle(app).getPropertyValue('--lm-bg').trim();
        const c = document.createElement('canvas');
        c.width = c.height = 256;
        const g = c.getContext('2d'), r = g.createRadialGradient(128, 128, 0, 128, 128, 128);
        [[0, bg], [.46, bg], [.68, 'rgba(246,214,170,.75)'], [1, 'rgba(242,182,109,0)']].forEach((s) => r.addColorStop(s[0], s[1]));
        g.fillStyle = r;
        g.fillRect(0, 0, 256, 256);
        const size = .24 * Math.max(box.width, box.height);
        c.style.cssText = 'position:absolute;z-index:3;width:' + size + 'px;height:' + size + 'px;left:'
          + (ox + PLAY[0] * scale - size / 2) + 'px;top:' + (oy + PLAY[1] * scale - size / 2) + 'px';
        splash.appendChild(c);
        run(c, [{ opacity: 0, transform: 'scale(.3)' }, { opacity: 1, offset: .15 }, { opacity: 1, transform: 'scale(14)' }], 40, 180, 'cubic-bezier(.5,0,.5,1)');
        run(splash, [{ opacity: 1 }, { opacity: 0 }], 185, 90);
      } else {
        run(splash, [{ opacity: 1 }, { opacity: 0 }], 150, 140);
      }
      // The app is already there, slightly farther away, and comes forward.
      (foot ? [stage, foot] : [stage]).forEach((n) => run(n, [{ opacity: 0, transform: 'scale(.95)' }, { opacity: 1, offset: .4 }, { opacity: 1, transform: 'none' }], 150, 330, near));
      run(brand, [{ opacity: 0, transform: 'scale(.8)' }, { opacity: 1, transform: 'none' }], 220, 260, near);
    }

    // Start once the device draws steadily: the app is still finishing its own
    // start-up, and a stall is far easier to see in a moving logo than in one
    // at rest. Never wait longer than half a second.
    const from = performance.now();
    let drawn = 0, steady = 0, last = from;
    const hold = (now) => {
      if (over) return;
      drawn++;
      // The layers cover the flat picture by now. Taking it away repaints the
      // whole screen, so that happens here and not while things move.
      if (drawn === 3) splash.style.backgroundImage = 'none';
      steady = drawn > 3 && now - last < 25 ? steady + 1 : 0;
      last = now;
      if (steady < 4 && now - from < 500) { requestAnimationFrame(hold); return; }
      splash.style.backgroundImage = 'none';
      window.addEventListener('keydown', hurry, true);
      window.addEventListener('pointerdown', hurry, true);
      runs.forEach((a) => a.play());
      // In case an engine never reports the end of an animation.
      setTimeout(finish, 480 * slowdown + 1500);
    };
    requestAnimationFrame(hold);
  }).catch(fade);
}
"#)]
    extern "C" {
        pub fn lm_leave_splash(glide: bool, slowdown: f64, plate: &str, mark: &str, word: &str);
    }
}
