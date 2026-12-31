//! The Plugins tab: installed plugins (version, state, update available,
//! turn off / on, remove, and a link to the plugin's own settings page in the
//! standard dashboard), plus the catalogue and repositories in `catalog`.
//!
//! Jellyfin applies plugin changes at the next restart, so after each change
//! the shared server facts are reloaded and the Server screen's banner
//! offers Restart (`AdminCtx::refresh`).
//!
//! Plugin settings pages are the plugin's own HTML and script, made for the
//! standard dashboard, so Lumara links there (`?stock=1`, a new tab) instead
//! of drawing them. TVs can't open tabs, so the link isn't shown there.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::plugins::{
    CatalogPackage, InstalledPlugin, PluginPage, PluginStatus, update_for,
};

use super::catalog::{Catalog, InstallDialog, Repositories};
use super::{stock_address, use_admin, use_stock_base};
use crate::components::{Button, Dialog};
use crate::focus::{FocusManager, Focusable, use_focus};
use crate::i18n::t;
use crate::session::{Connection, use_connection};

/// The three parts of the Plugins tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Installed,
    Catalog,
    Repositories,
}

/// An install the server is working on, or has just finished.
#[derive(Clone, PartialEq)]
pub(super) struct Job {
    /// The plugin's id.
    pub guid: String,
    pub state: JobState,
}

/// How an install is going.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum JobState {
    Running,
    /// Running for longer than most take.
    Slow,
    Done,
    Failed,
}

/// Which plugin to install, and from where.
#[derive(Clone, PartialEq)]
struct Wanted {
    name: String,
    guid: String,
    repository: String,
}

/// After this long the install question says why it may take a while.
const SLOW: Duration = Duration::from_secs(15);
/// How long "Installed" stays up before the question closes.
const SHOW_DONE: Duration = Duration::from_millis(1200);

/// Loaded once per visit to the tab and shared by its parts.
#[derive(Clone, Copy)]
pub(super) struct PluginsCtx {
    /// Installed plugins; `None` loading, `Some(None)` failed.
    pub installed: Signal<Option<Option<Vec<InstalledPlugin>>>>,
    /// The catalogue; loads in the background (the server fetches every
    /// repository's manifest, which takes a few seconds).
    pub catalog: Signal<Option<Option<Vec<CatalogPackage>>>>,
    /// Plugins' settings pages in the standard dashboard.
    pub pages: Signal<Vec<PluginPage>>,
    /// A short result line ("Installing Bookshelf...").
    pub message: Signal<Option<String>>,
    /// The package whose install is being confirmed.
    pub installing: Signal<Option<CatalogPackage>>,
    /// The last install that was started.
    pub job: Signal<Option<Job>>,
    wanted: Signal<Option<Wanted>>,
    /// The Server screen's shared state (connection, restart banner).
    pub admin: super::AdminCtx,
    installed_rev: Signal<u32>,
    catalog_rev: Signal<u32>,
}

impl PluginsCtx {
    /// Reloads the installed list (and the restart banner). Like
    /// `AdminCtx::refresh`, the load runs in the tab's own scope.
    pub fn reload_installed(self) {
        bump(self.installed_rev);
        self.admin.refresh();
    }

    /// Asks whether to install `package`; how the last install went is over.
    pub fn ask(self, package: CatalogPackage) {
        let (mut job, mut installing) = (self.job, self.installing);
        let over = !matches!(
            job.peek().as_ref().map(|j| j.state),
            Some(JobState::Running | JobState::Slow)
        );
        if over {
            job.set(None);
        }
        installing.set(Some(package));
    }

    /// Has the server install a plugin. Runs in the tab's own scope, so it is
    /// followed to the end when the question is closed meanwhile.
    pub fn install(self, name: String, guid: String, repository: String) {
        let (mut job, mut wanted) = (self.job, self.wanted);
        job.set(Some(Job {
            guid: guid.clone(),
            state: JobState::Running,
        }));
        wanted.set(Some(Wanted {
            name,
            guid,
            repository,
        }));
    }

    /// Notes how the install of `guid` is going, unless another one has been
    /// started since.
    fn mark(self, guid: &str, state: JobState) {
        let mut job = self.job;
        let ours = job.peek().as_ref().is_some_and(|j| j.guid == guid);
        if ours {
            job.set(Some(Job {
                guid: guid.to_string(),
                state,
            }));
        }
    }

    /// Reloads the catalogue (after a repository change).
    pub fn reload_catalog(self) {
        let mut catalog = self.catalog;
        catalog.set(None);
        bump(self.catalog_rev);
    }
}

fn bump(mut rev: Signal<u32>) {
    let next = *rev.peek() + 1;
    rev.set(next);
}

