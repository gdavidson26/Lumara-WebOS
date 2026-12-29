//! The maintainer dev panel overlay.
//!
//! Compiled for real only with the `devtools` feature. Without it,
//! [`DevOverlay`] is an empty component so the shell can reference it
//! unconditionally; `crate::devtools_enabled()` is a compile-time `false`
//! there, so it's never even rendered.

#[cfg(not(feature = "devtools"))]
use dioxus::prelude::*;

#[cfg(feature = "devtools")]
mod enabled {
    use dioxus::prelude::*;
    use lumara_core::settings::{self, Source};
    use lumara_devtools::{DEV_CSS, LUMARA_DEVTOOLS_MARKER, dom_node_count, recent_logs, use_fps};

    use crate::focus::use_focus;
    use crate::state::use_app;

    /// The dev panel: device, performance, focus, settings, logs.
    #[component]
    pub fn DevOverlay() -> Element {
        let state = use_app();
        let focus = use_focus();
        let fps = use_fps();
        let mut outline = use_signal(|| false);
        let mut nodes = use_signal(|| 0u64);
        let mut tick = use_signal(|| 0u32);

        // Refresh the non-reactive bits (focus registry, logs, DOM size) twice a second.
        use_future(move || async move {
            loop {
                crate::time::sleep(std::time::Duration::from_millis(500)).await;
                nodes.set(dom_node_count().await);
                tick += 1;
            }
        });
        let _ = tick();

        let device = state.device.read().clone();
        let appearance = state.appearance();
        let caps = state.caps.read().clone();
        let platform = device.platform;
        let rows: Vec<(String, String, String)> = settings::visible(platform, &caps)
            .iter()
            .filter_map(|d| {
                let r = state.resolve(d.id)?;
                let src = match r.source {
                    Source::Default => "default".to_string(),
                    Source::PlatformDefault(p) => format!("{} default", p.id()),
                    Source::Set(s) => format!("set@{}", s.key()),
                    Source::Synced => "synced".to_string(),
                    Source::ServerDefault => "server default".to_string(),
                };
                Some((d.id.to_string(), format!("{:?}", r.value), src))
            })
            .collect();

        rsx! {
            style { {DEV_CSS} }
            aside {
                class: "lm-dev",
                "data-marker": LUMARA_DEVTOOLS_MARKER,
                "aria-hidden": "true",
                div { class: "lm-dev-title", span { "Lumara dev" } span { "F2 / ↑↑↓↓←→←→" } }

                h4 { "Device" }
                table {
                    tr { td { "platform" } td { "{platform.id()}" } }
                    tr { td { "chromium" } td { "{device.engine.as_ref().and_then(|e| e.chromium_major).map(|v| v.to_string()).unwrap_or_else(|| \"n/a\".into())}" } }
                    tr { td { "glass" } td { "auto {state.automatic_glass().attr()} · using {appearance.tier.attr()}" } }
                    tr { td { "motion" } td { "{state.perf.read():?} · {state.motion_tier().attr()} · step-downs {state.motion_step_downs.read()}" } }
                    tr { td { "caps" } td { "{caps:?}" } }
                }

                h4 { "Performance" }
                table {
                    tr { td { "fps" } td { "{fps():.0}" } }
                    tr { td { "dom nodes" } td { "{nodes()}" } }
                }

                h4 { "Focus" }
                table {
                    tr { td { "focused" } td { "{focus.current().unwrap_or_default()}" } }
                    tr { td { "registered" } td { "{focus.count()}" } }
                    tr { td { "last move" } td { "{focus.last_move().unwrap_or_default()}" } }
                }
                button {
                    tabindex: "-1",
                    onclick: move |_| outline.toggle(),
                    if outline() { "Hide focus outlines" } else { "Show focus outlines" }
                }
                if outline() {
                    style { "[data-form] .lm-focusable {{ outline: 1px dashed rgba(125, 184, 232, 0.8); outline-offset: 2px; }}" }
                }

                h4 { "Settings (resolved)" }
                table {
                    for (id, value, src) in rows {
                        tr { key: "{id}", td { "{id}" } td { "{value} · {src}" } }
                    }
                }

                h4 { "Network" }
                p { "Request inspector arrives with the HTTP client in Phase 2." }

                h4 { "Log" }
                div { class: "lm-dev-log", "{recent_logs(30).join(\"\\n\")}" }
            }
        }
    }

    /// Hooks for automated UI review, mounted inside the router whether or not
    /// the panel is open: `window.__lumaraGo("/item/abc")` opens any route.
    /// The app keeps its route in memory (see lumara-app's `main.rs`), so the
    /// address bar can't be used to jump to a screen.
    ///
    /// The pseudo-language for clipping checks is switched on in storage
    /// instead (`crate::i18n::pseudo`), because it must be on before the first
    /// string is drawn.
    #[component]
    pub fn DevHooks() -> Element {
        let nav = navigator();
        use_future(move || async move {
            loop {
                // Resolves when the page calls window.__lumaraGo(path).
                let wait = document::eval(
                    "return String(await new Promise(r => { window.__lumaraGo = r; }));",
                );
                let Ok(path) = wait.join::<String>().await else {
                    return;
                };
                match path.parse::<crate::app::Route>() {
                    Ok(route) => {
                        nav.push(route);
                    }
                    Err(e) => lumara_devtools::log(format!("__lumaraGo: no route for {path}: {e}")),
                }
            }
        });
        rsx! {}
    }
}

#[cfg(feature = "devtools")]
pub use enabled::{DevHooks, DevOverlay};

/// Release-build stand-in: renders nothing.
#[cfg(not(feature = "devtools"))]
#[component]
pub fn DevOverlay() -> Element {
    rsx! {}
}

/// Release-build stand-in: renders nothing.
#[cfg(not(feature = "devtools"))]
#[component]
pub fn DevHooks() -> Element {
    rsx! {}
}
