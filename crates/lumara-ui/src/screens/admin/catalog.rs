//! The Plugins tab's catalogue and repositories.
//!
//! - **Catalogue:** every plugin the server's enabled repositories list,
//!   grouped by category, with search. Install (or update) asks the server to
//!   fetch the newest build it can run; nothing is downloaded to the device.
//!   Plugins from anywhere but the official Jellyfin repository get a
//!   warning first: they run with the server's full rights.
//! - **Repositories:** the manifest addresses the server reads, with on/off,
//!   remove (with a confirmation) and add (with a third-party warning).
//!   Jellyfin has no add/remove call; the whole list is saved each time.

use std::collections::BTreeMap;

use dioxus::prelude::*;
use lumara_core::admin::plugins::{
    CatalogPackage, Repository, check_repository_url, is_official_repository, version_cmp,
};

use super::plugins::{JobState, use_plugins};
use super::use_admin;
use crate::components::{Button, Dialog, ToggleChip, Work};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;

/// What a catalogue entry offers on this server.
#[derive(Debug, Clone, PartialEq)]
enum Offer {
    /// Not installed and a compatible build exists.
    Install(String),
    /// Installed, and the catalogue has a newer compatible build.
    Update(String),
    /// Installed and current.
    Installed(String),
    /// No build for this server version.
    Incompatible,
}

/// The one-line summary, or the description when there's none. Some
/// manifests carry a lone "." as a placeholder; that counts as none.
fn summary_of(p: &CatalogPackage) -> String {
    [&p.overview, &p.description]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| s.chars().filter(|c| c.is_alphanumeric()).count() > 1)
        .unwrap_or("")
        .to_string()
}

/// Search matches the name, summary, owner or category (case-insensitive).
fn matches(p: &CatalogPackage, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty()
        || [&p.name, &p.overview, &p.owner, &p.category]
            .iter()
            .any(|f| f.to_lowercase().contains(&q))
}

/// The Catalogue view.
#[component]
pub(super) fn Catalog() -> Element {
    let ctx = use_plugins();
    let admin = use_admin();
    let mut query = use_signal(String::new);
    let server_version = admin
        .overview
        .read()
        .as_ref()
        .map(|o| o.version.clone())
        .unwrap_or_default();
    let installed = ctx.installed.read().clone().flatten().unwrap_or_default();
    let Some(loaded) = ctx.catalog.read().clone() else {
        return rsx! { crate::fault::screens::Loading { text: t("admin.catalog_loading").to_string() } };
    };
    let Some(list) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.catalog_failed\")}" } };
    };
    let q = query();
    let mut groups: BTreeMap<String, Vec<(CatalogPackage, Offer)>> = BTreeMap::new();
    for p in list.into_iter().filter(|p| matches(p, &q)) {
        let have = installed
            .iter()
            .filter(|i| i.id.eq_ignore_ascii_case(&p.guid))
            .map(|i| i.version.clone())
            .max_by(|a, b| version_cmp(a, b));
        let best = p
            .newest_compatible(&server_version)
            .map(|v| v.version.clone());
        let offer = match (have, best) {
            (Some(h), Some(b)) if version_cmp(&b, &h).is_gt() => Offer::Update(b),
            (Some(h), _) => Offer::Installed(h),
            (None, Some(b)) => Offer::Install(b),
            (None, None) => Offer::Incompatible,
        };
        let cat = if p.category.trim().is_empty() {
            t("admin.task_other").to_string()
        } else {
            p.category.clone()
        };
        groups.entry(cat).or_default().push((p, offer));
    }
    rsx! {
        div { class: "lm-admin-search",
            TextField { id: "admin-catalog-search", label: t("admin.catalog_search").to_string(), value: q.clone(),
                placeholder: t("admin.catalog_search_hint").to_string(), oninput: move |v: String| query.set(v) }
        }
        if groups.is_empty() { p { class: "lm-hint", "{t(\"admin.catalog_none\")}" } }
        for (cat, items) in groups {
            section { key: "{cat}", class: "lm-admin-section",
                h2 { class: "lm-row-title", "{cat}" }
                div { class: "lm-admin-list", role: "list",
                    for (p, offer) in items { PackageCard { key: "{p.guid}-{p.name}", package: p.clone(), offer: offer.clone() } }
                }
            }
        }
    }
}

