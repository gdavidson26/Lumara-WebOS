//! The Server screen: Lumara's own admin dashboard, for administrators only.
//!
//! One file per tab:
//! - `overview`: server facts, storage, what's playing, recent activity,
//!   restart and shut down;
//! - `sessions`: who is watching (direct or converting, and why) and
//!   messages to a viewer's screen;
//! - `activity`: the server's activity log;
//! - `tasks`: scheduled tasks with live progress, Run now and Stop;
//! - `logs`: the server's log files, redacted before they're shown;
//! - `plugins`: installed plugins; `catalog`: the plugin catalogue and its
//!   repositories; `plugin_page` (a screen of its own): a plugin's settings,
//!   with `companion` for the Companion plugin's;
//! - `apps`: the Companion plugin's *arr apps, Seerr accounts and Jellystat
//!   (only when the plugin manages any);
//! - `defaults`: the Lumara settings everyone on the server starts with (only
//!   when the plugin keeps settings);
//! - `users` (a folder: list, editor, permissions), `devices` and `keys`
//!   (API keys);
//! - `libraries` (a folder: list, editor, options), with `folder_picker` for
//!   choosing folders on the server's disk;
//! - `playback` (transcoding, resume rules, streaming limit), `networking`
//!   and `backups`.
//!
//! This module holds the tab bar, the restart-needed banner, the restart /
//! shut down confirmation and the "discard your changes?" question when
//! someone switches tabs with an unsaved form, which the tabs share through
//! [`AdminCtx`]. What Lumara doesn't edit (live TV tuners, Jellyfin's own
//! branding, task triggers) stays one click away in the standard Jellyfin
//! dashboard.
//!
//! The top bar only shows the entry for admins (`Connection::admin`), and the
//! server refuses these calls for anyone else, so a non-admin who reaches the
//! route just sees a short note.

mod activity;
mod apps;
mod backups;
mod catalog;
mod companion;
mod defaults;
mod devices;
mod folder_picker;
mod history;
mod household;
mod keys;
mod libraries;
mod logs;
mod networking;
mod overview;
mod playback;
mod plugin_page;
mod plugins;
mod sessions;
mod tasks;
mod users;

pub use plugin_page::PluginSettings;

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::system::SystemOverview;

use crate::app::{Route, use_initial_focus};
use crate::components::{Button, ConfirmDialog, Dialog, EmptyState};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::session::use_connection;

/// The Server screen's tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    Overview,
    Users,
    /// Libraries, their folders and options.
    Libraries,
    Devices,
    Sessions,
    Activity,
    Tasks,
    Logs,
    Plugins,
    /// Transcoding, resume rules and the streaming limit.
    Playback,
    /// Addresses, ports, HTTPS and remote access.
    Networking,
    /// Server backups.
    Backups,
    /// API keys for scripts and other apps.
    Keys,
    /// The *arr apps, Seerr accounts and Jellystat (when the plugin has any).
    Apps,
    /// Server-wide default settings (when the plugin keeps settings).
    Defaults,
    /// Watching now and Home list rows (when the server has the plugin).
    Household,
}

/// The tabs in menu order: focus id, tab and name.
const TABS: [(&str, Tab, &str); 16] = [
    ("admin-tab-overview", Tab::Overview, "admin.overview"),
    ("admin-tab-users", Tab::Users, "admin.users"),
    ("admin-tab-libraries", Tab::Libraries, "admin.libraries"),
    ("admin-tab-devices", Tab::Devices, "admin.devices"),
    ("admin-tab-sessions", Tab::Sessions, "admin.sessions"),
    ("admin-tab-activity", Tab::Activity, "admin.activity"),
    ("admin-tab-playback", Tab::Playback, "admin.playback"),
    ("admin-tab-networking", Tab::Networking, "admin.networking"),
    ("admin-tab-backups", Tab::Backups, "admin.backups"),
    ("admin-tab-tasks", Tab::Tasks, "admin.tasks"),
    ("admin-tab-logs", Tab::Logs, "admin.logs"),
    ("admin-tab-plugins", Tab::Plugins, "admin.plugins"),
    ("admin-tab-keys", Tab::Keys, "admin.keys"),
    ("admin-tab-apps", Tab::Apps, "admin.apps"),
    ("admin-tab-defaults", Tab::Defaults, "admin.defaults"),
    ("admin-tab-household", Tab::Household, "admin.household"),
];