pub(super) fn use_plugins() -> PluginsCtx {
    use_context::<PluginsCtx>()
}

/// The Plugins tab.
#[component]
pub(super) fn Plugins() -> Element {
    let conn = use_connection();
    let admin = use_admin();
    let ctx = use_context_provider(|| PluginsCtx {
        admin,
        installed: Signal::new(None),
        catalog: Signal::new(None),
        pages: Signal::new(Vec::new()),
        message: Signal::new(None),
        installing: Signal::new(None),
        job: Signal::new(None),
        wanted: Signal::new(None),
        installed_rev: Signal::new(0),
        catalog_rev: Signal::new(0),
    });
    let (mut installed, mut catalog, mut pages) = (ctx.installed, ctx.catalog, ctx.pages);
    let (installed_rev, catalog_rev) = (ctx.installed_rev, ctx.catalog_rev);
    let power = admin.power;
    use_effect(move || {
        let _ = installed_rev();
        // Reload after a restart too: states like "Restart needed" change.
        let _ = power.read();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let r = server.plugins().await.ok();
            // Keep the last good list if a refresh fails.
            if let Some(list) = r.as_ref() {
                let waiting = list.iter().any(|p| p.status.waits_for_restart());
                let mut flag = admin.plugins_waiting;
                flag.set(waiting);
            }
            if r.is_some() || installed.peek().is_none() {
                installed.set(Some(r));
            }
        });
    });
    use_effect(move || {
        let _ = catalog_rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            catalog.set(Some(server.catalog().await.ok()));
        });
    });
    let focus = use_focus();
    let wanted = ctx.wanted;
    use_effect(move || {
        if let Some(w) = wanted() {
            spawn(follow_install(ctx, conn, focus.clone(), w));
        }
    });
    use_hook(move || {
        spawn(async move {
            if let Some(server) = conn.server()
                && let Ok(p) = server.plugin_pages().await
            {
                pages.set(p);
            }
        });
    });
    let mut view = use_signal(|| View::Installed);
    let views = [
        (
            "admin-plugins-installed",
            View::Installed,
            "admin.plugins_installed",
        ),
        (
            "admin-plugins-catalog",
            View::Catalog,
            "admin.plugins_catalog",
        ),
        (
            "admin-plugins-repos",
            View::Repositories,
            "admin.plugins_repos",
        ),
    ];
    rsx! {
        div { class: "lm-request-filters lm-admin-subtabs", role: "tablist",
            for (id, which, key) in views {
                Focusable { key: "{id}", id: id.to_string(), group: "admin-plugin-views".to_string(), class: "lm-chip-toggle",
                    current: view() == which, role: "tab", onactivate: move |_| view.set(which),
                    "{t(key)}"
                }
            }
        }
        if let Some(m) = ctx.message.read().clone() { p { class: "lm-hint", role: "status", "{m}" } }
        match view() {
            View::Installed => rsx! { Installed {} },
            View::Catalog => rsx! { Catalog {} },
            View::Repositories => rsx! { Repositories {} },
        }
        if ctx.installing.read().is_some() { InstallDialog {} }
    }
}

/// Asks the server to install a plugin and shows how it goes. The server
/// answers when the plugin is in place (Jellyfin's `InstallPackage` waits for
/// the download), and says nothing in between.
async fn follow_install(ctx: PluginsCtx, conn: Connection, focus: FocusManager, w: Wanted) {
    let (mut message, mut installing) = (ctx.message, ctx.installing);
    let Some(server) = conn.server() else {
        ctx.mark(&w.guid, JobState::Failed);
        return;
    };
    message.set(None);
    let slow = spawn({
        let guid = w.guid.clone();
        async move {
            crate::time::sleep(SLOW).await;
            ctx.mark(&guid, JobState::Slow);
        }
    });
    let done = server
        .install_package(&w.name, &w.guid, &w.repository)
        .await
        .is_ok();
    slow.cancel();
    let asked = move |guid: &str| {
        installing
            .peek()
            .as_ref()
            .is_some_and(|p: &CatalogPackage| p.guid == guid)
    };
    if !done {
        ctx.mark(&w.guid, JobState::Failed);
        // The open question says so itself.
        if !asked(&w.guid) {
            message.set(Some(t("admin.install_failed").replace("{name}", &w.name)));
        }
        return;
    }
    ctx.mark(&w.guid, JobState::Done);
    // The plugin's new version and the restart banner.
    ctx.reload_installed();
    message.set(Some(t("admin.installed_now").replace("{name}", &w.name)));
    crate::time::sleep(SHOW_DONE).await;
    if !asked(&w.guid) {
        return;
    }
    installing.set(None);
    // The Update button is gone now.
    on_to_restart(focus, &["admin-plugin-update-", "admin-pkg-"]).await;
}