#[component]
fn PackageCard(package: CatalogPackage, offer: Offer) -> Element {
    let ctx = use_plugins();
    let p = package;
    let repo = p
        .versions
        .first()
        .map(|v| v.repository_name.clone())
        .unwrap_or_default();
    // "jellyfin · Jellyfin Stable"; once when the owner names the repository.
    let mut meta: Vec<String> = vec![p.owner.clone()];
    if !repo.eq_ignore_ascii_case(&p.owner) {
        meta.push(repo);
    }
    let meta = meta
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let summary = summary_of(&p);
    let pick = p.clone();
    rsx! {
        article { class: "lm-admin-card lm-admin-package", role: "listitem",
            div { class: "lm-admin-card-head",
                strong { "{p.name}" }
                if !p.is_official() { span { class: "lm-status-pill", "data-status": "pending", "{t(\"admin.third_party\")}" } }
            }
            if !meta.is_empty() { p { class: "lm-hint", "{meta}" } }
            if !summary.is_empty() { p { class: "lm-admin-plugin-desc", "{summary}" } }
            div { class: "lm-form-actions",
                match offer {
                    Offer::Install(v) => rsx! {
                        Button { id: format!("admin-pkg-install-{}", p.guid),
                            label: t("admin.install").to_string(), aria_label: t("admin.install_named").replace("{name}", &p.name).replace("{version}", &v),
                            onactivate: move |_| ctx.ask(pick.clone()) }
                        span { class: "lm-hint", "{v}" }
                    },
                    Offer::Update(v) => {
                        let note = t("admin.update_available").replace("{v}", &v);
                        rsx! {
                        Button { id: format!("admin-pkg-update-{}", p.guid), primary: true,
                            label: t("admin.update").to_string(), aria_label: t("admin.update_named_to").replace("{name}", &p.name).replace("{version}", &v),
                            onactivate: move |_| ctx.ask(pick.clone()) }
                        span { class: "lm-hint", "{note}" }
                        }
                    },
                    Offer::Installed(v) => {
                        let note = t("admin.installed_version").replace("{v}", &v);
                        rsx! { span { class: "lm-hint", "{note}" } }
                    },
                    Offer::Incompatible => rsx! { span { class: "lm-hint", "{t(\"admin.incompatible\")}" } },
                },
            }
        }
    }
}