/// Restart or shut down, waiting for the admin to confirm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Power {
    Restart,
    Shutdown,
}

/// Where the server is after a restart or shut down was sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PowerState {
    /// Restart sent; waiting for the server to answer again.
    Restarting,
    /// Back after a restart.
    Back,
    /// Shut down; nothing more Lumara can do.
    Off,
    /// The server refused or didn't answer.
    Failed,
}

/// State the tabs share: the server facts (for the restart banner), which
/// tab is open, and the pending restart / shut down.
#[derive(Clone, Copy)]
pub(crate) struct AdminCtx {
    /// Latest `/System/Info`, `None` while loading or after a failure.
    pub overview: Signal<Option<SystemOverview>>,
    /// The open tab.
    pub tab: Signal<Tab>,
    /// The confirmation dialog, when open.
    pub confirm: Signal<Option<Power>>,
    /// Progress after confirming.
    pub power: Signal<Option<PowerState>>,
    /// A plugin reports "restart needed". Jellyfin only raises its own
    /// restart flag for installs and updates, not for turning a plugin off or
    /// removing it, so the Plugins tab sets this from the plugin list.
    pub plugins_waiting: Signal<bool>,
    /// Saved settings that only apply after a restart (networking). Jellyfin
    /// doesn't flag those either.
    pub settings_waiting: Signal<bool>,
    /// The open tab has a form with unsaved changes (see [`use_unsaved`]).
    pub unsaved: Signal<bool>,
    /// A tab the admin tried to open while `unsaved`, waiting for "Discard".
    pending_tab: Signal<Option<Tab>>,
    /// Bumped to reload `overview`.
    rev: Signal<u32>,
    /// Bumped to wait for a restart the server is doing (see
    /// [`AdminCtx::watch_restart`]).
    restart_watch: Signal<u32>,
    /// Connection health, told when a restart is on purpose so its banner
    /// stays out of the way of the restart's own progress line.
    health: crate::fault::Health,
}

impl AdminCtx {
    /// Reloads the server facts (after a plugin change, so the
    /// restart-needed banner appears straight away). The load runs in the
    /// Server screen's own scope (an effect watching `rev`), so it finishes
    /// even when the dialog or card that asked for it has already closed.
    pub fn refresh(self) {
        let mut rev = self.rev;
        let next = *rev.peek() + 1;
        rev.set(next);
    }

    /// Shows the restart progress until the server is back, for a restart
    /// that's already been asked for (Restart, or restoring a backup). The
    /// wait runs in the Server screen's scope, so it carries on when the tab
    /// that started it is closed.
    pub fn watch_restart(self) {
        self.health.expect_outage();
        let mut w = self.restart_watch;
        let next = *w.peek() + 1;
        w.set(next);
    }
}

/// The shared state, from any tab.
pub(crate) fn use_admin() -> AdminCtx {
    use_context::<AdminCtx>()
}

/// Tells the Server screen whether this form has unsaved changes, so
/// switching tabs asks first. Clears itself when the form goes away.
pub(crate) fn use_unsaved(dirty: bool) {
    let ctx = use_admin();
    let mut unsaved = ctx.unsaved;
    use_effect(use_reactive!(|dirty| {
        if *unsaved.peek() != dirty {
            unsaved.set(dirty);
        }
    }));
    use_drop(move || unsaved.set(false));
}

/// The standard Jellyfin dashboard for a server address
/// ("http://192.168.1.20:8096" -> "http://192.168.1.20:8096/web/?stock=1#/dashboard").
/// `?stock=1` opens it even in Replace mode, without changing this
/// browser's choice.
fn dashboard_address(server_url: &str) -> String {
    stock_address(server_url, "dashboard")
}

/// A page of the standard web app, e.g. `configurationpage?name=TMDb`.
pub(crate) fn stock_address(server_url: &str, route: &str) -> String {
    format!("{}/web/?stock=1#/{route}", server_url.trim_end_matches('/'))
}

/// The server address of the signed-in account, for links into the standard
/// dashboard. `None` on TVs: they can't open new tabs.
pub(crate) fn use_stock_base() -> Option<String> {
    let conn = use_connection();
    let app = crate::state::use_app();
    if app.form() == crate::form::FormFactor::Tv {
        return None;
    }
    conn.active.read().as_ref().map(|a| a.server_url.clone())
}

