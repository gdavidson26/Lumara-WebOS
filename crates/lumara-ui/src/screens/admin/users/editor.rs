//! Editing one user: name, password, every permission (`policy.rs`) and
//! deleting the account.
//!
//! The permissions are a draft of the whole policy; "Save changes" sends it
//! in one request and "Discard" puts the saved one back. Leaving with unsaved
//! changes asks first. Name and password save on their own, straight away,
//! because they're separate requests on the server too.
//!
//! The switches and Delete that could lock people out follow
//! `lumara_core::admin::accounts::check_change`: you can't take admin away
//! from yourself, disable or delete yourself, or remove the last working
//! administrator.

use dioxus::prelude::*;
use lumara_core::admin::accounts::{
    AccountPolicy, LibraryRef, RatingLevel, Refusal, RiskyChange, UserSummary, check_change,
    valid_user_name,
};

use super::policy::{Guards, PolicyForm, refusal_text};
use crate::components::{Button, ConfirmDialog};
use crate::controls::SaveBar;
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;

#[derive(Clone, PartialEq)]
enum Op {
    Save(AccountPolicy),
    Rename(String),
    Password(Option<String>),
    Delete,
}

/// The editor for `user`. `users` is the current list (for the lock-out
/// rules and duplicate names). `onback` returns to the list; `ondone` does
/// too, with a message (after deleting).
#[component]
pub(super) fn UserEditor(
    user: UserSummary,
    users: Vec<UserSummary>,
    onback: EventHandler<()>,
    ondone: EventHandler<String>,
) -> Element {
    let conn = use_connection();
    let mut original = use_signal(|| None::<AccountPolicy>);
    let mut draft = use_signal(|| None::<AccountPolicy>);
    let mut libraries = use_signal(Vec::<LibraryRef>::new);
    let mut levels = use_signal(Vec::<RatingLevel>::new);
    let mut failed = use_signal(|| false);
    let mut shown_name = use_signal(|| user.name.clone());
    let mut name = use_signal(|| user.name.clone());
    let mut password = use_signal(String::new);
    let mut message = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut op = use_signal(|| None::<Op>);
    let mut confirm_delete = use_signal(|| false);
    let mut confirm_nopw = use_signal(|| false);
    let mut confirm_leave = use_signal(|| false);
    let user_id = user.id.clone();
    let load_id = user_id.clone();
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                failed.set(true);
                return;
            };
            match admin.user_policy(&load_id).await {
                Ok(p) => {
                    original.set(Some(p.clone()));
                    draft.set(Some(p));
                }
                Err(_) => failed.set(true),
            }
            // Optional extras: without them the sections say so.
            if let Ok(l) = admin.libraries().await {
                libraries.set(l);
            }
            if let Ok(l) = admin.rating_levels().await {
                levels.set(l);
            }
        });
    });
    let op_id = user_id.clone();
    use_effect(move || {
        let Some(next) = op() else { return };
        op.set(None);
        busy.set(true);
        message.set(None);
        let uid = op_id.clone();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                return;
            };
            let text = match next {
                Op::Save(p) => match admin.save_user_policy(&uid, &p).await {
                    Ok(()) => {
                        original.set(Some(p));
                        "admin.user_saved"
                    }
                    Err(_) => "admin.change_failed",
                },
                Op::Rename(n) => match admin.rename_user(&uid, &n).await {
                    Ok(()) => {
                        shown_name.set(n);
                        "admin.user_renamed"
                    }
                    Err(_) => "admin.change_failed",
                },
                Op::Password(pw) => {
                    let removing = pw.is_none();
                    match admin.set_user_password(&uid, pw.as_deref()).await {
                        Ok(()) => {
                            password.set(String::new());
                            confirm_nopw.set(false);
                            if removing {
                                "admin.user_password_removed"
                            } else {
                                "admin.user_password_set"
                            }
                        }
                        Err(_) => "admin.change_failed",
                    }
                }
                Op::Delete => {
                    let done = admin.delete_user(&uid).await.is_ok();
                    busy.set(false);
                    if done {
                        let who = shown_name.peek().clone();
                        ondone.call(t("admin.user_deleted").replace("{name}", &who));
                        return;
                    }
                    confirm_delete.set(false);
                    "admin.change_failed"
                }
            };
            message.set(Some(t(text).to_string()));
            busy.set(false);
        });
    });

    let me = conn
        .active
        .read()
        .as_ref()
        .map(|a| a.user_id.clone())
        .unwrap_or_default();
    let guards = Guards {
        demote: check_change(&users, &me, &user_id, RiskyChange::Demote).err(),
        disable: check_change(&users, &me, &user_id, RiskyChange::Disable).err(),
    };
    let delete_refused = check_change(&users, &me, &user_id, RiskyChange::Delete).err();
    let dirty = draft() != original();
    crate::screens::admin::use_unsaved(dirty);
    let typed = name().trim().to_string();
    let name_taken = users
        .iter()
        .any(|u| u.id != user_id && u.name.eq_ignore_ascii_case(&typed));
    let name_ok = valid_user_name(&typed) && !name_taken && typed != shown_name();
    let name_note = if name_taken {
        Some(t("admin.user_name_taken"))
    } else if !typed.is_empty() && !valid_user_name(&typed) {
        Some(t("admin.user_name_invalid"))
    } else {
        None
    };
    let back = move |_| {
        if dirty {
            confirm_leave.set(true);
        } else {
            onback.call(());
        }
    };
    let is_busy = busy();

    rsx! {
        div { class: "lm-admin-user-editor",
            div { class: "lm-admin-card-head lm-admin-editor-head",
                Button { id: "user-back", label: t("admin.users_back").to_string(), onactivate: back }
                h2 { class: "lm-admin-title", "{shown_name}" }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            if failed() {
                p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" }
            } else if draft().is_none() {
                crate::fault::screens::Loading { }
            } else {
                section { class: "lm-admin-user-section",
                    h2 { class: "lm-row-title", "{t(\"admin.user_profile\")}" }
                    div { class: "lm-admin-inline-form",
                        TextField { id: "user-name", label: t("admin.user_name").to_string(), value: name(),
                            maxlength: Some(lumara_core::admin::accounts::MAX_USER_NAME as u32), autocomplete: "off".to_string(),
                            oninput: move |v: String| name.set(v),
                            onsubmit: move |_| if name_ok { op.set(Some(Op::Rename(name.peek().trim().to_string()))) } }
                        Button { id: "user-name-save", disabled: is_busy || !name_ok, label: t("admin.rename").to_string(),
                            onactivate: move |_| op.set(Some(Op::Rename(name.peek().trim().to_string()))) }
                    }
                    if let Some(n) = name_note { p { class: "lm-form-error", role: "alert", "{n}" } }
                    div { class: "lm-admin-inline-form",
                        TextField { id: "user-password", label: t("admin.user_new_password").to_string(), value: password(),
                            kind: "password".to_string(), autocomplete: "new-password".to_string(), maxlength: Some(256),
                            oninput: move |v: String| password.set(v),
                            onsubmit: move |_| {
                                let pw = password.peek().clone();
                                if !pw.is_empty() { op.set(Some(Op::Password(Some(pw)))) }
                            } }
                        Button { id: "user-password-set", disabled: is_busy || password().is_empty(),
                            label: t("admin.user_set_password").to_string(),
                            onactivate: move |_| op.set(Some(Op::Password(Some(password.peek().clone())))) }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "user-password-remove", disabled: is_busy, label: t("admin.user_remove_password").to_string(),
                            onactivate: move |_| confirm_nopw.set(true) }
                    }
                }
                PolicyForm { draft, libraries: libraries(), levels: levels(), guards }
                section { class: "lm-admin-user-section",
                    h2 { class: "lm-row-title", "{t(\"admin.user_delete_title_short\")}" }
                    p { class: "lm-hint", "{t(\"admin.user_delete_help\")}" }
                    if let Some(r) = delete_refused {
                        p { class: "lm-hint",
                            if r == Refusal::Yourself { {t("admin.user_not_yourself_delete")} } else { {refusal_text(r)} }
                        }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "user-delete", danger: true, disabled: is_busy || delete_refused.is_some(),
                            label: t("admin.user_delete").to_string(), onactivate: move |_| confirm_delete.set(true) }
                    }
                }
            }
            if dirty {
                SaveBar { id: "user", busy: is_busy,
                    onsave: move |_| if let Some(p) = draft.peek().clone() { op.set(Some(Op::Save(p))) },
                    ondiscard: move |_| draft.set(original.peek().clone()) }
            }
            if confirm_delete() {
                ConfirmDialog { scope: "user-delete-confirm".to_string(),
                    title: t("admin.user_delete_title").replace("{name}", &shown_name()),
                    body: t("admin.user_delete_body").to_string(), action: t("admin.user_delete").to_string(),
                    danger: true, busy: is_busy,
                    onconfirm: move |_| op.set(Some(Op::Delete)), onclose: move |_| confirm_delete.set(false) }
            }
            if confirm_nopw() {
                ConfirmDialog { scope: "user-nopw-confirm".to_string(),
                    title: t("admin.user_remove_password_title").replace("{name}", &shown_name()),
                    body: t("admin.user_remove_password_body").to_string(), action: t("admin.user_remove_password").to_string(),
                    danger: true, busy: is_busy,
                    onconfirm: move |_| op.set(Some(Op::Password(None))), onclose: move |_| confirm_nopw.set(false) }
            }
            if confirm_leave() {
                ConfirmDialog { scope: "user-leave-confirm".to_string(), title: t("admin.discard_title").to_string(),
                    body: t("admin.discard_body").to_string(), action: t("admin.discard").to_string(), danger: true,
                    onconfirm: move |_| { confirm_leave.set(false); onback.call(()); },
                    onclose: move |_| confirm_leave.set(false) }
            }
        }
    }
}
