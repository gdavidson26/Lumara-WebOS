//! # lumara-devtools
//!
//! **Maintainer-only.** This crate is linked only when `lumara-ui` is built
//! with the `devtools` feature (`cargo xtask package <os> --dev`). Public
//! release builds never include it: the code is absent, not hidden, and the
//! release CI gate fails any artifact containing [`LUMARA_DEVTOOLS_MARKER`].
//!
//! What's here (Phase 1):
//! - [`use_fps`]: frames-per-second measured with `requestAnimationFrame`.
//! - [`log`] / [`recent_logs`]: an in-memory ring buffer the panel shows as a
//!   live console. It never leaves the device. Callers must pass already
//!   redacted text (no tokens, keys or server URLs), same as everywhere else.
//! - [`DEV_CSS`]: styles for the panel and the focus-outline debugger.
//!
//! The panel itself lives in `lumara-ui` (`dev.rs`) because it reads UI state
//! (focus registry, settings); it composes the pieces from this crate.
//! Planned next: the redacted network inspector (Phase 2, with the HTTP
//! client) and the playback lab (Phase 3).

use std::cell::RefCell;
use std::collections::VecDeque;

use dioxus::prelude::*;

/// Marker string embedded in every build that includes the dev tools.
///
/// The release workflow scans each release artifact for this exact string and
/// fails the release if it is found, guaranteeing dev tools never ship publicly.
pub const LUMARA_DEVTOOLS_MARKER: &str = "LUMARA_DEVTOOLS_MARKER::v1";

/// How many log lines the console keeps.
const LOG_CAPACITY: usize = 200;

thread_local! {
    static LOGS: RefCell<VecDeque<String>> = RefCell::new(VecDeque::with_capacity(LOG_CAPACITY));
}

/// Appends a line to the dev console. Pass redacted text only.
pub fn log(line: impl Into<String>) {
    LOGS.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() == LOG_CAPACITY {
            l.pop_front();
        }
        l.push_back(line.into());
    });
}

/// The most recent `n` log lines, newest last.
pub fn recent_logs(n: usize) -> Vec<String> {
    LOGS.with(|l| {
        let l = l.borrow();
        l.iter().skip(l.len().saturating_sub(n)).cloned().collect()
    })
}

/// Measures frames per second, updated once a second.
///
/// Uses a tiny `requestAnimationFrame` loop in the page (the platform API for
/// frame timing) and sends the result back to Rust.
pub fn use_fps() -> Signal<f64> {
    let mut fps = use_signal(|| 0.0);
    use_future(move || async move {
        let mut eval = document::eval(
            r#"
            let frames = 0, last = performance.now();
            function tick(now) {
              frames++;
              if (now - last >= 1000) { dioxus.send(frames * 1000 / (now - last)); frames = 0; last = now; }
              requestAnimationFrame(tick);
            }
            requestAnimationFrame(tick);
            "#,
        );
        while let Ok(v) = eval.recv::<f64>().await {
            fps.set(v);
        }
    });
    fps
}

/// Counts DOM elements (a quick proxy for render cost on TVs).
pub async fn dom_node_count() -> u64 {
    document::eval("return document.getElementsByTagName('*').length;")
        .await
        .ok()
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

/// Styles for the dev panel and the focus-outline debugger. Injected only in
/// dev builds, so none of this reaches release CSS.
pub const DEV_CSS: &str = r#"
.lm-dev {
  position: fixed; top: 2vh; right: 1.5vw; bottom: 2vh; z-index: 50;
  width: 26rem; padding: 0.75rem 1rem; overflow-y: auto;
  background: rgba(8, 9, 12, 0.92); color: #e8e6e1;
  border: 1px solid rgba(255,255,255,0.12); border-radius: 0.75rem;
  font: 0.6rem/1.45 ui-monospace, "SFMono-Regular", Consolas, monospace;
}
.lm-dev h4 { margin: 0.75rem 0 0.25rem; font-size: 0.65rem; color: #f2b66d; text-transform: uppercase; letter-spacing: 0.06em; }
.lm-dev table { width: 100%; border-collapse: collapse; }
.lm-dev td { padding: 0.05rem 0.25rem 0.05rem 0; vertical-align: top; word-break: break-all; }
.lm-dev td:first-child { color: #9a978f; white-space: nowrap; }
.lm-dev-title { display: flex; justify-content: space-between; font-weight: 700; }
.lm-dev-log { white-space: pre-wrap; color: #bdbab3; }
.lm-dev button { margin-top: 0.35rem; font: inherit; color: inherit; background: rgba(255,255,255,0.08); border: 1px solid rgba(255,255,255,0.15); border-radius: 0.3rem; padding: 0.15rem 0.5rem; cursor: pointer; }
"#;
