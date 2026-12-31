//! The services the plugin links to: what each is for, whether it's linked,
//! and a small form to link, test or unlink it.

use dioxus::prelude::*;
use lumara_core::admin::companion::{Integration, IntegrationEdit, valid_address};

use crate::components::{Button, ConfirmDialog, Dialog, Work};
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::requests::gateway;
use crate::session::use_connection;

/// A service this version knows: the plugin's id for it, its name, and an
/// example address with its usual port.
struct Known {
    kind: &'static str,
    name: &'static str,
    example: &'static str,
}

const fn known(kind: &'static str, name: &'static str, example: &'static str) -> Known {
    Known {
        kind,
        name,
        example,
    }
}

/// The services by what they're for.
const GROUPS: [(&str, &[Known]); 4] = [
    (
        "companion.group_requests",
        &[
            known("Seerr", "Seerr", "http://seerr:5055"),
            known("Radarr", "Radarr", "http://radarr:7878"),
            known("Sonarr", "Sonarr", "http://sonarr:8989"),
            known("Lidarr", "Lidarr", "http://lidarr:8686"),
            known("Shoko", "Shoko", "http://shoko:8111"),
        ],
    ),
    (
        "companion.group_watching",
        &[known("Jellystat", "Jellystat", "http://jellystat:3000")],
    ),
    (
        "companion.group_ratings",
        &[
            known("MdbList", "MDBList", ""),
            known("Tmdb", "TMDB", ""),
            known("Omdb", "OMDb", ""),
        ],
    ),
    (
        "companion.group_downloads",
        &[
            known("QBittorrent", "qBittorrent", "http://qbittorrent:8080"),
            known("Sabnzbd", "SABnzbd", "http://sabnzbd:8080"),
            known("Bazarr", "Bazarr", "http://bazarr:6767"),
            known("Prowlarr", "Prowlarr", "http://prowlarr:9696"),
        ],
    ),
];

/// Services whose title pages link to the app itself.
const LINKABLE: [&str; 3] = ["Radarr", "Sonarr", "Bazarr"];

/// What a service is for, or nothing for one this version doesn't know.
fn use_text(kind: &str) -> String {
    let key = format!("companion.use.{}", kind.to_ascii_lowercase());
    if crate::i18n::has(&key) {
        t(&key).to_string()
    } else {
        String::new()
    }
}

