//! Another plugin's own settings page, in a frame (Lumara Web only).
//!
//! What the page may do and how the sign-in gets to it is described in
//! `lumara_platform::plugin_frame`. The frame stays on this server's origin
//! because these pages call the server and read each other's scripts, as they
//! do in the standard dashboard; it can't navigate Lumara away.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_platform::plugin_frame::{self, PluginFrame};
use serde::Deserialize;

use super::super::{AdminCtx, stock_address, use_admin};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::session::{Connection, use_connection};

/// The frame's DOM id.
const FRAME: &str = "plugin-frame";
/// A page that hasn't said anything by now isn't going to.
const PATIENCE: Duration = Duration::from_secs(12);

/// What the page tells Lumara (`plugin-page.js` in the Companion plugin).
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "lumara", rename_all = "lowercase")]
enum Said {
    /// Waiting for the sign-in.
    Ready,
    /// The page is up.
    Shown,
    /// Something was edited.
    Dirty,
    /// Something was saved.
    Saved,
    /// Escape was pressed.
    Back,
    /// A link to somewhere else in the standard dashboard.
    Leave { route: String },
    /// It can't be shown.
    Failed,
    /// Titles and problems, which the page shows itself.
    #[serde(other)]
    Other,
}

/// The server's version, which some pages ask for before they use a feature.
/// Usually known already from the Server screen.
async fn server_version(conn: Connection, admin: AdminCtx) -> String {
    if let Some(o) = admin.overview.peek().as_ref() {
        return o.version.clone();
    }
    match conn.server() {
        Some(server) => server
            .system_overview()
            .await
            .map(|o| o.version)
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// The JSON the page signs in with. Holds the token: only for the frame.
fn session_json(conn: Connection, server_version: &str) -> Option<String> {
    let server = conn.server()?;
    let s = server.plugin_settings()?.page_session()?;
    let admin = conn.active.peek().clone()?;
    Some(
        serde_json::json!({
            "token": s.token, "userId": s.user_id, "serverId": s.server_id,
            "serverName": admin.server_name, "serverVersion": server_version, "client": s.client, "device": s.device,
            "deviceId": s.device_id, "version": s.version,
        })
        .to_string(),
    )
}

/// The page, filling the rest of the screen.
#[component]
pub(super) fn PageFrame(
    src: String,
    /// The plugin's name, for screen readers.
    title: String,
    /// The standard dashboard, for the page's links to it.
    stock: Option<String>,
    onfailed: EventHandler<()>,
    onback: EventHandler<()>,
) -> Element {
    let conn = use_connection();
    let app = crate::state::use_app();
    let admin = use_admin();
    let mut unsaved = admin.unsaved;
    let mut shown = use_signal(|| false);
    let mut version = use_signal(String::new);
    let touch = app.form() == FormFactor::Touch;
    use_hook(move || {
        spawn(async move {
            let Some(mut frame) = PluginFrame::listen(FRAME) else {
                onfailed.call(());
                return;
            };
            while let Some(text) = frame.recv().await {
                match serde_json::from_str::<Said>(&text) {
                    Ok(Said::Ready) => {
                        let v = server_version(conn, admin).await;
                        version.set(v.clone());
                        if !session_json(conn, &v)
                            .is_some_and(|s| plugin_frame::start(FRAME, &s, touch))
                        {
                            onfailed.call(());
                        }
                    }
                    Ok(Said::Shown) => shown.set(true),
                    Ok(Said::Dirty) => unsaved.set(true),
                    Ok(Said::Saved) => unsaved.set(false),
                    Ok(Said::Back) => onback.call(()),
                    Ok(Said::Leave { route }) => {
                        if let Some(base) = &stock {
                            lumara_platform::hosted::open_in_new_tab(&stock_address(
                                base,
                                route.trim_start_matches(['#', '/']),
                            ));
                        }
                    }
                    Ok(Said::Failed) => onfailed.call(()),
                    Ok(Said::Other) | Err(_) => {}
                }
            }
        });
        spawn(async move {
            crate::time::sleep(PATIENCE).await;
            if !*shown.peek() {
                onfailed.call(());
            }
        });
    });
    // A page that's already up follows Lumara when the theme or color changes
    // (the system going dark in the evening, for one).
    let look = use_memo(move || {
        let a = app.appearance();
        (a.theme, a.accent, a.text_scale)
    });
    use_effect(move || {
        let _ = look();
        if !*shown.peek() {
            return;
        }
        spawn(async move {
            // The new colors are on the page after this render.
            crate::time::sleep(Duration::from_millis(60)).await;
            if let Some(s) = session_json(conn, &version.peek()) {
                plugin_frame::start(FRAME, &s, touch);
            }
        });
    });
    use_drop(move || unsaved.set(false));
    rsx! {
        if !shown() { crate::fault::screens::Loading {} }
        iframe { id: FRAME, class: "lm-plugin-frame", "data-shown": if shown() { "true" } else { "false" },
            src: "{src}", title: t("plugin.frame_title").replace("{name}", &title),
            referrerpolicy: "same-origin",
            "sandbox": "allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-modals allow-downloads" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_page() {
        let said = |s: &str| serde_json::from_str::<Said>(s).unwrap();
        assert_eq!(said(r#"{"lumara":"ready"}"#), Said::Ready);
        assert_eq!(
            said(r#"{"lumara":"leave","route":"dashboard"}"#),
            Said::Leave {
                route: "dashboard".into()
            }
        );
        assert_eq!(said(r#"{"lumara":"title","title":"TMDb"}"#), Said::Other);
        assert!(serde_json::from_str::<Said>(r#"{"other":1}"#).is_err());
    }
}
