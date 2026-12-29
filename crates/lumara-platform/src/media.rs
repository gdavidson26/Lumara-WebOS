//! Runs the media capability probe defined in `lumara-playback`.
//!
//! The questions and how to read the answers live in
//! [`lumara_playback::caps`]; this module only asks them. In a browser:
//! `HTMLVideoElement.canPlayType()` for files the `<video>` element opens and
//! `MediaSource.isTypeSupported()` (or Safari's `ManagedMediaSource`) for what
//! hls.js can play. Display facts come from `screen`, `devicePixelRatio` and
//! the `(dynamic-range: high)` media query.
//!
//! The probe is cheap (a few dozen synchronous calls) but the answers don't
//! change while the app runs, so callers keep the result for the session.

use lumara_playback::ProbeReport;

/// Asks the device what it can play. Outside a browser (native test builds)
/// every answer is "no".
pub fn probe() -> ProbeReport {
    #[cfg(target_arch = "wasm32")]
    {
        web::probe()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ProbeReport::default()
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use js_sys::{Function, Reflect};
    use lumara_playback::caps::ProbeApi;
    use lumara_playback::webos::WebOsTv;
    use lumara_playback::{ProbeReport, probe_queries};
    use wasm_bindgen::{JsCast, JsValue};

    use crate::engine::EngineInfo;

    /// `MediaSource`, or `ManagedMediaSource` on iPhone (iOS 17.1+), which
    /// hls.js also supports.
    fn media_source_class(window: &web_sys::Window) -> Option<JsValue> {
        ["MediaSource", "ManagedMediaSource"]
            .iter()
            .filter_map(|name| Reflect::get(window, &JsValue::from_str(name)).ok())
            .find(|v| v.is_function())
    }

    fn mse_supports(class: &JsValue, mime: &str) -> bool {
        let Ok(f) = Reflect::get(class, &JsValue::from_str("isTypeSupported")) else {
            return false;
        };
        let Some(f) = f.dyn_ref::<Function>() else {
            return false;
        };
        f.call1(class, &JsValue::from_str(mime))
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    /// The TV's panel size from LG's system object: a JSON text with
    /// `screenWidth` and `screenHeight` (3840 x 2160 on both a webOS 5 and a
    /// webOS 26 4K set). Only an installed app gets it, not the browser.
    fn webos_panel() -> Option<(u32, u32)> {
        let info = crate::tv::webos_device_info()?;
        let side = |name: &str| {
            Reflect::get(&info, &JsValue::from_str(name))
                .ok()
                .and_then(|v| v.as_f64())
                .filter(|v| (640.0..=16384.0).contains(v))
                .map(|v| v as u32)
        };
        Some((side("screenWidth")?, side("screenHeight")?))
    }

    pub(super) fn probe() -> ProbeReport {
        let mut report = ProbeReport::default();
        let Some(window) = web_sys::window() else {
            return report;
        };
        let Some(document) = window.document() else {
            return report;
        };
        let video = document
            .create_element("video")
            .ok()
            .and_then(|e| e.dyn_into::<web_sys::HtmlMediaElement>().ok());
        let mse = media_source_class(&window);
        report.has_mse = mse.is_some();

        for q in probe_queries() {
            match q.api {
                ProbeApi::CanPlayType => {
                    // "maybe" and "probably" both count; "" means no.
                    let yes = video
                        .as_ref()
                        .is_some_and(|v| !v.can_play_type(&q.mime).is_empty());
                    report.can_play.insert(q.mime, yes);
                }
                ProbeApi::MediaSource => {
                    let yes = mse.as_ref().is_some_and(|m| mse_supports(m, &q.mime));
                    report.mse.insert(q.mime, yes);
                }
            }
        }

        let dpr = window.device_pixel_ratio().max(1.0);
        if let Ok(screen) = window.screen() {
            report.screen_width = (screen.width().unwrap_or(0) as f64 * dpr).round() as u32;
            report.screen_height = (screen.height().unwrap_or(0) as f64 * dpr).round() as u32;
        }
        let engine =
            EngineInfo::from_user_agent(&window.navigator().user_agent().unwrap_or_default());
        if engine.platform == lumara_core::Platform::WebOs {
            report.webos = Some(WebOsTv {
                chromium: engine.chromium_major,
            });
            // `screen` and the pixel ratio describe the 1080p layer web apps
            // draw on, not the panel: a 2023 4K set answers 1920x1080 at
            // ratio 1, and would only ever get 4K films shrunk by the server.
            if let Some((w, h)) = webos_panel() {
                (report.screen_width, report.screen_height) = (w, h);
            }
        }
        report.hdr_display = window
            .match_media("(dynamic-range: high)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        report
    }
}