/// Restarting is what's left to do after an install or a removal, so the
/// selection goes there once the banner is up, unless it has been moved off
/// the button that asked (its id starts with one of `from`) in the meantime.
async fn on_to_restart(focus: FocusManager, from: &[&str]) {
    for _ in 0..20 {
        crate::time::sleep(Duration::from_millis(100)).await;
        let at = focus.current().unwrap_or_default();
        let stayed =
            !focus.current_is_registered() || from.iter().any(|start| at.starts_with(start));
        if !stayed || focus.focus("admin-banner-restart") {
            break;
        }
    }
}

/// What to confirm on an installed plugin.
#[derive(Clone, PartialEq)]
struct Removing {
    id: String,
    version: String,
    name: String,
}

#[component]
fn Installed() -> Element {
    let ctx = use_plugins();
    let mut removing = use_signal(|| None::<Removing>);
    let Some(loaded) = ctx.installed.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let Some(list) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    rsx! {
        if list.is_empty() { p { class: "lm-hint", "{t(\"admin.no_plugins\")}" } }
        div { class: "lm-admin-list", role: "list",
            for p in list {
                PluginCard { key: "{p.id}-{p.version}", plugin: p.clone(),
                    onremove: move |r: Removing| removing.set(Some(r)) }
            }
        }
        if let Some(r) = removing() { RemoveDialog { target: r, onclose: move |_| removing.set(None) } }
    }
}

#[component]
fn PluginCard(plugin: InstalledPlugin, onremove: EventHandler<Removing>) -> Element {
    let ctx = use_plugins();
    let admin = use_admin();
    let conn = use_connection();
    let stock = use_stock_base();
    let p = plugin;
    let server_version = admin
        .overview
        .read()
        .as_ref()
        .map(|o| o.version.clone())
        .unwrap_or_default();
    let catalog = ctx.catalog.read().clone().flatten().unwrap_or_default();
    let update = if server_version.is_empty() {
        None
    } else {
        update_for(&p, &catalog, &server_version).cloned()
    };
    let package = catalog
        .iter()
        .find(|c| c.guid.eq_ignore_ascii_case(&p.id))
        .cloned();
    let page = ctx
        .pages
        .read()
        .iter()
        .find(|pg| pg.plugin_id.eq_ignore_ascii_case(&p.id))
        .map(|pg| pg.name.clone());
    let settings_url = match (stock, page) {
        (Some(base), Some(name)) => Some(stock_address(
            &base,
            &format!("configurationpage?name={}", url_component(&name)),
        )),
        _ => None,
    };
    let image = p
        .has_image
        .then(|| {
            conn.server()
                .and_then(|s| s.plugin_image_url(&p.id, &p.version))
        })
        .flatten();
    let (state, label) = status_pill(p.status);
    let mut busy = use_signal(|| false);
    let toggle = {
        let (id, version, enable) = (p.id.clone(), p.version.clone(), p.status.can_enable());
        move |_| {
            if *busy.peek() {
                return;
            }
            busy.set(true);
            let (id, version) = (id.clone(), version.clone());
            let mut message = ctx.message;
            spawn(async move {
                if let Some(server) = conn.server()
                    && server
                        .set_plugin_enabled(&id, &version, enable)
                        .await
                        .is_err()
                {
                    message.set(Some(t("admin.plugin_change_failed").to_string()));
                }
                busy.set(false);
                ctx.reload_installed();
            });
        }
    };
    // Two versions of a plugin can be listed at once.
    let row = format!("{}-{}", p.id, p.version);
    let remove = Removing {
        id: p.id.clone(),
        version: p.version.clone(),
        name: p.name.clone(),
    };
    let update_note = update
        .as_ref()
        .map(|u| t("admin.update_available").replace("{v}", &u.version));
    rsx! {
        article { class: "lm-admin-card lm-admin-plugin", role: "listitem",
            div { class: "lm-admin-plugin-art", "aria-hidden": "true",
                if let Some(src) = image { img { src: "{src}", alt: "", loading: "lazy", decoding: "async" } }
            }
            div { class: "lm-admin-plugin-body",
                div { class: "lm-admin-card-head",
                    strong { "{p.name}" }
                    span { class: "lm-hint", "{p.version}" }
                    // Only unusual states get a pill; "Running" on every row is noise.
                    if p.status != PluginStatus::Active { span { class: "lm-status-pill", "data-status": "{state}", "{label}" } }
                }
                if !p.description.is_empty() { p { class: "lm-hint lm-admin-plugin-desc", "{p.description}" } }
                if let Some(note) = update_note { p { class: "lm-admin-update", "{note}" } }
                div { class: "lm-form-actions",
                    if let (Some(_), Some(pkg)) = (update.as_ref(), package.clone()) {
                        Button { id: format!("admin-plugin-update-{row}"), primary: true, label: t("admin.update").to_string(),
                            aria_label: t("admin.update_named").replace("{name}", &p.name),
                            onactivate: move |_| ctx.ask(pkg.clone()) }
                    }
                    if let Some(url) = settings_url {
                        Button { id: format!("admin-plugin-settings-{row}"), label: t("admin.plugin_settings").to_string(),
                            aria_label: t("admin.plugin_settings_named").replace("{name}", &p.name),
                            onactivate: move |_| lumara_platform::hosted::open_in_new_tab(&url) }
                    }
                    if p.status.can_disable() || p.status.can_enable() {
                        Button { id: format!("admin-plugin-toggle-{row}"), disabled: busy(),
                            label: if p.status.can_enable() { t("admin.plugin_enable").to_string() } else { t("admin.plugin_disable").to_string() },
                            onactivate: toggle }
                    }
                    if p.can_uninstall && p.status != PluginStatus::Deleted {
                        Button { id: format!("admin-plugin-remove-{row}"), label: t("admin.plugin_remove").to_string(),
                            aria_label: t("admin.plugin_remove_named").replace("{name}", &p.name),
                            onactivate: move |_| onremove.call(remove.clone()) }
                    }
                }
            }
        }
    }
}

