//! Settings > About > Updates: is a newer Lumara available, and (for admins)
//! updating the Companion plugin now or automatically.
//!
//! Opt-in (CLAUDE.md §10a): nothing is asked until the person presses "Check
//! for updates", or turned on "Check for updates automatically" (the
//! `about.check_updates` setting, off by default), which checks once each
//! time this panel opens.
//!
//! Lumara Web ships inside the Companion plugin, so the answer comes from the
//! plugin (`GET /Lumara/Updates`), which reads the server's plugin catalogue;
//! nothing new leaves the browser. Everyone sees the versions; only admins
//! can update the plugin or turn on Jellyfin's automatic plugin updates.
//! Builds from an app store never check (the store updates them). The LG app
//! people install themselves asks its own public repository on GitHub
//! (`crate::release_check`) and says how to update; until that repository
//! exists it says there's nothing to check (`lumara_core::updates::channel`).

use dioxus::prelude::*;
use lumara_core::http::Method;
use lumara_core::updates::{Channel, Distribution, PluginUpdate, Release, channel, is_newer};
use lumara_core::{CoreError, Platform};

use crate::app::Route;
use crate::components::{Button, Work};
use crate::controls::SwitchRow;
use crate::i18n::t;
use crate::screens::about::plugin_version;
use crate::session::use_connection;
use crate::time::local_when;

/// The Companion plugin's catalogue id (the same as `Plugin.PluginId`).
const PLUGIN_GUID: &str = "f71150e9-169e-45da-87d0-68dee97fd2e3";

/// What the last check found.
#[derive(Clone, PartialEq)]
enum Found {
    Status(PluginUpdate),
    /// The newest release of an app people install themselves.
    Release(Release),
    /// The server has no Companion plugin.
    NoPlugin,
    /// The installed plugin predates update checks.
    OldPlugin,
    Failed,
}

/// How this copy of Lumara was installed. Lumara Web (`Desktop`) is always
/// served by the plugin. The LG app comes from Homebrew Channel or by hand,
/// unless its package says it's the one made for LG's store. The other builds
/// set their own when their platform phases add packaging, and until then count
/// as store builds, which never check.
fn distribution(platform: Platform) -> Distribution {
    match platform {
        Platform::Desktop => Distribution::Hosted,
        Platform::WebOs if !lumara_platform::packaged::from_store() => Distribution::Sideloaded,
        _ => Distribution::Store,
    }
}

/// Where this copy of Lumara learns about a newer version.
pub(crate) fn update_channel(platform: Platform) -> Channel {
    channel(platform, distribution(platform))
}

/// "1.0.3.12" -> "1.0.3".
fn short(v: &str) -> String {
    plugin_version(v).0
}

/// Whether `release` is newer than this copy.
pub(crate) fn newer(release: &Release) -> bool {
    is_newer(&crate::whats_new::installed().version, &release.version)
}

