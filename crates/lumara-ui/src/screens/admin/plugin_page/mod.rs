//! A plugin's settings, opened from Server > Plugins (`/server/plugin/:id`).
//!
//! Three ways to show them, picked by what's possible here:
//!
//! 1. The Companion plugin's own settings are a Lumara screen
//!    ([`super::companion`]), on every device.
//! 2. In Lumara Web on the server's own address, another plugin's page runs
//!    inside Lumara ([`frame`]), with everything its author put on it.
//! 3. Everywhere else (a TV, another address, an older Companion plugin) Lumara
//!    builds a form from the plugin's saved settings ([`form`]). No one else's
//!    code runs in a TV app.

mod form;
mod frame;

use dioxus::prelude::*;
use lumara_core::admin::companion::is_companion;
use lumara_core::admin::plugins::{InstalledPlugin, PluginPage};
use lumara_platform::hosted;

use super::plugins::url_component;
use super::{
    NotAdmin, PowerStatus, RestartBanner, companion, stock_address, use_admin_state, use_stock_base,
};
use crate::app::{Route, key_code, use_initial_focus};
use crate::components::{Button, ConfirmDialog, EmptyState};
use crate::focus::keys::{RemoteKey, map};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::use_connection;

/// The plugin and its settings page, if it has one.
#[derive(Clone, PartialEq)]
struct Found {
    plugin: InstalledPlugin,
    page: Option<String>,
}

/// The page a plugin's settings are on. A plugin can add several to the
/// dashboard; the first is its settings, as in the standard app.
pub(super) fn page_of<'a>(pages: &'a [PluginPage], plugin_id: &str) -> Option<&'a str> {
    pages
        .iter()
        .find(|p| p.plugin_id.eq_ignore_ascii_case(plugin_id))
        .map(|p| p.name.as_str())
}

/// A page's address in the standard dashboard's own terms.
fn page_route(name: &str) -> String {
    format!("configurationpage?name={}", url_component(name))
}

/// Back to where the settings were opened from, or the Server screen.
fn leave() {
    let nav = navigator();
    if nav.can_go_back() {
        crate::app::go_back();
    } else {
        nav.replace(Route::Admin {});
    }
}