/// Status pill colour (shared `lm-status-pill` states) and text.
fn status_pill(s: PluginStatus) -> (&'static str, &'static str) {
    match s {
        PluginStatus::Active => ("available", t("admin.plugin.active")),
        PluginStatus::Restart => ("pending", t("admin.plugin.restart")),
        PluginStatus::Disabled => ("unknown", t("admin.plugin.disabled")),
        PluginStatus::NotSupported => ("failed", t("admin.plugin.not_supported")),
        PluginStatus::Malfunctioned => ("failed", t("admin.plugin.malfunctioned")),
        PluginStatus::Superseded => ("unknown", t("admin.plugin.superseded")),
        PluginStatus::Deleted => ("pending", t("admin.plugin.deleted")),
        PluginStatus::Unknown => ("unknown", t("admin.plugin.unknown")),
    }
}

/// Percent-encodes a query value the way `encodeURIComponent` does, for the
/// standard dashboard's `configurationpage?name=` (page names have spaces).
fn url_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[component]
fn RemoveDialog(target: Removing, onclose: EventHandler<()>) -> Element {
    let ctx = use_plugins();
    let conn = use_connection();
    let title = t("admin.plugin_remove_title").replace("{name}", &target.name);
    // The dialog stays open (buttons dimmed) until the server answers, so the
    // task belongs to a component that's still there when it finishes.
    let mut busy = use_signal(|| false);
    let focus = use_focus();
    let go = {
        let target = target.clone();
        move |_| {
            if *busy.peek() {
                return;
            }
            busy.set(true);
            let target = target.clone();
            let focus = focus.clone();
            let mut message = ctx.message;
            spawn(async move {
                let Some(server) = conn.server() else { return };
                let done = server
                    .uninstall_plugin(&target.id, &target.version)
                    .await
                    .is_ok();
                let key = if done {
                    "admin.plugin_removed"
                } else {
                    "admin.plugin_change_failed"
                };
                message.set(Some(t(key).replace("{name}", &target.name)));
                ctx.reload_installed();
                onclose.call(());
                if done {
                    // Outlives this question, which has just closed.
                    dioxus::core::spawn_forever(async move {
                        on_to_restart(focus, &["admin-plugin-remove-"]).await;
                    });
                }
            });
        }
    };
    rsx! {
        Dialog { scope: "admin-plugin-remove".to_string(), title: title.clone(),
            // On Remove, not Cancel (user decision 2026-12-30): it takes two
            // presses to get here, and a plugin can be installed again.
            initial: "admin-plugin-remove-go".to_string(),
            onclose: move |_| onclose.call(()),
            p { class: "lm-dialog-text", "{t(\"admin.plugin_remove_body\")}" }
            div { class: "lm-form-actions",
                Button { id: "admin-plugin-remove-go", group: "admin-plugin-remove".to_string(), danger: true,
                    disabled: busy(), label: t("admin.plugin_remove").to_string(), onactivate: go }
                Button { id: "admin-plugin-remove-cancel", group: "admin-plugin-remove".to_string(),
                    label: t("reviews.cancel").to_string(), onactivate: move |_| onclose.call(()) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_page_names() {
        assert_eq!(
            url_component("ListenBrainz Similarity Provider"),
            "ListenBrainz%20Similarity%20Provider"
        );
        assert_eq!(url_component("a&b=c#d"), "a%26b%3Dc%23d");
    }
}
