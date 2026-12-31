//! The bar along the top: where you can go, and the clock, bell and account
//! at the right.
//!
//! Each place is an icon. The one that's pointed at (or selected with the
//! remote) opens up and shows its name, so the bar stays short and the artwork
//! below keeps the attention; Settings > Navigation can keep every name in
//! view. Library opens a menu of the server's libraries under itself, so any of
//! them is two presses away from every screen. Random suggests something to
//! watch. Settings > Navigation decides which places are there, and their order.
//! The name at the right opens the menu for changing who's watching
//! ([`crate::profiles`]).

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::LibraryKind;

use crate::app::Route;
use crate::components::{Avatar, Button, Dialog, DialogAction};
use crate::focus::{Focusable, use_focus};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::screens::pick::{PickDialog, home_query};
use crate::screens::settings_list::shown_items;
use crate::session::use_connection;
use crate::state::use_app;

/// How long places take to make room for each other; `--lm-d-bar` in
/// lumara.css is the same.
#[cfg(target_arch = "wasm32")]
const GLIDE_MS: u32 = 220;

/// The bar. `route` is the open screen, whose place is marked; `kid_locked`
/// leaves out the places a kid profile can't open without the PIN.
#[component]
pub fn TopBar(route: Route, kid_locked: bool) -> Element {
    let state = use_app();
    let nav = navigator();
    let conn = use_connection();
    let requests = crate::requests::use_requests();
    let mut libraries_open = use_signal(|| false);
    let mut random_open = use_signal(|| false);
    let mut profiles_open = use_signal(|| false);

    let signed_in = conn.active.read().clone();
    let person = signed_in.is_some();
    let admin = *conn.admin.read();
    let features = requests.features.read().clone();
    let discover = person && !kid_locked && features.can_discover();
    let requests_tab =
        crate::screens::requests::Tab::first(&features).filter(|_| person && !kid_locked);

    let on_accounts = matches!(route, Route::Accounts {});
    // A locked kid profile goes to the Accounts screen, which asks for the PIN.
    let switches = person && !kid_locked && !on_accounts;
    let account_label = match &signed_in {
        Some(a) if switches => t("profiles.chip").replace("{name}", &a.user_name),
        _ => t("accounts.title").to_string(),
    };
    let watching = signed_in.clone();
    let library = match &route {
        Route::Library { id } => Some(id.clone()),
        _ => None,
    };
    let touch = state.form() == FormFactor::Touch;
    let names = !touch && state.choice("navigation.bar_names", "selected") == "always";
    // The person's own choice and order, without what isn't there for them.
    let places: Vec<String> = shown_items(&state, "navigation.places")
        .into_iter()
        .filter(|place| match place.as_str() {
            "home" => true,
            "search" | "library" | "random" => person,
            "discover" => discover,
            "requests" => requests_tab.is_some(),
            "settings" => !kid_locked,
            "admin" => admin && !kid_locked,
            _ => false,
        })
        .collect();

    rsx! {
        header { class: "lm-topbar",
            div { class: "lm-brand",
                // Decorative: the name next to it is the accessible label.
                img { class: "lm-brand-mark", src: crate::brand::topbar_mark(), alt: "", "aria-hidden": "true" }
                "{t(\"app.name\")}"
            }
            nav { class: "lm-nav lm-glass", "aria-label": "{t(\"nav.main\")}",
                onmounted: move |_evt: MountedEvent| {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(row) = _evt.data().downcast::<web_sys::Element>() {
                        lumara_platform::glide::glide(row, GLIDE_MS);
                    }
                },
                "data-names": if names { "always" } else { "selected" },
                // A narrow phone leaves out the open one's name when there are
                // many, see lumara.css.
                "data-many": match places.len() { 0..=5 => "false", 6..=7 => "true", _ => "most" },
                // Keyed, so a place that arrives late (Discover) doesn't rebuild
                // the ones after it, one of which may be selected.
                {places.iter().map(|place| match place.as_str() {
                        "home" => rsx! { NavPlace { key: "{place}", id: "nav-home", icon: Icon::Home, label: t("nav.home"),
                            current: matches!(route, Route::Home {}),
                            onactivate: move |_| { nav.replace(Route::Home {}); } } },
                        "search" => rsx! { NavPlace { key: "{place}", id: "nav-search", icon: Icon::Search, label: t("nav.search"),
                            current: matches!(route, Route::Search {}),
                            onactivate: move |_| { nav.push(Route::Search {}); } } },
                        "library" => rsx! { NavPlace { key: "{place}", id: "nav-library", icon: Icon::Library, label: t("nav.library"),
                            current: library.is_some(), menu_open: libraries_open(),
                            onactivate: move |_| libraries_open.set(true) } },
                        "random" => rsx! { NavPlace { key: "{place}", id: "nav-random", icon: Icon::Shuffle, label: t("nav.random"),
                            current: false,
                            onactivate: move |_| random_open.set(true) } },
                        "discover" => rsx! { NavPlace { key: "{place}", id: "nav-discover", icon: Icon::Compass, label: t("nav.discover"),
                            current: matches!(route, Route::Discover {} | Route::DiscoverAll { .. } | Route::RequestTitle { .. }),
                            onactivate: move |_| { nav.push(Route::Discover {}); } } },
                        "requests" => rsx! { NavPlace { key: "{place}", id: "nav-requests", icon: Icon::Inbox, label: t("nav.requests"),
                            current: matches!(route, Route::Requests { .. }),
                            onactivate: move |_| {
                                if let Some(tab) = requests_tab {
                                    nav.push(Route::Requests { tab: tab.id().to_string() });
                                }
                            } } },
                        "settings" => rsx! { NavPlace { key: "{place}", id: "nav-settings", icon: Icon::Settings, label: t("nav.settings"),
                            current: matches!(route, Route::Settings { .. }),
                            onactivate: move |_| { nav.push(Route::Settings { section: "appearance".into() }); } } },
                        _ => rsx! { NavPlace { key: "{place}", id: "nav-admin", icon: Icon::Server, label: t("nav.admin"),
                            current: matches!(route, Route::Admin {} | Route::PluginSettings { .. }),
                            onactivate: move |_| { nav.push(Route::Admin {}); } } },
                })}
            }
            div { class: "lm-topbar-end",
                if state.appearance().clock { Clock {} }
                if person { NoticesBell { current: matches!(route, Route::Notices {}) } }
                Focusable {
                    id: "nav-account",
                    group: "nav".to_string(),
                    class: "lm-nav-item lm-account-chip",
                    current: on_accounts,
                    label: account_label,
                    menu_open: switches.then_some(profiles_open()),
                    // A toggle: on the Accounts screen it goes back to where you were.
                    onactivate: move |_| {
                        if on_accounts {
                            if nav.can_go_back() { crate::app::go_back(); } else { nav.replace(Route::Home {}); }
                        } else if switches {
                            profiles_open.set(true);
                        } else {
                            nav.push(Route::Accounts {});
                        }
                    },
                    match signed_in {
                        Some(a) => rsx! { Avatar { name: a.user_name.clone() } span { class: "lm-account-name", "{a.user_name}" } },
                        None => rsx! { span { class: "lm-account-signin", "{t(\"accounts.sign_in\")}" } },
                    }
                }
            }
        }
        if libraries_open() && person {
            LibraryMenu { current: library, onclose: move |_| libraries_open.set(false) }
        }
        if let Some(active) = watching.filter(|_| profiles_open()) {
            crate::profiles::ProfileMenu { active, onclose: move |_| profiles_open.set(false) }
        }
        if random_open() && person {
            PickDialog { query: home_query(), onclose: move |_| random_open.set(false) }
        }
    }
}

