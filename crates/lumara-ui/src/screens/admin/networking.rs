//! The Networking tab: the address and ports the server answers on, HTTPS,
//! remote access and its address filter, trusted proxies, and which
//! networks count as home.
//!
//! This is the one area where a single wrong value can cut everyone off,
//! this browser included, so it was built last and is careful:
//! - settings the server can't run with (`NetworkProblem`: a port out of
//!   range, HTTPS without a certificate, a malformed address) keep Save off,
//!   with the reason in the save bar;
//! - changes that may cut people off (`NetworkRisk`) are listed in a
//!   confirmation before saving;
//! - nothing changes until the server restarts, so after saving the
//!   restart banner appears and the admin picks the moment.
//!
//! The certificate password is never shown: the form says whether one is
//! saved and can replace it.

use dioxus::prelude::*;
use lumara_core::admin::config::{
    NetworkConfig, NetworkProblem, NetworkRisk, check_network, normalize_base_url,
};

use super::{use_admin, use_unsaved};
use crate::components::{Button, Dialog};
use crate::controls::{
    ChoiceField, ChoiceOption, NumberField, SaveBar, SwitchRow, TagListField, draft_editor,
};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;

/// What a problem says in the save bar.
fn problem_text(p: &NetworkProblem) -> String {
    match p {
        NetworkProblem::BadPort(which) => {
            t("admin.net_bad_port").replace("{port}", t(&format!("admin.net_port_{which}")))
        }
        NetworkProblem::SamePorts => t("admin.net_same_ports").to_string(),
        NetworkProblem::NoCertificate => t("admin.net_no_certificate").to_string(),
        NetworkProblem::BadBaseUrl => t("admin.net_bad_base_url").to_string(),
        NetworkProblem::BadEntry(e) => t("admin.net_bad_entry").replace("{entry}", e),
    }
}

/// What a risk says in the confirmation.
fn risk_text(r: NetworkRisk) -> &'static str {
    match r {
        NetworkRisk::BaseUrl => t("admin.net_risk_base_url"),
        NetworkRisk::HttpPort => t("admin.net_risk_http_port"),
        NetworkRisk::HttpsPort => t("admin.net_risk_https_port"),
        NetworkRisk::HttpsOff => t("admin.net_risk_https_off"),
        NetworkRisk::RemoteOff => t("admin.net_risk_remote_off"),
        NetworkRisk::IpFilter => t("admin.net_risk_ip_filter"),
        NetworkRisk::HomeNetworks => t("admin.net_risk_home"),
        NetworkRisk::ListenAddresses => t("admin.net_risk_listen"),
        NetworkRisk::IpVersion => t("admin.net_risk_ip_version"),
    }
}