/// The Updates block of Settings > About.
#[component]
pub fn Updates() -> Element {
    let conn = use_connection();
    let app = crate::state::use_app();
    let mut found = use_signal(|| None::<Found>);
    let mut checking = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut work = use_signal(Work::default);
    let mut message = use_signal(|| None::<String>);
    let ch = update_channel(app.platform());
    let nav = navigator();
    let notices = crate::notices::use_notices();
    let check = Callback::new(move |_: ()| {
        checking.set(true);
        spawn(async move {
            let result = match (ch, conn.server()) {
                (Channel::GitHub(repo), _) => crate::release_check::newest(repo)
                    .await
                    .map_or(Found::Failed, Found::Release),
                (_, None) => Found::Failed,
                (_, Some(server)) => {
                    match server.companion_call(Method::Get, "Updates", None).await {
                        Ok(body) => PluginUpdate::parse(&body).map_or(Found::Failed, Found::Status),
                        // A missing route reads as "no plugin"; /Lumara/Info tells
                        // an older plugin (no update endpoint yet) from none at all.
                        Err(CoreError::NoCompanion) => match server.companion_info().await {
                            Ok(Some(_)) => Found::OldPlugin,
                            Ok(None) => Found::NoPlugin,
                            Err(_) => Found::Failed,
                        },
                        Err(_) => Found::Failed,
                    }
                }
            };
            match &result {
                Found::Status(s) => notices.update_found(s),
                Found::Release(r) => notices.release_found(r),
                _ => {}
            }
            found.set(Some(result));
            checking.set(false);
        });
    });
    // "Check automatically": once, when the panel opens.
    let auto = app.flag("about.check_updates", false);
    use_hook(move || {
        if auto && ch.can_check() {
            check.call(());
        }
    });
    let set_auto = Callback::new(move |on: bool| {
        busy.set(true);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let body = serde_json::json!({ "Enabled": on }).to_string();
            match server
                .companion_call(Method::Post, "Updates/AutoUpdate", Some(body))
                .await
            {
                Ok(text) => {
                    if let Ok(s) = PluginUpdate::parse(&text) {
                        found.set(Some(Found::Status(s)));
                    }
                }
                Err(_) => message.set(Some(t("updates.change_failed").to_string())),
            }
            busy.set(false);
        });
    });
    let update_now = Callback::new(move |_: ()| {
        work.set(Work::Running);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            // The catalogue entry says which repository the plugin came from.
            let done = match server.catalog().await {
                Ok(list) => {
                    let pkg = list
                        .into_iter()
                        .find(|p| p.guid.eq_ignore_ascii_case(PLUGIN_GUID));
                    // The server picks the newest build it can run; the repository
                    // is the one the newest listed version came from.
                    let repo = pkg.as_ref().and_then(|p| {
                        p.versions
                            .iter()
                            .max_by(|a, b| {
                                lumara_core::admin::plugins::version_cmp(&a.version, &b.version)
                            })
                            .map(|v| v.repository_url.clone())
                    });
                    match (pkg, repo) {
                        (Some(p), Some(repo)) => server
                            .install_package(&p.name, &p.guid, &repo)
                            .await
                            .is_ok(),
                        _ => false,
                    }
                }
                Err(_) => false,
            };
            message.set(Some(
                t(if done {
                    "updates.installed_restart"
                } else {
                    "updates.install_failed"
                })
                .to_string(),
            ));
            work.set(if done { Work::Done } else { Work::Idle });
        });
    });

    let admin = *conn.admin.read();
    let status_line = match (ch, found()) {
        (Channel::Store, _) => Some(t("updates.store").to_string()),
        (Channel::NotYet, _) => Some(t("updates.not_yet").to_string()),
        (Channel::PluginCatalogue | Channel::GitHub(_), None) => None,
        (Channel::GitHub(_), Some(Found::Release(r))) => Some(if newer(&r) {
            t("updates.available").replace("{v}", &r.version)
        } else {
            t("updates.current").replace("{v}", &crate::whats_new::installed().version)
        }),
        (Channel::GitHub(_), _) => Some(t("updates.github_failed").to_string()),
        (_, Some(Found::NoPlugin)) => Some(t("updates.no_plugin").to_string()),
        (_, Some(Found::OldPlugin)) => Some(t("updates.old_plugin").to_string()),
        (_, Some(Found::Failed | Found::Release(_))) => Some(t("updates.failed").to_string()),
        (_, Some(Found::Status(s))) => Some(match (&s.latest, s.update_available) {
            (Some(l), true) => t("updates.available").replace("{v}", &short(l)),
            (Some(_), false) => t("updates.current").replace("{v}", &short(&s.installed)),
            (None, _) => t("updates.catalogue_unreachable").to_string(),
        }),
    };
    let status = match found() {
        Some(Found::Status(s)) => Some(s),
        _ => None,
    };
    let release = match found() {
        Some(Found::Release(r)) => newer(&r),
        _ => false,
    };
    let checked = status
        .as_ref()
        .and_then(|s| s.checked_utc.as_deref().map(local_when))
        .map(|w| t("updates.checked").replace("{when}", &w));

    rsx! {
        div { class: "lm-about-updates",
            h4 { class: "lm-setting-label", "{t(\"updates.title\")}" }
            if let Some(line) = status_line {
                p { class: "lm-setting-help", role: "status", "{line}" }
            }
            if let Some(w) = checked {
                p { class: "lm-setting-help", "{w}" }
            }
            div { class: "lm-form-actions",
                Button { id: "about-whats-new", label: t("notes.title").to_string(),
                    onactivate: move |_| { nav.push(crate::screens::patch_notes::newest_notes()); } }
            }
            if release {
                p { class: "lm-setting-help", "{t(\"updates.how_lg\")}" }
            }
            if ch.can_check() {
                div { class: "lm-form-actions",
                    Button { id: "about-check-updates", disabled: checking(),
                        label: t(if checking() { "updates.checking" } else { "updates.check" }).to_string(),
                        onactivate: move |_| check.call(()) }
                    if release || status.as_ref().is_some_and(|s| s.update_available) {
                        Button { id: "about-update-notes", label: t("notes.see_update").to_string(),
                            onactivate: move |_| { nav.push(Route::UpdateNotes {}); } }
                    }
                    if admin && status.as_ref().is_some_and(|s| s.update_available) {
                        Button { id: "about-update-now", primary: true, disabled: busy(), work: work(),
                            label: t(match work() {
                                Work::Idle => "updates.update_now",
                                Work::Running => "admin.install_busy",
                                Work::Done => "admin.installed",
                            }).to_string(), onactivate: move |_| update_now.call(()) }
                    }
                }
                if let Some(s) = status.clone() {
                    if s.update_available && !admin {
                        p { class: "lm-setting-help", "{t(\"updates.ask_admin\")}" }
                    }
                    if admin {
                        SwitchRow { id: "about-auto-update", label: t("updates.auto").to_string(), on: s.auto_update,
                            help: t("updates.auto_help").to_string(), disabled: busy(),
                            onchange: move |on: bool| set_auto.call(on) }
                    }
                }
                if let Some(m) = message() { p { class: "lm-setting-help", role: "status", "{m}" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_asks_the_plugin_and_an_lg_asks_its_own_repository() {
        assert_eq!(
            channel(Platform::Desktop, distribution(Platform::Desktop)),
            Channel::PluginCatalogue
        );
        assert_eq!(
            channel(Platform::WebOs, distribution(Platform::WebOs)),
            Channel::GitHub("gdavidson26/Lumara-WebOS")
        );
        assert_eq!(
            channel(Platform::Tizen, distribution(Platform::Tizen)),
            Channel::Store
        );
        assert_eq!(short("1.0.3.12"), "1.0.3");
    }
}
