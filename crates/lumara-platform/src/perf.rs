//! Performance signals: what the device is, and how smoothly it draws.
//!
//! Feeds the motion tiers (CLAUDE.md §12): the UI picks Lite, Standard,
//! Cinematic or Cinematic+ from these numbers and steps down when frames drop.
//! Nothing here leaves the device.
//!
//! - [`signals`]: CPU cores (`navigator.hardwareConcurrency`), memory
//!   (`navigator.deviceMemory`, Chromium only and rounded by the browser),
//!   screen size and pixel ratio, and the system's accessibility and
//!   appearance preferences (reduce motion, light or dark, more contrast).
//! - [`watch_preferences`]: tells the app when one of those system
//!   preferences changes, so Automatic settings follow it live.
//! - [`sample_frames`]: frame-to-frame times from `requestAnimationFrame`
//!   over a short window, which also reveals the refresh rate (8.3 ms at
//!   120 Hz, 16.7 ms at 60 Hz).

/// Static facts about the device.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DeviceSignals {
    /// Logical CPU cores, if the browser says.
    pub cores: Option<u32>,
    /// Memory in GB (browsers round to 0.25–8), if the browser says.
    pub memory_gb: Option<f64>,
    /// Screen size in physical pixels.
    pub screen_width: u32,
    /// Screen height in physical pixels.
    pub screen_height: u32,
    /// The system "reduce motion" accessibility setting is on.
    pub prefers_reduced_motion: bool,
    /// The system's appearance: `Some(true)` light, `Some(false)` dark,
    /// `None` when the engine doesn't say (Chromium before 76, so 2020 TVs)
    /// or in a TV app, where "light" only means nobody chose.
    pub prefers_light: Option<bool>,
    /// The system asks for more contrast (`prefers-contrast: more`) or forces
    /// its own colours (Windows high contrast, `forced-colors: active`).
    pub prefers_more_contrast: bool,
    /// The main pointer is a finger (`(pointer: coarse)`).
    pub coarse_pointer: bool,
    /// Some pointer can hover precisely, e.g. a mouse (`(any-pointer: fine)`).
    pub fine_pointer: bool,
}

