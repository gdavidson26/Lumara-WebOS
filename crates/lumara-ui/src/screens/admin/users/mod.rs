//! The Users tab: every account on the server, adding one, and the editor
//! for one account (`editor.rs`, with its permission sections in
//! `policy.rs`).
//!
//! The list shows each person's picture (or initial), name, what's special
//! about the account (administrator, disabled, hidden from the sign-in
//! screen, you) and when they last used the server. A new account opens in
//! the editor straight away so the admin can choose what it may use.

mod editor;
mod policy;

use dioxus::prelude::*;
use lumara_core::admin::accounts::{MAX_USER_NAME, UserSummary, valid_user_name};

use crate::components::{Button, Dialog};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;
use crate::time::local_when;
use editor::UserEditor;

/// The Users tab.
#[component]
pub(super) fn Users() -> Element {
    let conn = use_connection();
    let mut list = use_signal(|| None::<Result<Vec<UserSummary>, ()>>);
    let mut rev = use_signal(|| 0u32);
    let mut editing = use_signal(|| None::<UserSummary>);
    let mut adding = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut create = use_signal(|| None::<(String, String)>);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                list.set(Some(Err(())));
                return;
            };
            list.set(Some(admin.users().await.map_err(|_| ())));
        });
    });
    // Creating runs here, not in the dialog, so it finishes after the
    // dialog closes (CLAUDE.md §15i).
    use_effect(move || {
        let Some((n, pw)) = create() else { return };
        create.set(None);
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                return;
            };
            match admin.create_user(&n, &pw).await {
                Ok(u) => {
                    adding.set(false);
                    message.set(Some(t("admin.user_created").replace("{name}", &u.name)));
                    if let Ok(all) = admin.users().await {
                        list.set(Some(Ok(all)));
                    }
                    editing.set(Some(u));
                }
                Err(_) => message.set(Some(t("admin.user_create_failed").to_string())),
            }
            busy.set(false);
        });
    });

    let users = match list() {
        Some(Ok(u)) => u,
        Some(Err(())) => {
            return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
        }
        None => {
            return rsx! { crate::fault::screens::Loading { } };
        }
    };
    if let Some(u) = editing() {
        return rsx! {
            for key in [u.id.clone()] {
                UserEditor { key: "{key}", user: u.clone(), users: users.clone(),
                    onback: move |_| { editing.set(None); rev += 1; },
                    ondone: move |m: String| { message.set(Some(m)); editing.set(None); rev += 1; } }
            }
        };
    }
    let me = conn
        .active
        .read()
        .as_ref()
        .map(|a| a.user_id.clone())
        .unwrap_or_default();
    let typed = name().trim().to_string();
    let taken = users.iter().any(|u| u.name.eq_ignore_ascii_case(&typed));
    let can_create = valid_user_name(&typed) && !taken && !busy();
    let submit = Callback::new(move |_: ()| {
        let n = name.peek().trim().to_string();
        if valid_user_name(&n) {
            create.set(Some((n, password.peek().clone())));
        }
    });
    let server = conn.server();
    rsx! {
        div { class: "lm-admin-users",
            div { class: "lm-form-actions",
                Button { id: "admin-user-add", primary: true, label: t("admin.user_add").to_string(),
                    onactivate: move |_| { name.set(String::new()); password.set(String::new()); adding.set(true); } }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            div { class: "lm-admin-list", role: "list",
                for u in users.iter().cloned() {
                    {
                        let img = server.as_ref().and_then(|s| s.user_image_url(&u.as_public(), 96));
                        let initial = u.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                        let when = u.last_active.as_deref().map(local_when);
                        let open = u.clone();
                        let is_me = u.id == me;
                        rsx! {
                            article { key: "{u.id}", class: "lm-admin-card lm-admin-user", role: "listitem",
                                match img {
                                    Some(src) => rsx! { img { class: "lm-user-avatar lm-admin-user-avatar", src: "{src}", alt: "" } },
                                    None => rsx! { span { class: "lm-user-avatar lm-admin-user-avatar lm-user-initial", "aria-hidden": "true", "{initial}" } },
                                }
                                div { class: "lm-admin-user-body",
                                    div { class: "lm-admin-card-head",
                                        h3 { class: "lm-admin-title", "{u.name}" }
                                        if is_me { span { class: "lm-status-pill", "data-status": "current", "{t(\"admin.user_you\")}" } }
                                        if u.is_admin { span { class: "lm-status-pill", "{t(\"admin.user_admin\")}" } }
                                        if u.is_disabled { span { class: "lm-status-pill", "data-status": "warning", "{t(\"admin.user_disabled_short\")}" } }
                                        if u.is_hidden { span { class: "lm-status-pill", "{t(\"admin.user_hidden_short\")}" } }
                                    }
                                    p { class: "lm-admin-status",
                                        span {
                                            match when {
                                                Some(w) => t("admin.user_last_seen").replace("{when}", &w),
                                                None => t("admin.user_never_seen").to_string(),
                                            }
                                        }
                                    }
                                }
                                Button { id: "admin-user-edit-{u.id}", label: t("admin.user_edit").to_string(),
                                    aria_label: t("admin.user_edit_named").replace("{name}", &u.name),
                                    onactivate: move |_| editing.set(Some(open.clone())) }
                            }
                        }
                    }
                }
            }
            if adding() {
                Dialog { scope: "admin-user-new".to_string(), title: t("admin.user_add").to_string(),
                    initial: "admin-user-new-name".to_string(), onclose: move |_| adding.set(false),
                    TextField { id: "admin-user-new-name", group: Some("admin-user-new".to_string()), label: t("admin.user_name").to_string(),
                        value: name(), maxlength: Some(MAX_USER_NAME as u32),
                        oninput: move |v: String| name.set(v), onsubmit: move |_| submit.call(()) }
                    if taken { p { class: "lm-form-error", role: "alert", "{t(\"admin.user_name_taken\")}" } }
                    else if !typed.is_empty() && !valid_user_name(&typed) {
                        p { class: "lm-form-error", role: "alert", "{t(\"admin.user_name_invalid\")}" }
                    }
                    TextField { id: "admin-user-new-password", group: Some("admin-user-new".to_string()),
                        label: t("admin.user_password_optional").to_string(), value: password(),
                        kind: "password".to_string(), autocomplete: "new-password".to_string(), maxlength: Some(256),
                        oninput: move |v: String| password.set(v), onsubmit: move |_| submit.call(()) }
                    div { class: "lm-form-actions",
                        Button { id: "admin-user-new-go", group: "admin-user-new".to_string(), primary: true,
                            disabled: !can_create, label: t("admin.user_create").to_string(), onactivate: move |_| submit.call(()) }
                        Button { id: "admin-user-new-cancel", group: "admin-user-new".to_string(),
                            label: t("reviews.cancel").to_string(), onactivate: move |_| adding.set(false) }
                    }
                }
            }
        }
    }
}