/// The services part.
#[component]
pub(super) fn Services() -> Element {
    let conn = use_connection();
    let requests = crate::requests::use_requests();
    let mut list = use_signal(|| None::<Option<Vec<Integration>>>);
    let mut rev = use_signal(|| 0u32);
    let mut open = use_signal(|| None::<String>);
    let mut unlink = use_signal(|| None::<String>);
    let mut unlinking = use_signal(|| false);
    let mut failed = use_signal(|| false);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let read = gateway(&server).integrations().await.ok();
            // Keep what's shown if a later refresh fails.
            if read.is_some() || list.peek().is_none() {
                list.set(Some(read));
            }
        });
    });
    let changed = Callback::new(move |_: ()| {
        rev += 1;
        // Discover, the calendar and downloads come and go with these.
        requests.reload(conn.server());
    });
    let Some(loaded) = list() else {
        return rsx! { crate::fault::screens::Loading {} };
    };
    let Some(all) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    let name_of = |kind: &str| {
        GROUPS
            .iter()
            .flat_map(|(_, l)| l.iter())
            .find(|k| k.kind == kind)
            .map_or(kind.to_string(), |k| k.name.to_string())
    };
    let find = |kind: &str| all.iter().find(|i| i.kind == kind).cloned();
    // A newer plugin may know services this version doesn't.
    let others: Vec<Integration> = all
        .iter()
        .filter(|i| {
            !GROUPS
                .iter()
                .any(|(_, l)| l.iter().any(|k| k.kind == i.kind))
        })
        .cloned()
        .collect();
    let mut groups: Vec<(&str, Vec<Integration>)> = GROUPS
        .iter()
        .map(|(title, l)| (*title, l.iter().filter_map(|k| find(k.kind)).collect()))
        .collect();
    groups.push(("companion.group_other", others));
    rsx! {
        div { class: "lm-admin-form lm-services",
            h2 { class: "lm-row-title", "{t(\"companion.services\")}" }
            p { class: "lm-setting-help", "{t(\"companion.services_intro\")}" }
            if failed() { p { class: "lm-form-error", role: "alert", "{t(\"admin.change_failed\")}" } }
            for (title, services) in groups {
                if !services.is_empty() {
                    section { key: "{title}", class: "lm-admin-user-section",
                        h3 { class: "lm-services-title", "{t(title)}" }
                        for s in services {
                            {
                                let (kind, name, linked) = (s.kind.clone(), name_of(&s.kind), s.linked());
                                let state = if linked { t("companion.linked") } else { t("companion.not_linked") };
                                rsx! {
                                    Focusable { key: "{kind}", id: format!("companion-svc-{kind}"), group: "companion-services-list".to_string(),
                                        class: "lm-service", label: format!("{name}, {state}. {}", use_text(&kind)),
                                        onactivate: move |_| { failed.set(false); open.set(Some(kind.clone())); },
                                        span { class: "lm-service-text",
                                            strong { "{name}" }
                                            span { class: "lm-setting-help", "{use_text(&s.kind)}" }
                                        }
                                        span { class: "lm-service-state", "data-linked": if linked { "true" } else { "false" },
                                            if linked { IconView { icon: Icon::Check } }
                                            "{state}"
                                        }
                                        IconView { icon: Icon::ChevronRight }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(s) = open().and_then(|k| find(&k)) {
            ServiceDialog { key: "{s.kind}", service: s.clone(), name: name_of(&s.kind),
                onchanged: changed,
                onunlink: move |_| { let kind = open.peek().clone(); open.set(None); unlink.set(kind); },
                onclose: move |_| open.set(None) }
        }
        if let Some(kind) = unlink() {
            ConfirmDialog { scope: "companion-unlink".to_string(), danger: true, ready: true, busy: unlinking(),
                title: t("companion.unlink_title").replace("{name}", &name_of(&kind)),
                body: t("companion.unlink_body").to_string(), action: t("companion.unlink").to_string(),
                onconfirm: move |_| {
                    let kind = kind.clone();
                    unlinking.set(true);
                    spawn(async move {
                        let done = match conn.server() {
                            Some(server) => gateway(&server).remove_integration(&kind).await.is_ok(),
                            None => false,
                        };
                        failed.set(!done);
                        unlinking.set(false);
                        unlink.set(None);
                        changed.call(());
                    });
                },
                onclose: move |_| unlink.set(None) }
        }
    }
}

/// Link, change, test or unlink one service. Saving tests it straight away:
/// a wrong key is no use saved.
#[component]
fn ServiceDialog(
    service: Integration,
    name: String,
    onchanged: Callback<()>,
    onunlink: EventHandler<()>,
    onclose: EventHandler<()>,
) -> Element {
    const SCOPE: &str = "companion-service";
    let conn = use_connection();
    let s = service;
    let mut url = use_signal(String::new);
    let mut user = use_signal(String::new);
    let mut key = use_signal(String::new);
    let was_link = s.link_url.clone();
    let mut link = use_signal(|| was_link.clone());
    let mut work = use_signal(|| Work::Idle);
    let mut result = use_signal(|| None::<(String, bool)>);
    let typed =
        |text: &Signal<String>| Some(text.read().trim().to_string()).filter(|v| !v.is_empty());
    let edit = IntegrationEdit {
        url: typed(&url),
        api_key: typed(&key),
        username: typed(&user),
        link_url: Some(link().trim().to_string()).filter(|l| *l != s.link_url),
    };
    let bad_address = edit.url.as_deref().is_some_and(|u| !valid_address(u))
        || edit
            .link_url
            .as_deref()
            .is_some_and(|u| !u.is_empty() && !valid_address(u));
    let ready = !bad_address && edit.completes(&s);
    let kind = s.kind.clone();
    let mut go = {
        let (kind, name) = (kind.clone(), name.clone());
        let edit = edit.clone();
        move || {
            if !ready || *work.peek() == Work::Running {
                return;
            }
            let (kind, name, edit) = (kind.clone(), name.clone(), edit.clone());
            work.set(Work::Running);
            result.set(None);
            spawn(async move {
                let Some(server) = conn.server() else { return };
                let gateway = gateway(&server);
                let saved = edit.is_empty() || gateway.save_integration(&kind, &edit).await.is_ok();
                let said = if saved {
                    url.set(String::new());
                    user.set(String::new());
                    key.set(String::new());
                    match gateway.test_integration(&kind).await {
                        Ok(r) if r.ok => (t("companion.works").replace("{name}", &name), true),
                        Ok(r) if !r.message.is_empty() => (r.message, false),
                        _ => (t("companion.no_answer").replace("{name}", &name), false),
                    }
                } else {
                    (t("plugin.save_failed").to_string(), false)
                };
                result.set(Some(said));
                work.set(Work::Idle);
                onchanged.call(());
            });
        }
    };
    let mut submit = go.clone();
    let submit = Callback::new(move |_: ()| submit());
    let example = GROUPS
        .iter()
        .flat_map(|(_, l)| l.iter())
        .find(|k| k.kind == kind)
        .map_or("http://", |k| k.example)
        .to_string();
    let saved_hint = |is_set: bool, else_hint: String| {
        if is_set {
            t("plugin.secret_set").to_string()
        } else {
            else_hint
        }
    };
    let group = Some(SCOPE.to_string());
    let action = if edit.is_empty() && s.linked() {
        "companion.test"
    } else if s.linked() {
        "companion.save_test"
    } else {
        "companion.link"
    };
    let first = if s.linked() {
        "companion-svc-go"
    } else if s.needs_url {
        "companion-svc-url"
    } else {
        "companion-svc-key"
    };
    let key_label = if s.needs_username {
        "companion.password"
    } else {
        "companion.api_key"
    };
    rsx! {
        Dialog { scope: SCOPE.to_string(), title: name.clone(), initial: first.to_string(), onclose: move |_| onclose.call(()),
            p { class: "lm-dialog-text", "{use_text(&kind)}" }
            if s.needs_url {
                TextField { id: "companion-svc-url", group: group.clone(), label: t("companion.address").to_string(), kind: "url".to_string(), value: url(),
                    placeholder: saved_hint(s.url_configured, example), oninput: move |v: String| { result.set(None); url.set(v); }, onsubmit: submit }
            }
            if s.needs_username {
                TextField { id: "companion-svc-user", group: group.clone(), label: t("companion.user_name").to_string(), value: user(),
                    placeholder: saved_hint(s.username_configured, String::new()), oninput: move |v: String| { result.set(None); user.set(v); }, onsubmit: submit }
            }
            TextField { id: "companion-svc-key", group: group.clone(), label: t(key_label).to_string(), kind: "password".to_string(),
                autocomplete: "new-password".to_string(), value: key(), placeholder: saved_hint(s.api_key_configured, String::new()),
                oninput: move |v: String| { result.set(None); key.set(v); }, onsubmit: submit }
            if LINKABLE.contains(&kind.as_str()) {
                TextField { id: "companion-svc-link", group: group.clone(), label: t("companion.link_address").to_string(), kind: "url".to_string(), value: link(),
                    placeholder: t("companion.optional").to_string(), oninput: move |v: String| { result.set(None); link.set(v); }, onsubmit: submit }
            }
            p { class: "lm-setting-help", "{t(\"companion.key_safe\")}" }
            if bad_address { p { class: "lm-form-error", role: "alert", "{t(\"companion.bad_address\")}" } }
            if let Some((text, ok)) = result() {
                p { class: if ok { "lm-service-result" } else { "lm-form-error" }, role: if ok { "status" } else { "alert" },
                    if ok { IconView { icon: Icon::Check } }
                    "{text}"
                }
            }
            div { class: "lm-form-actions",
                Button { id: "companion-svc-go", group: group.clone(), primary: true, disabled: !ready, work: work(), label: t(action).to_string(), onactivate: move |_| go() }
                Button { id: "companion-svc-done", group: group.clone(), label: t("companion.done").to_string(), onactivate: move |_| onclose.call(()) }
                if s.api_key_configured || s.url_configured {
                    Button { id: "companion-svc-unlink", group: group.clone(), danger: true, label: t("companion.unlink").to_string(), onactivate: move |_| onunlink.call(()) }
                }
            }
        }
    }
}