/// Reads the static signals.
pub fn signals() -> DeviceSignals {
    #[cfg(target_arch = "wasm32")]
    {
        use js_sys::Reflect;
        use wasm_bindgen::JsValue;
        let Some(window) = web_sys::window() else {
            return DeviceSignals::default();
        };
        let nav = window.navigator();
        let number = |name: &str| {
            Reflect::get(&nav, &JsValue::from_str(name))
                .ok()
                .and_then(|v| v.as_f64())
        };
        let dpr = window.device_pixel_ratio().max(1.0);
        let (w, h) = window
            .screen()
            .map(|s| (s.width().unwrap_or(0), s.height().unwrap_or(0)))
            .unwrap_or((0, 0));
        DeviceSignals {
            cores: number("hardwareConcurrency")
                .map(|c| c as u32)
                .filter(|c| *c > 0),
            memory_gb: number("deviceMemory").filter(|m| *m > 0.0),
            screen_width: (w as f64 * dpr).round() as u32,
            screen_height: (h as f64 * dpr).round() as u32,
            prefers_reduced_motion: matches(&window, "(prefers-reduced-motion: reduce)"),
            // Both queries are checked: an engine that doesn't know the
            // feature matches neither, which means "no preference".
            prefers_light: if matches(&window, "(prefers-color-scheme: dark)") {
                Some(false)
            } else if !crate::packaged::is_packaged()
                && matches(&window, "(prefers-color-scheme: light)")
            {
                // Not in TV apps: engines answer "light" when nobody chose
                // anything (seen on webOS 26, Chromium 132), and a TV without
                // a choice should be Dark.
                Some(true)
            } else {
                None
            },
            prefers_more_contrast: matches(&window, "(prefers-contrast: more)")
                || matches(&window, "(forced-colors: active)"),
            coarse_pointer: matches(&window, "(pointer: coarse)"),
            fine_pointer: matches(&window, "(any-pointer: fine)"),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        DeviceSignals::default()
    }
}

/// The media queries whose changes [`watch_preferences`] reports.
#[cfg(target_arch = "wasm32")]
const WATCHED: [&str; 4] = [
    "(prefers-color-scheme: dark)",
    "(prefers-reduced-motion: reduce)",
    "(prefers-contrast: more)",
    "(forced-colors: active)",
];

/// Calls `on_change` whenever the system switches light/dark, reduce motion
/// or contrast, so settings left on Automatic follow it without a reload.
///
/// Meant to be called once at start-up: the listeners live as long as the
/// page (their closures are deliberately leaked, a few bytes once). Uses
/// `MediaQueryList.addListener`, the form Chromium 68/69 on 2020 TVs still
/// understands (`addEventListener` on it arrived in Chromium 76).
pub fn watch_preferences(on_change: impl Fn() + 'static) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        use wasm_bindgen::closure::Closure;
        let Some(window) = web_sys::window() else {
            return;
        };
        let on_change = std::rc::Rc::new(on_change);
        for query in WATCHED {
            let Ok(Some(list)) = window.match_media(query) else {
                continue;
            };
            let f = on_change.clone();
            let cb = Closure::<dyn Fn()>::new(move || f());
            if list
                .add_listener_with_opt_callback(Some(cb.as_ref().unchecked_ref()))
                .is_ok()
            {
                cb.forget();
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = on_change;
    }
}

/// Pixels the engine really draws per CSS pixel, for sizing pictures.
///
/// Usually `devicePixelRatio`. LG's 2020 4K TVs (webOS 5) report 2 there
/// because of the panel, but draw web apps at 1920x1080 and let the TV scale
/// the result up; their media queries tell the truth (`1dppx` matches, `2dppx`
/// doesn't; measured on a 65UN6950). Believing the 2 made Lumara fetch and
/// decode 3840-wide backdrops that were shrunk before anyone saw them.
/// A zoomed browser (say 1.5) never matches `1dppx`, so it isn't affected.
#[cfg(target_arch = "wasm32")]
pub fn drawn_pixel_ratio(window: &web_sys::Window) -> f64 {
    if matches(window, "(resolution: 1dppx)") {
        1.0
    } else {
        window.device_pixel_ratio().max(1.0)
    }
}

#[cfg(target_arch = "wasm32")]
fn matches(window: &web_sys::Window, query: &str) -> bool {
    window
        .match_media(query)
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// Collects frame-to-frame times (ms) for about `window_ms`. Returns an
/// empty list outside a browser or when the page is hidden (browsers pause
/// `requestAnimationFrame` in background tabs).
pub async fn sample_frames(window_ms: u32) -> Vec<f64> {
    #[cfg(target_arch = "wasm32")]
    {
        let p = web::lm_sample_frames(window_ms);
        match wasm_bindgen_futures::JsFuture::from(p).await {
            Ok(v) => js_sys::Array::from(&v)
                .iter()
                .filter_map(|x| x.as_f64())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = window_ms;
        Vec::new()
    }
}

/// Waits for the next picture the browser is about to draw and returns its
/// time (ms since the page opened, the same for everyone who waited for it).
/// Hidden pages draw nothing, so there it returns after a short while.
pub async fn next_frame() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::JsFuture::from(web::lm_next_frame())
            .await
            .ok()
            .and_then(|t| t.as_f64())
            .unwrap_or_default()
    }
    // Off the web there are no pictures to wait for: every call is a new one.
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        static CALLS: AtomicU32 = AtomicU32::new(0);
        CALLS.fetch_add(1, Ordering::Relaxed).into()
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
export function lm_sample_frames(ms) {
  return new Promise((resolve) => {
    if (document.hidden) { resolve([]); return; }
    const deltas = [];
    let last = null;
    let start = null;
    function frame(t) {
      if (start === null) start = t;
      if (last !== null) deltas.push(t - last);
      last = t;
      if (t - start < ms) requestAnimationFrame(frame); else resolve(deltas);
    }
    requestAnimationFrame(frame);
  });
}
export function lm_next_frame() {
  return new Promise((resolve) => {
    // Whichever comes first; resolving a second time does nothing.
    const late = setTimeout(() => resolve(performance.now()), 250);
    requestAnimationFrame((t) => { clearTimeout(late); resolve(t); });
  });
}
"#)]
    extern "C" {
        pub fn lm_next_frame() -> js_sys::Promise;
        pub fn lm_sample_frames(ms: u32) -> js_sys::Promise;
    }
}