/// One place in the bar: an icon whose name slides out while it's selected.
/// `menu_open` is for a place that opens a menu instead of a screen: it's said
/// to screen readers, and the name stays out while the menu is under it.
#[component]
fn NavPlace(
    id: &'static str,
    icon: Icon,
    label: &'static str,
    current: bool,
    #[props(default)] menu_open: Option<bool>,
    onactivate: EventHandler<()>,
) -> Element {
    let class = if menu_open == Some(true) {
        "lm-nav-item lm-nav-place lm-nav-open"
    } else {
        "lm-nav-item lm-nav-place"
    };
    // Each icon has a small movement of its own (`.lm-go-*` in lumara.css).
    let class = format!("{class} lm-go-{}", id.trim_start_matches("nav-"));
    rsx! {
        Focusable { id, group: "nav".to_string(), class, current, label: label.to_string(), menu_open,
            onactivate: move |_| onactivate.call(()),
            IconView { icon }
            // The spoken name is the label above, whether or not this shows.
            span { class: "lm-nav-name", "aria-hidden": "true", span { "{label}" } }
        }
    }
}

/// The icon for a kind of library.
pub(crate) fn library_icon(kind: LibraryKind) -> Icon {
    match kind {
        LibraryKind::Movies => Icon::Film,
        LibraryKind::Shows => Icon::Tv,
        LibraryKind::Music => Icon::Music,
        LibraryKind::Collections => Icon::Stack,
        LibraryKind::HomeVideos => Icon::Picture,
        LibraryKind::LiveTv => Icon::Antenna,
        LibraryKind::Other => Icon::Folder,
    }
}