/// What anyone else sees here, from an old link.
#[component]
fn NotAdmin() -> Element {
    let nav = navigator();
    use_initial_focus("admin-home");
    rsx! {
        EmptyState { icon: Icon::Info, title: t("admin.not_admin").to_string(),
            Button { id: "admin-home", primary: true, label: t("common.go_home").to_string(), onactivate: move |_| { nav.push(Route::Home {}); } }
        }
    }
}

/// Sets up what the Server screen and a plugin's settings screen share, and
/// keeps it current: the server facts, and the wait after a restart. Call it
/// once, at the top of a screen.
pub(crate) fn use_admin_state() -> AdminCtx {
    let conn = use_connection();
    let focus = crate::focus::use_focus();
    let ctx = use_context_provider(|| AdminCtx {
        overview: Signal::new(None),
        // Back from a plugin's settings, the tab they were opened from.
        tab: Signal::new(
            focus
                .take_note()
                .and_then(|open| TABS.iter().find(|(id, _, _)| *id == open))
                .map_or(Tab::Overview, |(_, tab, _)| *tab),
        ),
        confirm: Signal::new(None),
        power: Signal::new(None),
        plugins_waiting: Signal::new(false),
        settings_waiting: Signal::new(false),
        unsaved: Signal::new(false),
        pending_tab: Signal::new(None),
        rev: Signal::new(0),
        restart_watch: Signal::new(0),
        health: consume_context::<crate::fault::Health>(),
    });
    let mut overview = ctx.overview;
    let mut waiting = ctx.plugins_waiting;
    let rev = ctx.rev;
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            if let Ok(o) = server.system_overview().await {
                overview.set(Some(o));
            }
            // Turning a plugin off or removing it needs a restart that
            // Jellyfin doesn't flag; the plugin list says so instead.
            if let Ok(list) = server.plugins().await {
                waiting.set(list.iter().any(|p| p.status.waits_for_restart()));
            }
        });
    });
    let restart_watch = ctx.restart_watch;
    use_effect(move || {
        if restart_watch() == 0 {
            return;
        }
        let Some(server) = conn.server() else { return };
        spawn(follow_restart(ctx, server));
    });
    ctx
}

