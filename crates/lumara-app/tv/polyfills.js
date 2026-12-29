// Polyfills for 2020 TV web engines (Chromium 68 on webOS 5, Chromium 69 on
// Tizen 5.5). Only APIs the generated wasm-bindgen / Dioxus glue calls without
// a fallback belong here; each one lists why. Keep this file tiny: it runs
// before anything else on every launch.

(function (g) {
  // globalThis: Chrome 71. wasm-bindgen looks up the global object through it.
  if (typeof g.globalThis === 'undefined') {
    g.globalThis = g;
  }

  // queueMicrotask: Chrome 71. wasm-bindgen-futures schedules every Rust
  // async task with it, so without it nothing async would ever run.
  if (typeof g.queueMicrotask !== 'function') {
    g.queueMicrotask = function (cb) {
      Promise.resolve().then(cb).catch(function (e) {
        setTimeout(function () { throw e; }, 0);
      });
    };
  }

  // WeakRef: Chrome 84. Dioxus creates one for each `document::eval`, which
  // only the developer panel uses. Holding on to that small object is harmless.
  if (typeof g.WeakRef === 'undefined') {
    g.WeakRef = function (target) {
      this.deref = function () { return target; };
    };
  }
})(typeof self !== 'undefined' ? self : window);
