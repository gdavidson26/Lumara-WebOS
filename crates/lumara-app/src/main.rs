//! # lumara-app
//!
//! The binary every platform build starts from. It only launches the shared
//! UI ([`lumara_ui::App`]); everything else lives in the library crates so it
//! can be tested and reused. The renderer is chosen with Cargo features
//! (`web` today; the Android webview shell arrives in Phase 7).

fn main() {
    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    {
        use std::rc::Rc;

        // Lumara keeps navigation in memory and never touches the address bar
        // (TVs don't have one). dioxus-web's default WebHistory would rewrite
        // the URL on start-up: served by the Companion plugin at /web/, it
        // turned it into /Lumara/Web/Lumara/Web, which 404s on reload.
        let config =
            dioxus::web::Config::new().history(Rc::new(dioxus::history::MemoryHistory::default()));
        dioxus::LaunchBuilder::web()
            .with_cfg(config)
            .launch(lumara_ui::App);
    }
    #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
    dioxus::launch(lumara_ui::App);
}