/// The server's libraries in a menu under "Library" (a sheet from the bottom
/// on phones), in the server's order. `current` is the one that's open.
#[component]
fn LibraryMenu(current: Option<String>, onclose: EventHandler<()>) -> Element {
    let nav = navigator();
    let focus = use_focus();
    let conn = use_connection();
    let mut failed = use_signal(|| false);
    // Usually there already: Home and every library ask for the same list.
    let waiting = use_hook(move || {
        let missing = conn.libraries.peek().is_none();
        if missing {
            spawn(async move {
                let mut conn = conn;
                conn.ensure_libraries().await;
                failed.set(conn.libraries.peek().is_none());
            });
        }
        missing
    });
    let libraries = conn.libraries.read().clone();
    let row = |id: &str| format!("library-menu-{id}");
    let leaving = focus.clone();
    let first = libraries.as_ref().and_then(|l| {
        let open = l.iter().find(|l| Some(&l.id) == current.as_ref());
        open.or(l.first()).map(|l| row(&l.id))
    });
    // When the list arrives while the menu is open, the selection moves to it.
    let arrived = first.clone();
    use_effect(use_reactive!(|arrived| {
        if let Some(id) = arrived.filter(|_| waiting) {
            let focus = focus.clone();
            spawn(async move {
                crate::time::sleep(Duration::from_millis(30)).await;
                focus.focus(&id);
            });
        }
    }));

    let note = match &libraries {
        Some(l) if l.is_empty() => Some(t("nav.library.none")),
        Some(_) => None,
        None if failed() => Some(t("nav.library.failed")),
        None => Some(t("common.loading")),
    };
    rsx! {
        Dialog { scope: "library-menu", title: t("nav.library").to_string(), under: "nav-library", initial: first,
            onclose: move |_| onclose.call(()),
            if let Some(note) = note {
                p { class: "lm-dialog-text", role: "status", "{note}" }
                // Something to select, so OK and Back work here too.
                div { class: "lm-form-actions",
                    Button { id: "library-menu-done", group: "library-menu", label: t("dialog.close").to_string(),
                        onactivate: move |_| onclose.call(()) }
                }
            }
            for l in libraries.unwrap_or_default() {
                DialogAction { key: "{l.id}", id: row(&l.id), group: "library-menu", icon: library_icon(l.kind),
                    label: l.name.clone(), checked: Some(&l.id) == current.as_ref(),
                    onactivate: {
                        let open = Some(&l.id) == current.as_ref();
                        let id = l.id.clone();
                        let leaving = leaving.clone();
                        move |_| {
                            if !open {
                                leaving.leave_modal("library-menu");
                            }
                            onclose.call(());
                            if !open {
                                nav.push(Route::Library { id: id.clone() });
                            }
                        }
                    } }
            }
        }
    }
}

/// The bell in the top bar: opens the notifications list, with the number
/// not seen yet (hidden at 0). Pressing it on the list goes back.
#[component]
fn NoticesBell(current: bool) -> Element {
    let notices = crate::notices::use_notices();
    let nav = navigator();
    let unread = notices.unread();
    let label = if unread == 0 {
        t("notices.title").to_string()
    } else {
        crate::i18n::count(unread, "notices.bell_one", "notices.bell_many")
    };
    let badge = if unread > 9 {
        "9+".to_string()
    } else {
        unread.to_string()
    };
    rsx! {
        Focusable { id: "nav-notices", group: "nav".to_string(), class: "lm-nav-item lm-bell", current,
            label: label.clone(), tooltip: label,
            onactivate: move |_| {
                if current {
                    if nav.can_go_back() { crate::app::go_back(); } else { nav.replace(Route::Home {}); }
                } else {
                    nav.push(Route::Notices {});
                }
            },
            IconView { icon: Icon::Bell }
            if unread > 0 { span { class: "lm-bell-badge", "aria-hidden": "true", "{badge}" } }
        }
    }
}

/// Top-right clock in the device's 12- or 24-hour format, updated every 15 seconds (minute precision is enough and
/// keeps wake-ups rare on TVs).
#[component]
fn Clock() -> Element {
    let mut now = use_signal(|| crate::time::clock_in(0));
    use_future(move || async move {
        loop {
            crate::time::sleep(Duration::from_secs(15)).await;
            now.set(crate::time::clock_in(0));
        }
    });
    let text = now().unwrap_or_default();
    rsx! { div { class: "lm-clock", "aria-label": "Time", "{text}" } }
}