/// The Networking tab.
#[component]
pub(super) fn Networking() -> Element {
    let conn = use_connection();
    let ctx = use_admin();
    let mut waiting = ctx.settings_waiting;
    let mut original = use_signal(|| None::<NetworkConfig>);
    let mut draft = use_signal(|| None::<NetworkConfig>);
    let mut failed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut confirm = use_signal(|| None::<Vec<NetworkRisk>>);
    let mut save = use_signal(|| None::<NetworkConfig>);
    let mut new_password = use_signal(String::new);
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                failed.set(true);
                return;
            };
            match c.network_config().await {
                Ok(n) => {
                    original.set(Some(n.clone()));
                    draft.set(Some(n));
                }
                Err(_) => failed.set(true),
            }
        });
    });
    use_effect(move || {
        let Some(next) = save() else { return };
        save.set(None);
        busy.set(true);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                return;
            };
            match c.save_network_config(&next).await {
                Ok(()) => {
                    original.set(Some(next.clone()));
                    draft.set(Some(next));
                    new_password.set(String::new());
                    waiting.set(true);
                    message.set(Some(t("admin.net_saved").to_string()));
                }
                Err(_) => message.set(Some(t("admin.change_failed").to_string())),
            }
            busy.set(false);
        });
    });
    let dirty = draft() != original();
    use_unsaved(dirty);
    if failed() {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    }
    let (Some(n), Some(old)) = (draft(), original()) else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let via_https = conn
        .active
        .read()
        .as_ref()
        .is_some_and(|a| a.server_url.starts_with("https:"));
    let mut checked = n.clone();
    checked.base_url = normalize_base_url(&checked.base_url);
    let (problems, risks) = check_network(&old, &checked, via_https);
    let edit = draft_editor(draft);
    macro_rules! switch {
        ($id:literal, $label:literal, $help:expr, $field:ident) => {
            rsx! {
                SwitchRow { id: $id, label: t($label).to_string(), on: n.$field, help: $help,
                    onchange: move |v: bool| edit.call(Box::new(move |d| d.$field = v)) }
            }
        };
    }
    macro_rules! port {
        ($id:literal, $label:literal, $help:expr, $field:ident) => {
            rsx! {
                NumberField { id: $id, label: t($label).to_string(), value: n.$field as f64, min: 1.0, max: 65535.0, help: $help,
                    onchange: move |v: f64| edit.call(Box::new(move |d| d.$field = v as u32)) }
            }
        };
    }
    macro_rules! list {
        ($id:literal, $label:literal, $help:literal, $field:ident) => {
            rsx! {
                TagListField { id: $id, label: t($label).to_string(), tags: n.$field.clone(), help: t($help).to_string(),
                    add_label: t("admin.net_add_entry").to_string(),
                    onchange: move |v: Vec<String>| edit.call(Box::new(move |d| d.$field = v)) }
            }
        };
    }
    let none: Option<String> = None;
    let filter_modes = vec![
        ChoiceOption::new("allow", t("admin.net_filter_allow")),
        ChoiceOption::new("block", t("admin.net_filter_block")),
    ];
    let filter_mode = if n.is_remote_ip_filter_blacklist {
        "block"
    } else {
        "allow"
    };
    let blocked = !problems.is_empty();
    let note = problems.first().map(problem_text);
    let to_save = checked.clone();
    let start_save = move |_| {
        if risks.is_empty() {
            save.set(Some(to_save.clone()));
        } else {
            confirm.set(Some(risks.clone()));
        }
    };

    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            div { class: "lm-notice", role: "note",
                span { class: "lm-notice-text", "{t(\"admin.net_intro\")}" }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.net_address\")}" }
                div { class: "lm-setting lm-setting-static",
                    TextField { id: "net-base-url", label: t("admin.net_base_url").to_string(), value: n.base_url.clone(), maxlength: Some(100),
                        oninput: move |v: String| edit.call(Box::new(move |d| d.base_url = v)) }
                    div { class: "lm-setting-help", "{t(\"admin.net_base_url_help\")}" }
                }
                {port!("net-http", "admin.net_http_port", none.clone(), internal_http_port)}
                {port!("net-public-http", "admin.net_public_http_port", Some(t("admin.net_public_port_help").to_string()), public_http_port)}
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.net_https\")}" }
                {switch!("net-https", "admin.net_https_on", Some(t("admin.net_https_on_help").to_string()), enable_https)}
                {port!("net-https-port", "admin.net_https_port", none.clone(), internal_https_port)}
                {port!("net-public-https", "admin.net_public_https_port", none.clone(), public_https_port)}
                div { class: "lm-setting lm-setting-static",
                    TextField { id: "net-cert", label: t("admin.net_certificate").to_string(), value: n.certificate_path.clone(), maxlength: Some(1024),
                        oninput: move |v: String| edit.call(Box::new(move |d| d.certificate_path = v)) }
                    div { class: "lm-setting-help", "{t(\"admin.net_certificate_help\")}" }
                }
                div { class: "lm-setting lm-setting-static",
                    div { class: "lm-setting-line",
                        span { class: "lm-setting-label", "{t(\"admin.net_cert_password\")}" }
                        span { class: "lm-setting-value",
                            {t(if n.has_certificate_password() { "admin.net_cert_password_set" } else { "admin.net_cert_password_none" })}
                        }
                    }
                    div { class: "lm-admin-inline-form",
                        TextField { id: "net-cert-pw", label: t("admin.net_cert_password_new").to_string(), value: new_password(),
                            kind: "password".to_string(), autocomplete: "new-password".to_string(), maxlength: Some(256),
                            oninput: move |v: String| new_password.set(v) }
                        Button { id: "net-cert-pw-set", disabled: new_password().is_empty(), label: t("admin.net_cert_password_use").to_string(),
                            onactivate: move |_| { let pw = new_password.peek().clone(); edit.call(Box::new(move |d| d.set_certificate_password(&pw))); } }
                        if n.has_certificate_password() {
                            Button { id: "net-cert-pw-clear", label: t("admin.net_cert_password_clear").to_string(),
                                onactivate: move |_| edit.call(Box::new(|d| d.set_certificate_password(""))) }
                        }
                    }
                }
                {switch!("net-require-https", "admin.net_require_https", Some(t("admin.net_require_https_help").to_string()), require_https)}
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.net_remote\")}" }
                {switch!("net-remote", "admin.net_remote_on", Some(t("admin.net_remote_on_help").to_string()), enable_remote_access)}
                {switch!("net-upnp", "admin.net_upnp", Some(t("admin.net_upnp_help").to_string()), enable_upnp)}
                {list!("net-filter", "admin.net_filter", "admin.net_filter_help", remote_ip_filter)}
                if !n.remote_ip_filter.is_empty() {
                    ChoiceField { id: "net-filter-mode", label: t("admin.net_filter_mode").to_string(), options: filter_modes,
                        value: filter_mode.to_string(),
                        onchange: move |v: String| edit.call(Box::new(move |d| d.is_remote_ip_filter_blacklist = v == "block")) }
                }
                {list!("net-proxies", "admin.net_proxies", "admin.net_proxies_help", known_proxies)}
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.net_home\")}" }
                {list!("net-subnets", "admin.net_subnets", "admin.net_subnets_help", local_network_subnets)}
                {list!("net-listen", "admin.net_listen", "admin.net_listen_help", local_network_addresses)}
                {switch!("net-ipv4", "admin.net_ipv4", none.clone(), enable_ipv4)}
                {switch!("net-ipv6", "admin.net_ipv6", none.clone(), enable_ipv6)}
                {switch!("net-discovery", "admin.net_discovery", Some(t("admin.net_discovery_help").to_string()), auto_discovery)}
            }
            if dirty {
                SaveBar { id: "net", busy: busy(), blocked, note, onsave: start_save,
                    ondiscard: move |_| { new_password.set(String::new()); draft.set(original.peek().clone()); } }
            }
            if let Some(list) = confirm() {
                Dialog { scope: "net-confirm".to_string(), title: t("admin.net_confirm_title").to_string(),
                    initial: "net-confirm-cancel".to_string(), onclose: move |_| confirm.set(None),
                    p { class: "lm-dialog-text", "{t(\"admin.net_confirm_body\")}" }
                    ul { class: "lm-dialog-list",
                        for r in list.iter().copied() { li { key: "{r:?}", "{risk_text(r)}" } }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "net-confirm-go", group: "net-confirm".to_string(), danger: true, label: t("admin.save_changes").to_string(),
                            onactivate: move |_| { confirm.set(None); save.set(Some(checked.clone())); } }
                        Button { id: "net-confirm-cancel", group: "net-confirm".to_string(), label: t("reviews.cancel").to_string(),
                            onactivate: move |_| confirm.set(None) }
                    }
                }
            }
        }
    }
}
