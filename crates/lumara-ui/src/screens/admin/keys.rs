//! The API keys tab: keys that let scripts and other apps use the server as
//! an administrator. Lumara lists them by name with only the last four
//! characters, creates new ones (shown in full once, with Copy, and never
//! again from Lumara) and revokes them.
//!
//! The full key lives in memory only while the "here's your key" dialog is
//! open; it's never logged or stored (`ApiKey`'s Debug masks it).

use dioxus::prelude::*;
use lumara_core::admin::accounts::ApiKey;

use crate::components::{Button, ConfirmDialog, Dialog};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;
use crate::time::local_when;

/// Longest key name.
const MAX_NAME: usize = 64;

#[derive(Clone, PartialEq)]
enum Op {
    Create(String),
    Revoke(ApiKey),
}

/// The API keys tab.
#[component]
pub(super) fn Keys() -> Element {
    let conn = use_connection();
    let mut list = use_signal(|| None::<Result<Vec<ApiKey>, ()>>);
    let mut rev = use_signal(|| 0u32);
    let mut naming = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut created = use_signal(|| None::<ApiKey>);
    let mut copied = use_signal(|| None::<bool>);
    let mut revoking = use_signal(|| None::<ApiKey>);
    let mut message = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut op = use_signal(|| None::<Op>);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                list.set(Some(Err(())));
                return;
            };
            list.set(Some(admin.api_keys().await.map_err(|_| ())));
        });
    });
    use_effect(move || {
        let Some(next) = op() else { return };
        op.set(None);
        busy.set(true);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                return;
            };
            match next {
                Op::Create(app) => match admin.create_api_key(&app).await {
                    Ok(k) => {
                        naming.set(false);
                        copied.set(None);
                        created.set(Some(k));
                    }
                    Err(_) => message.set(Some(t("admin.change_failed").to_string())),
                },
                Op::Revoke(k) => {
                    let key = if admin.revoke_api_key(&k).await.is_ok() {
                        "admin.key_revoked"
                    } else {
                        "admin.change_failed"
                    };
                    message.set(Some(t(key).replace("{name}", &k.app)));
                    revoking.set(None);
                }
            }
            busy.set(false);
            rev += 1;
        });
    });

    let create_go = Callback::new(move |_: ()| {
        let n = name.peek().trim().to_string();
        if !n.is_empty() {
            op.set(Some(Op::Create(n)));
        }
    });
    let body = match list() {
        None => rsx! { crate::fault::screens::Loading { } },
        Some(Err(())) => {
            rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } }
        }
        Some(Ok(keys)) => rsx! {
            if keys.is_empty() { p { class: "lm-hint", "{t(\"admin.no_keys\")}" } }
            div { class: "lm-admin-list", role: "list",
                for (i, k) in keys.into_iter().enumerate() {
                    KeyCard { key: "{i}-{k.masked()}", index: i, busy: busy(), api_key: k,
                        onrevoke: move |k: ApiKey| revoking.set(Some(k)) }
                }
            }
        },
    };
    let name_empty = name().trim().is_empty();
    rsx! {
        div { class: "lm-admin-keys",
            p { class: "lm-hint", "{t(\"admin.keys_intro\")}" }
            div { class: "lm-form-actions",
                Button { id: "admin-key-new", primary: true, disabled: busy(), label: t("admin.key_new").to_string(),
                    onactivate: move |_| { name.set(String::new()); naming.set(true); } }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            {body}
            if naming() {
                Dialog { scope: "admin-key-name".to_string(), title: t("admin.key_new").to_string(),
                    initial: "admin-key-name-field".to_string(), onclose: move |_| naming.set(false),
                    p { class: "lm-dialog-text", "{t(\"admin.key_name_body\")}" }
                    TextField { id: "admin-key-name-field", group: Some("admin-key-name".to_string()),
                        label: t("admin.key_name").to_string(), value: name(), maxlength: Some(MAX_NAME as u32),
                        oninput: move |v: String| name.set(v), onsubmit: move |_| create_go.call(()) }
                    div { class: "lm-form-actions",
                        Button { id: "admin-key-name-go", group: "admin-key-name".to_string(), primary: true,
                            disabled: busy() || name_empty, label: t("admin.key_create").to_string(),
                            onactivate: move |_| create_go.call(()) }
                        Button { id: "admin-key-name-cancel", group: "admin-key-name".to_string(),
                            label: t("reviews.cancel").to_string(), onactivate: move |_| naming.set(false) }
                    }
                }
            }
            if let Some(k) = created() {
                Dialog { scope: "admin-key-show".to_string(), title: t("admin.key_created_title").replace("{name}", &k.app),
                    initial: "admin-key-copy".to_string(), onclose: move |_| created.set(None),
                    p { class: "lm-dialog-text", "{t(\"admin.key_created_body\")}" }
                    // Shown as selectable text, so it can be copied by hand
                    // when the browser refuses the Copy button.
                    p { class: "lm-admin-secret", "{k.secret()}" }
                    if let Some(ok) = copied() {
                        p { class: "lm-hint", role: "status",
                            if ok { {t("admin.key_copied")} } else { {t("admin.key_copy_failed")} }
                        }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "admin-key-copy", group: "admin-key-show".to_string(), primary: true,
                            label: t("admin.key_copy").to_string(),
                            onactivate: move |_| {
                                let ok = created.peek().as_ref().is_some_and(|k| lumara_platform::clipboard::copy_text(k.secret()));
                                copied.set(Some(ok));
                            } }
                        Button { id: "admin-key-done", group: "admin-key-show".to_string(),
                            label: t("admin.done").to_string(), onactivate: move |_| created.set(None) }
                    }
                }
            }
            if let Some(k) = revoking() {
                ConfirmDialog { scope: "admin-key-revoke".to_string(),
                    title: t("admin.key_revoke_title").replace("{name}", &k.app),
                    body: t("admin.key_revoke_body").to_string(),
                    action: t("admin.key_revoke").to_string(), danger: true, busy: busy(),
                    onconfirm: move |_| op.set(Some(Op::Revoke(k.clone()))),
                    onclose: move |_| revoking.set(None) }
            }
        }
    }
}

/// One key: its name, last four characters, when it was made and last used.
#[component]
fn KeyCard(api_key: ApiKey, index: usize, busy: bool, onrevoke: EventHandler<ApiKey>) -> Element {
    let created = api_key.created.as_deref().map(local_when);
    let used = api_key.last_active.as_deref().map(local_when);
    let k = api_key.clone();
    let name = if api_key.app.is_empty() {
        t("admin.key_unnamed").to_string()
    } else {
        api_key.app.clone()
    };
    rsx! {
        article { class: "lm-admin-card", role: "listitem",
            div { class: "lm-admin-card-head",
                h3 { class: "lm-admin-title", "{name}" }
                span { class: "lm-hint lm-admin-key-tail", "{api_key.masked()}" }
            }
            p { class: "lm-admin-status",
                if let Some(c) = created { span { {t("admin.key_created_on").replace("{when}", &c)} } }
                span {
                    match used {
                        Some(u) => t("admin.key_used_on").replace("{when}", &u),
                        None => t("admin.key_never_used").to_string(),
                    }
                }
            }
            div { class: "lm-form-actions",
                Button { id: "admin-key-revoke-{index}", danger: true, disabled: busy, label: t("admin.key_revoke").to_string(),
                    aria_label: t("admin.key_revoke_title").replace("{name}", &name),
                    onactivate: move |_| onrevoke.call(k.clone()) }
            }
        }
    }
}