/// Confirms an install or update, with the third-party warning when it
/// applies. Stays open until the server has accepted the request.
#[component]
pub(super) fn InstallDialog() -> Element {
    let ctx = use_plugins();
    let admin = use_admin();
    let mut installing = ctx.installing;
    let Some(p) = installing.read().clone() else {
        return rsx! {};
    };
    let server_version = admin
        .overview
        .read()
        .as_ref()
        .map(|o| o.version.clone())
        .unwrap_or_default();
    let Some(build) = p.newest_compatible(&server_version).cloned() else {
        return rsx! {};
    };
    let official = is_official_repository(&build.repository_url);
    // They just pressed Update or Install, so OK again goes ahead. Only a new
    // plugin from someone else starts on Cancel: that's the moment to read who
    // it's from, since it will run with full access to the server.
    let known = ctx
        .installed
        .peek()
        .iter()
        .flatten()
        .flatten()
        .any(|i| i.id.eq_ignore_ascii_case(&p.guid));
    let initial = if official || known {
        "admin-install-go"
    } else {
        "admin-install-cancel"
    };
    let warning = t("admin.install_third_party").replace("{repo}", &build.repository_name);
    let title = t("admin.install_title")
        .replace("{name}", &p.name)
        .replace("{v}", &build.version);
    let state = ctx
        .job
        .read()
        .as_ref()
        .filter(|j| j.guid == p.guid)
        .map(|j| j.state);
    let (work, line) = match state {
        Some(JobState::Running) => (Work::Running, "admin.install_running"),
        Some(JobState::Slow) => (Work::Running, "admin.install_slow"),
        Some(JobState::Done) => (Work::Done, "admin.install_done"),
        Some(JobState::Failed) => (Work::Idle, "admin.install_failed"),
        None => (Work::Idle, "admin.install_body"),
    };
    let failed = state == Some(JobState::Failed);
    let label = match (work, failed) {
        (Work::Running, _) => "admin.install_busy",
        (Work::Done, _) => "admin.installed",
        (Work::Idle, true) => "admin.install_again",
        (Work::Idle, false) => "admin.install",
    };
    let line = if state.is_none() && !official {
        warning
    } else {
        t(line).replace("{name}", &p.name)
    };
    let class = match state {
        None if !official => "lm-dialog-text lm-admin-warning",
        Some(JobState::Failed) => "lm-dialog-text lm-form-error",
        _ => "lm-dialog-text",
    };
    // Closing doesn't stop the server, so it isn't called Cancel by then.
    let leave = if work == Work::Idle {
        "reviews.cancel"
    } else {
        "dialog.close"
    };
    let go = {
        let (name, guid, repo) = (p.name.clone(), p.guid.clone(), build.repository_url.clone());
        move |_| ctx.install(name.clone(), guid.clone(), repo.clone())
    };
    rsx! {
        Dialog { scope: "admin-install".to_string(), title, initial: initial.to_string(),
            onclose: move |_| installing.set(None),
            p { class, role: if failed { "alert" } else { "status" }, "{line}" }
            if !build.changelog.trim().is_empty() {
                pre { class: "lm-dialog-text lm-admin-changelog", "{build.changelog.trim()}" }
            }
            div { class: "lm-form-actions",
                Button { id: "admin-install-go", group: "admin-install".to_string(), primary: true, work,
                    label: t(label).to_string(), onactivate: go }
                Button { id: "admin-install-cancel", group: "admin-install".to_string(),
                    label: t(leave).to_string(), onactivate: move |_| installing.set(None) }
            }
        }
    }
}