/// A plugin's settings.
#[component]
pub fn PluginSettings(id: String) -> Element {
    let conn = use_connection();
    let ctx = use_admin_state();
    let app = crate::state::use_app();
    let focus = crate::focus::use_focus();
    let info = crate::companion::use_companion();
    let stock = use_stock_base();
    let mut unsaved = ctx.unsaved;
    let mut asking = use_signal(|| false);
    // The page couldn't be shown in here: the form takes over.
    let mut no_frame = use_signal(|| false);
    // The Companion screen starts on its menu, like Settings; the others have
    // nothing of their own to start on until they're read.
    use_initial_focus(if is_companion(&id) {
        "companion-web"
    } else {
        "plugin-back"
    });
    let wanted = id.clone();
    let found = use_resource(move || {
        let id = wanted.clone();
        async move {
            let server = conn.server()?;
            let plugins = server.plugins().await.ok()?;
            // Without the page list the form still shows what's saved.
            let pages = server.plugin_pages().await.unwrap_or_default();
            // An update waiting for a restart lists a plugin twice; the one
            // that's running is the one with settings.
            let mut mine: Vec<InstalledPlugin> = plugins
                .into_iter()
                .filter(|p| p.id.eq_ignore_ascii_case(&id))
                .collect();
            mine.sort_by_key(|p| !p.status.can_disable());
            let plugin = mine.into_iter().next()?;
            let page = page_of(&pages, &plugin.id).map(str::to_string);
            Some(Found { plugin, page })
        }
    });
    let back = Callback::new(move |_: ()| {
        if *unsaved.peek() {
            asking.set(true);
        } else {
            leave();
        }
    });
    if !*conn.admin.read() {
        return rsx! { NotAdmin {} };
    }
    let loaded = found.read().clone();
    let name = match &loaded {
        Some(Some(f)) => f.plugin.name.clone(),
        _ => t("plugin.settings").to_string(),
    };
    let version = match &loaded {
        Some(Some(f)) => f.plugin.version.clone(),
        _ => String::new(),
    };
    // Lumara Web on the very server the admin is signed in to. The page gets the
    // sign-in, so any other address is out of the question.
    let here = hosted::hosted_server().filter(|h| {
        let same = |a: &str, b: &str| {
            a.trim_end_matches('/')
                .eq_ignore_ascii_case(b.trim_end_matches('/'))
        };
        conn.active
            .read()
            .as_ref()
            .is_some_and(|a| same(&a.server_url, &h.address))
    });
    let runs_pages = info.info.read().as_ref().is_some_and(|i| i.plugin_pages);
    let framed = app.form() != FormFactor::Tv && runs_pages && !no_frame();
    let page = loaded
        .as_ref()
        .and_then(|l| l.as_ref())
        .and_then(|f| f.page.clone());
    let own = is_companion(&id);
    // What Lumara's form can't edit is still in the standard dashboard.
    let elsewhere = match (&stock, &page) {
        (Some(base), Some(p)) if !own => Some(stock_address(base, &page_route(p))),
        _ => None,
    };
    let src = here.filter(|_| framed).zip(page.clone()).map(|(h, p)| {
        format!(
            "{}/Lumara/PluginPage#/{}",
            h.address.trim_end_matches('/'),
            page_route(&p)
        )
    });
    let wide = own || src.is_some();
    rsx! {
        section { class: if wide { "lm-admin lm-admin-wide lm-plugin-page" } else { "lm-admin lm-plugin-page" },
            "data-framed": if src.is_some() && !own { "true" } else { "false" },
            // The remote's Back asks first too. In a field, Backspace deletes.
            onkeydown: move |evt: KeyboardEvent| {
                let key = evt.key().to_string();
                let typing = focus.current_is_text_input() && key == "Backspace";
                if !typing && *unsaved.peek() && map(&key, key_code(&evt)) == Some(RemoteKey::Back) {
                    evt.prevent_default();
                    evt.stop_propagation();
                    asking.set(true);
                }
            },
            header { class: "lm-plugin-head",
                Button { id: "plugin-back", icon: Icon::Back, label: t("common.back").to_string(), onactivate: move |_| back.call(()) }
                h1 { "{name}" }
                if !version.is_empty() { span { class: "lm-hint lm-tabular", "{version}" } }
                if let Some(url) = elsewhere {
                    span { class: "lm-plugin-head-end",
                        Button { id: "plugin-elsewhere", icon: Icon::Compass, label: t("plugin.open_dashboard").to_string(),
                            onactivate: move |_| hosted::open_in_new_tab(&url) }
                    }
                }
            }
            PowerStatus {}
            RestartBanner {}
            match loaded {
                None => rsx! { crate::fault::screens::Loading {} },
                Some(None) => rsx! {
                    EmptyState { icon: Icon::Info, title: t("plugin.not_found").to_string(), text: t("plugin.not_found_help").to_string(), problem: true }
                },
                Some(Some(f)) => if own {
                    rsx! { companion::CompanionSettingsScreen { plugin: f.plugin.id.clone() } }
                } else if let Some(src) = src.clone() {
                    rsx! { frame::PageFrame { src, title: name.clone(), stock: stock.clone(),
                        onfailed: move |_| { unsaved.set(false); no_frame.set(true); }, onback: move |_| back.call(()) } }
                } else {
                    rsx! { form::PluginForm { plugin: f.plugin.id.clone(), name: name.clone(), page: f.page.clone() } }
                },
            }
        }
        super::ConfirmPower {}
        if asking() {
            ConfirmDialog { scope: "plugin-leave".to_string(), title: t("admin.discard_title").to_string(),
                body: t("admin.discard_body_page").to_string(), action: t("admin.discard").to_string(), danger: true,
                onconfirm: move |_| { asking.set(false); unsaved.set(false); leave(); },
                onclose: move |_| asking.set(false) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_page_is_the_settings() {
        let page = |plugin_id: &str, name: &str| PluginPage {
            plugin_id: plugin_id.into(),
            name: name.into(),
        };
        let pages = [page("AB", "Reports"), page("cd", "Trakt"), page("cd", "x")];
        assert_eq!(page_of(&pages, "CD"), Some("Trakt"));
        assert_eq!(page_of(&pages, "ef"), None);
        assert_eq!(
            page_route("TMDb Box Sets"),
            "configurationpage?name=TMDb%20Box%20Sets"
        );
    }
}