/// The Server screen.
#[component]
pub fn Admin() -> Element {
    let conn = use_connection();
    let ctx = use_admin_state();
    let mut tab = ctx.tab;
    let mut unsaved = ctx.unsaved;
    let mut pending = ctx.pending_tab;
    let id_of = |tab: Tab| {
        TABS.iter()
            .find(|(_, t, _)| *t == tab)
            .map(|(id, _, _)| *id)
    };
    use_initial_focus(id_of(*tab.peek()).unwrap_or("admin-tab-overview"));
    // Hooks before the early return (Dioxus requires a fixed hook order).
    let requests = crate::requests::use_requests();
    let stock_base = use_stock_base();
    let focus = crate::focus::use_focus();
    let app = crate::state::use_app();
    let keep = focus.clone();
    use_effect(move || {
        if let Some(id) = id_of(tab()) {
            keep.keep(id);
        }
    });
    if !*conn.admin.read() {
        return rsx! { NotAdmin {} };
    }
    let dashboard_url = stock_base.as_deref().map(dashboard_address);
    // The Apps tab only appears when the plugin manages Seerr or an *arr app.
    let f = requests.features.read().clone();
    let apps = f.seerr || f.calendar || f.downloads || f.bazarr;
    let defaults = app
        .caps
        .read()
        .has(lumara_core::settings::Capability::ServerSettingsSync);
    // The Household tab needs the Companion plugin. Not a hook: this runs
    // after the early return above.
    let plugin = *consume_context::<crate::companion::Companion>()
        .available
        .read();
    let tabs: Vec<(&str, Tab, &str)> = TABS
        .into_iter()
        .filter(|(_, t, _)| {
            (*t != Tab::Apps || apps)
                && (*t != Tab::Defaults || defaults)
                && (*t != Tab::Household || plugin)
        })
        .collect();
    // Sixteen pages are a menu at the side, as in Settings; a phone keeps them
    // in a line to swipe through.
    let side = app.form() != crate::form::FormFactor::Touch;
    let menu_group = if side { "admin-menu" } else { "admin-tabs" };
    let open_id = tabs
        .iter()
        .find(|(_, which, _)| *which == tab())
        .map(|(id, _, _)| id.to_string());
    rsx! {
        section { class: if side { "lm-admin lm-admin-wide" } else { "lm-admin" },
            header { class: "lm-page-head lm-admin-head",
                h1 { "{t(\"admin.title\")}" }
                // For what Lumara doesn't edit (tuners, branding, task
                // triggers). Not on TVs: no new tabs there.
                if let Some(url) = dashboard_url {
                    Button { id: "admin-dashboard", icon: Icon::Compass, label: t("admin.open_dashboard").to_string(),
                        onactivate: move |_| lumara_platform::hosted::open_in_new_tab(&url) }
                }
            }
            div { class: if side { "lm-settings lm-admin-frame" } else { "" },
            div { class: if side { "lm-settings-nav lm-glass" } else { "lm-seasons lm-admin-tabs" }, role: "tablist",
                "aria-label": "{t(\"admin.title\")}", "aria-orientation": if side { "vertical" } else { "horizontal" },
                for (id, which, key) in tabs {
                    Focusable { key: "{id}", id: id.to_string(), group: menu_group.to_string(), class: if side { "lm-section-link" } else { "lm-nav-item" },
                        current: tab() == which, role: "tab",
                        onactivate: move |_| if which != *tab.peek() {
                            if *unsaved.peek() { pending.set(Some(which)); } else { tab.set(which); }
                        },
                        "{t(key)}"
                    }
                }
            }
            div { class: "lm-admin-panel",
                // Left returns to the open page's entry in the menu, not to
                // one that was only passed on the way here.
                onfocusin: move |_| if side && let Some(open) = &open_id { focus.remember(menu_group, open) },
            PowerStatus {}
            RestartBanner {}
            match tab() {
                Tab::Overview => rsx! { overview::Overview {} },
                Tab::Users => rsx! { users::Users {} },
                Tab::Libraries => rsx! { libraries::Libraries {} },
                Tab::Playback => rsx! { playback::Playback {} },
                Tab::Networking => rsx! { networking::Networking {} },
                Tab::Backups => rsx! { backups::Backups {} },
                Tab::Devices => rsx! { devices::Devices {} },
                Tab::Keys => rsx! { keys::Keys {} },
                Tab::Sessions => rsx! { sessions::Sessions {} },
                Tab::Activity => rsx! { activity::Activity {} },
                Tab::Tasks => rsx! { tasks::Tasks {} },
                Tab::Logs => rsx! { logs::Logs {} },
                Tab::Plugins => rsx! { plugins::Plugins {} },
                Tab::Apps => rsx! { apps::Apps {} },
                Tab::Defaults => rsx! { defaults::Defaults {} },
                Tab::Household => rsx! { household::Household {} },
            }
            }
            }
            ConfirmPower {}
            if let Some(next) = pending() {
                ConfirmDialog { scope: "admin-leave-confirm".to_string(), title: t("admin.discard_title").to_string(),
                    body: t("admin.discard_body_page").to_string(), action: t("admin.discard").to_string(), danger: true,
                    onconfirm: move |_| { pending.set(None); unsaved.set(false); tab.set(next); },
                    onclose: move |_| pending.set(None) }
            }
        }
    }
}

/// "Restart the server to finish installing Bookshelf." with a Restart
/// button, whenever Jellyfin says a restart is waiting.
#[component]
fn RestartBanner() -> Element {
    let ctx = use_admin();
    let mut confirm = ctx.confirm;
    let Some(o) = ctx.overview.read().clone() else {
        return rsx! {};
    };
    // Hidden while a restart or shut down is under way (its own status shows).
    let busy = matches!(
        *ctx.power.read(),
        Some(PowerState::Restarting | PowerState::Off)
    );
    let waiting = *ctx.plugins_waiting.read() || *ctx.settings_waiting.read();
    if !(o.pending_restart || waiting) || busy {
        return rsx! {};
    }
    let text = if o.completed_installations.is_empty() {
        t("admin.restart_needed").to_string()
    } else {
        t("admin.restart_needed_for").replace("{list}", &o.completed_installations.join(", "))
    };
    rsx! {
        div { class: "lm-notice lm-admin-banner", role: "status",
            span { class: "lm-notice-icon", IconView { icon: Icon::Refresh } }
            span { class: "lm-notice-text", "{text}" }
            if o.can_restart {
                Button { id: "admin-banner-restart", label: t("admin.restart").to_string(),
                    onactivate: move |_| confirm.set(Some(Power::Restart)) }
            }
        }
    }
}