/// The Repositories view.
#[component]
pub(super) fn Repositories() -> Element {
    let conn = use_connection();
    let ctx = use_plugins();
    // None = loading, Some(None) = failed.
    let mut repos = use_signal(|| None::<Option<Vec<Repository>>>);
    use_hook(move || {
        spawn(async move {
            let r = match conn.server() {
                Some(s) => s.repositories().await.ok(),
                None => None,
            };
            repos.set(Some(r));
        });
    });
    let mut name = use_signal(String::new);
    let mut url = use_signal(String::new);
    let mut error = use_signal(|| None::<&'static str>);
    let mut removing = use_signal(|| None::<Repository>);
    let mut saving = use_signal(|| false);
    // Saves the whole list; on success the catalogue reloads.
    let save = Callback::new(move |list: Vec<Repository>| {
        saving.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            match server.save_repositories(list.clone()).await {
                Ok(()) => {
                    repos.set(Some(Some(list)));
                    error.set(None);
                    ctx.reload_catalog();
                }
                Err(_) => error.set(Some("admin.repo_save_failed")),
            }
            saving.set(false);
        });
    });

    let Some(loaded) = repos.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let Some(list) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    let add = {
        let list = list.clone();
        move || {
            let Some(addr) = check_repository_url(&url.peek()) else {
                error.set(Some("admin.repo_bad_url"));
                return;
            };
            if list.iter().any(|r| r.url.eq_ignore_ascii_case(&addr)) {
                error.set(Some("admin.repo_duplicate"));
                return;
            }
            let label = name.peek().trim().to_string();
            let label = if label.is_empty() {
                addr.clone()
            } else {
                label
            };
            let mut next = list.clone();
            next.push(Repository {
                name: label,
                url: addr,
                enabled: true,
            });
            name.set(String::new());
            url.set(String::new());
            save.call(next);
        }
    };
    let mut add2 = add.clone();
    let mut add = add;
    rsx! {
        p { class: "lm-hint lm-admin-intro", "{t(\"admin.repos_intro\")}" }
        if let Some(k) = error() { p { class: "lm-form-error", role: "alert", "{t(k)}" } }
        if list.is_empty() { p { class: "lm-hint", "{t(\"admin.repos_none\")}" } }
        div { class: "lm-admin-list", role: "list",
            for (i, r) in list.iter().enumerate() {
                {
                    let (toggle_list, r2) = (list.clone(), r.clone());
                    rsx! {
                        article { key: "{r.url}", class: "lm-admin-card lm-admin-repo", role: "listitem",
                            div { class: "lm-admin-card-head",
                                strong { "{r.name}" }
                                if is_official_repository(&r.url) {
                                    span { class: "lm-status-pill", "data-status": "available", "{t(\"admin.official\")}" }
                                } else {
                                    span { class: "lm-status-pill", "data-status": "pending", "{t(\"admin.third_party\")}" }
                                }
                            }
                            p { class: "lm-hint lm-admin-path", "{r.url}" }
                            div { class: "lm-form-actions",
                                ToggleChip { id: format!("admin-repo-on-{i}"), label: t("admin.repo_enabled").to_string(), on: r.enabled,
                                    onchange: move |on: bool| {
                                        if *saving.peek() { return; }
                                        let mut next = toggle_list.clone();
                                        if let Some(x) = next.get_mut(i) { x.enabled = on; }
                                        save.call(next);
                                    } }
                                Button { id: format!("admin-repo-remove-{i}"), label: t("admin.repo_remove").to_string(),
                                    aria_label: t("admin.repo_remove_named").replace("{name}", &r.name),
                                    onactivate: move |_| removing.set(Some(r2.clone())) }
                            }
                        }
                    }
                }
            }
        }
        section { class: "lm-admin-section lm-admin-repo-add",
            h2 { class: "lm-row-title", "{t(\"admin.repo_add\")}" }
            TextField { id: "admin-repo-name", label: t("admin.repo_name").to_string(), value: name(),
                oninput: move |v: String| name.set(v) }
            TextField { id: "admin-repo-url", label: t("admin.repo_url").to_string(), value: url(), kind: "url".to_string(),
                placeholder: "https://example.com/manifest.json".to_string(),
                oninput: move |v: String| { url.set(v); error.set(None); }, onsubmit: move |_| add2() }
            p { class: "lm-field-hint lm-admin-warning", "{t(\"admin.repo_warning\")}" }
            div { class: "lm-form-actions",
                Button { id: "admin-repo-add", primary: true, disabled: url().trim().is_empty() || saving(),
                    label: t("admin.repo_add_button").to_string(), onactivate: move |_| add() }
            }
        }
        if let Some(r) = removing() {
            {
                let next: Vec<Repository> = list.iter().filter(|x| x.url != r.url).cloned().collect();
                rsx! {
                    Dialog { scope: "admin-repo-remove".to_string(), title: t("admin.repo_remove_title").replace("{name}", &r.name),
                        initial: "admin-repo-remove-cancel".to_string(), onclose: move |_| removing.set(None),
                        p { class: "lm-dialog-text", "{t(\"admin.repo_remove_body\")}" }
                        div { class: "lm-form-actions",
                            Button { id: "admin-repo-remove-go", group: "admin-repo-remove".to_string(), danger: true,
                                label: t("admin.repo_remove").to_string(),
                                onactivate: move |_| { removing.set(None); save.call(next.clone()); } }
                            Button { id: "admin-repo-remove-cancel", group: "admin-repo-remove".to_string(),
                                label: t("reviews.cancel").to_string(), onactivate: move |_| removing.set(None) }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_fields() {
        let p = CatalogPackage {
            guid: "x".into(),
            name: "Bookshelf".into(),
            overview: "Manage your books".into(),
            description: String::new(),
            owner: "jellyfin".into(),
            category: "Books".into(),
            versions: vec![],
        };
        assert!(matches(&p, ""));
        assert!(matches(&p, "BOOKS"));
        assert!(matches(&p, "jelly"));
        assert!(!matches(&p, "subtitles"));
        assert_eq!(summary_of(&p), "Manage your books");
        let dot = CatalogPackage {
            overview: ".".into(),
            ..p
        };
        assert_eq!(summary_of(&dot), "");
    }
}
