//! The Server screen's Apps tab (admins): the *arr apps' health (with
//! Prowlarr's failing indexers), Jellystat's most-watched lists, every person's
//! Seerr account with one-step import, and copying *arr tags now.

use dioxus::prelude::*;
use lumara_core::requests::{SeerrUserAudit, ServiceHealth, WatchStats};

use crate::components::Button;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::requests::{gateway, use_requests};
use crate::session::use_connection;

/// The Apps tab.
#[component]
pub(super) fn Apps() -> Element {
    let requests = use_requests();
    let f = requests.features.read().clone();
    rsx! {
        Health {}
        Stats {}
        if f.seerr { SeerrAccounts {} }
        Tags {}
    }
}

#[component]
fn Health() -> Element {
    let conn = use_connection();
    let health = use_resource(move || async move { gateway(&conn.server()?).health().await.ok() });
    let list: Vec<ServiceHealth> = health.read().clone().flatten().unwrap_or_default();
    rsx! {
        section { class: "lm-admin-list",
            h2 { class: "lm-row-title", "{t(\"apps.health\")}" }
            if health.read().is_none() { crate::fault::screens::Loading { } }
            if health.read().is_some() && list.is_empty() { p { class: "lm-empty", "{t(\"apps.none\")}" } }
            for h in list { HealthCard { key: "{h.service}", health: h.clone() } }
        }
    }
}

#[component]
fn HealthCard(health: ServiceHealth) -> Element {
    let h = health;
    let error = h.issues.iter().any(|i| i.level == "error") || !h.failing_indexers.is_empty();
    let (state, label) = if !h.reachable {
        ("failed", t("apps.unreachable"))
    } else if error || !h.issues.is_empty() {
        ("warning", t("apps.attention"))
    } else {
        ("available", t("apps.ok"))
    };
    let indexers = h.indexers.map(|n| {
        if h.failing_indexers.is_empty() {
            crate::i18n::count(n as usize, "apps.indexers_one", "apps.indexers")
        } else {
            t("apps.indexers_failing").replace("{list}", &h.failing_indexers.join(", "))
        }
    });
    rsx! {
        div { class: "lm-admin-card",
            div { class: "lm-admin-card-head",
                strong { "{h.service}" }
                span { class: "lm-status-pill", "data-status": "{state}", "{label}" }
                if !h.version.is_empty() { span { class: "lm-hint", "{h.version}" } }
            }
            if let Some(i) = indexers { p { class: "lm-hint", "{i}" } }
            for (n, i) in h.issues.iter().enumerate() {
                p { key: "{n}", class: "lm-hint lm-admin-issue", "data-level": "{i.level}", "{i.message}" }
            }
        }
    }
}

#[component]
fn Stats() -> Element {
    let conn = use_connection();
    let stats = use_resource(move || async move { gateway(&conn.server()?).stats().await.ok() });
    let Some(Some(s)) = stats.read().clone() else {
        return rsx! {};
    };
    let WatchStats {
        days,
        movies,
        series,
        music,
        users,
    } = s;
    let heading = t("apps.most_watched").replace("{d}", &days.to_string());
    rsx! {
        section { class: "lm-admin-list",
            h2 { class: "lm-row-title", "{heading}" }
            div { class: "lm-stats",
                for (label, list) in [("apps.films", movies), ("apps.shows", series), ("apps.music", music), ("apps.people", users)] {
                    if !list.is_empty() {
                        div { key: "{label}", class: "lm-stats-col",
                            h3 { "{t(label)}" }
                            ol {
                                for p in list { li { key: "{p.name}", span { "{p.name}" } span { class: "lm-hint lm-tabular", " {p.plays}" } } }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn SeerrAccounts() -> Element {
    let conn = use_connection();
    let actions = crate::item_actions::use_item_actions();
    let mut revision = use_signal(|| 0u32);
    let users = use_resource(move || {
        let _ = revision();
        async move { gateway(&conn.server()?).seerr_users().await.ok() }
    });
    let mut picked = use_signal(Vec::<String>::new);
    let mut busy = use_signal(|| false);
    let list: Vec<SeerrUserAudit> = users.read().clone().flatten().unwrap_or_default();
    let importable = list.iter().any(|u| !u.linked && !u.disabled);
    let import = move |_| {
        let ids = picked.peek().clone();
        if ids.is_empty() || *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let r = gateway(&server).import_users(&ids).await;
                actions.flash(match r {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                });
                picked.set(Vec::new());
                revision += 1;
            }
            busy.set(false);
        });
    };
    rsx! {
        section { class: "lm-admin-list",
            h2 { class: "lm-row-title", "{t(\"apps.seerr_accounts\")}" }
            p { class: "lm-hint", "{t(\"apps.seerr_accounts_help\")}" }
            for u in list.iter() {
                {
                    let id = u.user_id.clone();
                    let can_pick = !u.linked && !u.disabled;
                    let on = picked.read().contains(&id);
                    let state = if u.linked {
                        let perms = if u.permissions.is_empty() { t("apps.no_permissions").to_string() } else { u.permissions.join(", ") };
                        if u.requests > 0 { format!("{perms} \u{00b7} {}", crate::i18n::count(u.requests as usize, "apps.requests_one", "apps.requests")) } else { perms }
                    } else if u.disabled { t("apps.disabled").to_string() } else { t("apps.no_account").to_string() };
                    rsx! {
                        div { key: "{u.user_id}", class: "lm-admin-card",
                            if can_pick {
                                Focusable { id: format!("seerr-user-{id}"), group: "seerr-users".to_string(), class: "lm-check-row",
                                    current: on, role: "checkbox", label: format!("{} {state}", u.name),
                                    onactivate: move |_| {
                                        let mut list = picked.peek().clone();
                                        if let Some(i) = list.iter().position(|x| *x == id) { list.remove(i); } else { list.push(id.clone()); }
                                        picked.set(list);
                                    },
                                    span { class: "lm-check-box", "aria-hidden": "true", if on { crate::icons::IconView { icon: crate::icons::Icon::Check } } }
                                    strong { "{u.name}" }
                                    span { class: "lm-hint", " {state}" }
                                }
                            } else {
                                div { class: "lm-admin-card-head", strong { "{u.name}" } span { class: "lm-hint", "{state}" } }
                            }
                            for w in u.warnings.iter() { p { key: "{w}", class: "lm-hint lm-admin-issue", "data-level": "warning", "{w}" } }
                        }
                    }
                }
            }
            if importable {
                div { class: "lm-form-actions",
                    Button { id: "seerr-import", label: t("apps.import").to_string(), disabled: busy() || picked.read().is_empty(), onactivate: import }
                }
            }
        }
    }
}

#[component]
fn Tags() -> Element {
    let conn = use_connection();
    let mut result = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let run = move |_| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        result.set(Some(t("apps.tags_running").to_string()));
        spawn(async move {
            if let Some(server) = conn.server() {
                result.set(Some(match gateway(&server).tag_sync().await {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                }));
            }
            busy.set(false);
        });
    };
    rsx! {
        section { class: "lm-admin-list",
            h2 { class: "lm-row-title", "{t(\"apps.tags\")}" }
            p { class: "lm-hint", "{t(\"apps.tags_help\")}" }
            div { class: "lm-form-actions",
                Button { id: "apps-tags", label: t("apps.tags_now").to_string(), disabled: busy(), onactivate: run }
            }
            if let Some(r) = result() { p { class: "lm-hint", role: "status", "{r}" } }
        }
    }
}