/// What happened after a restart or shut down was confirmed.
#[component]
fn PowerStatus() -> Element {
    let ctx = use_admin();
    let Some(state) = *ctx.power.read() else {
        return rsx! {};
    };
    let (key, role) = match state {
        PowerState::Restarting => ("admin.restarting", "status"),
        PowerState::Back => ("admin.restarted", "status"),
        PowerState::Off => ("admin.shut_down", "status"),
        PowerState::Failed => ("admin.power_failed", "alert"),
    };
    rsx! {
        div { class: "lm-notice lm-admin-banner", role: role, "data-state": "{key}",
            span { class: "lm-notice-icon", IconView { icon: if state == PowerState::Failed { Icon::Info } else { Icon::Refresh } } }
            span { class: "lm-notice-text", "{t(key)}" }
        }
    }
}

/// How long Lumara waits for a restarting server before giving up.
const RESTART_WAIT: Duration = Duration::from_secs(180);

/// How long a restarting server may keep answering before Lumara assumes the
/// restart already happened.
const GOING_DOWN: Duration = Duration::from_secs(30);

/// Shows "Restarting" and waits for the server to go away and come back
/// (after Restart, or a backup restore, which restarts the server itself),
/// then "The server is back", fading after a while; "Failed" if it doesn't
/// return within [`RESTART_WAIT`].
async fn follow_restart(ctx: AdminCtx, server: crate::session::Server) {
    let mut power = ctx.power;
    let mut overview = ctx.overview;
    let mut settings_waiting = ctx.settings_waiting;
    power.set(Some(PowerState::Restarting));
    // The server keeps answering for a moment before it stops, so first wait
    // for it to go quiet (or 30 s, for a very quick restart), then for it to
    // answer again.
    let step = Duration::from_secs(2);
    let mut waited = Duration::ZERO;
    while waited < GOING_DOWN && server.system_overview().await.is_ok() {
        crate::time::sleep(step).await;
        waited += step;
    }
    while waited < RESTART_WAIT {
        if let Ok(o) = server.system_overview().await {
            overview.set(Some(o));
            // Network settings saved before the restart now apply.
            settings_waiting.set(false);
            power.set(Some(PowerState::Back));
            // "The server is back" fades out of the way after a while.
            crate::time::sleep(Duration::from_secs(8)).await;
            if *power.peek() == Some(PowerState::Back) {
                power.set(None);
            }
            return;
        }
        crate::time::sleep(step).await;
        waited += step;
    }
    power.set(Some(PowerState::Failed));
}

/// The restart / shut down confirmation.
#[component]
fn ConfirmPower() -> Element {
    let ctx = use_admin();
    let conn = use_connection();
    let mut confirm = ctx.confirm;
    let Some(which) = *confirm.read() else {
        return rsx! {};
    };
    let (title, body, action) = match which {
        Power::Restart => ("admin.restart_title", "admin.restart_body", "admin.restart"),
        Power::Shutdown => (
            "admin.shutdown_title",
            "admin.shutdown_body",
            "admin.shutdown",
        ),
    };
    let go = move |_| {
        confirm.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let mut power = ctx.power;
            let sent = match which {
                Power::Restart => server.restart_server().await,
                Power::Shutdown => server.shutdown_server().await,
            };
            if sent.is_err() {
                power.set(Some(PowerState::Failed));
                return;
            }
            if which == Power::Shutdown {
                power.set(Some(PowerState::Off));
                return;
            }
            ctx.watch_restart();
        });
    };
    // Restarting finishes an update and the server comes back by itself. Shutting
    // down needs someone at the server to undo it, so that starts on Cancel.
    let initial = match which {
        Power::Restart => "admin-power-go",
        Power::Shutdown => "admin-power-cancel",
    };
    rsx! {
        Dialog { scope: "admin-power".to_string(), title: t(title).to_string(), initial: initial.to_string(),
            onclose: move |_| confirm.set(None),
            p { class: "lm-dialog-text", "{t(body)}" }
            div { class: "lm-form-actions",
                Button { id: "admin-power-go", group: "admin-power".to_string(), danger: true, label: t(action).to_string(), onactivate: go }
                Button { id: "admin-power-cancel", group: "admin-power".to_string(), label: t("reviews.cancel").to_string(),
                    onactivate: move |_| confirm.set(None) }
            }
        }
    }
}
