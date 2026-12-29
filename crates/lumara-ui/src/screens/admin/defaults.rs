//! The Defaults tab: the Lumara settings everyone on this server starts with.
//!
//! The admin sets Lumara up the way they want on their own device and chooses
//! "Use my settings"; those values become the server's defaults (the
//! Companion plugin keeps them, `PUT /Lumara/Defaults`). Each person's own
//! changes still come first. "Apply to everyone" removes people's own values
//! for the settings that have a default (`POST /Lumara/Defaults/Apply`), so
//! the default is what they get. Device-only settings (volume, motion,
//! streaming quality, recommendations) can't have a default; the rules are in
//! `lumara_core::settings::sync`.
//!
//! Only shown when the server's plugin keeps settings
//! (`Capability::ServerSettingsSync`). Network work runs in this tab's own
//! scope, through `op`, so it finishes after the confirmation closes (a task
//! started inside the dialog would end with it, see CLAUDE.md §15i).

use dioxus::prelude::*;
use lumara_core::http::Method;
use lumara_core::settings::sync::{SyncDoc, SyncLayers};
use lumara_core::settings::{self, Section};

use crate::components::{Button, Dialog};
use crate::i18n::{count, section_label, t};
use crate::screens::settings::value_text;
use crate::session::use_connection;
use crate::state::use_app;

/// Work waiting to run in the tab's scope.
#[derive(Clone, PartialEq)]
enum Op {
    /// Save this document as the defaults.
    Save(SyncDoc),
    /// Apply the saved defaults to everyone.
    Apply,
}

/// The Defaults tab.
#[component]
pub(super) fn Defaults() -> Element {
    let conn = use_connection();
    let mut state = use_app();
    let mut defaults = use_signal(|| None::<SyncDoc>);
    let mut failed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut confirm = use_signal(|| false);
    let mut op = use_signal(|| None::<Op>);
    // The plugin's current defaults (the synced copy may be off or stale).
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            match server
                .companion_call(Method::Get, "Settings", None)
                .await
                .ok()
                .as_deref()
                .and_then(SyncLayers::parse_answer)
            {
                Some(l) => defaults.set(Some(l.defaults)),
                None => failed.set(true),
            }
        });
    });
    use_effect(move || {
        let Some(next) = op() else { return };
        op.set(None);
        let Some(server) = conn.server() else { return };
        busy.set(true);
        message.set(None);
        spawn(async move {
            match next {
                Op::Save(doc) => {
                    let saved = server
                        .companion_call(Method::Put, "Defaults", Some(doc.to_json()))
                        .await;
                    if saved.is_ok() {
                        defaults.set(Some(doc.clone()));
                        // The admin's own screen follows the new defaults too.
                        let synced = state.synced.peek().clone();
                        if let Some(mut l) = synced {
                            l.defaults = doc;
                            state.apply_synced(Some(l));
                        }
                    } else {
                        message.set(Some(t("admin.defaults.failed").to_string()));
                    }
                }
                Op::Apply => {
                    let applied = server
                        .companion_call(Method::Post, "Defaults/Apply", None)
                        .await;
                    match applied {
                        Ok(body) => {
                            let n = serde_json::from_str::<serde_json::Value>(&body)
                                .ok()
                                .and_then(|v| v.get("users")?.as_u64())
                                .unwrap_or(0) as usize;
                            message.set(Some(if n == 0 {
                                t("admin.defaults.applied_none").to_string()
                            } else {
                                count(
                                    n,
                                    "admin.defaults.applied_one",
                                    "admin.defaults.applied_many",
                                )
                            }));
                            // The server just dropped the admin's own values for
                            // these settings too; match that here.
                            let synced = state.synced.peek().clone();
                            let doc = defaults.peek().clone();
                            if let (Some(mut l), Some(doc)) = (synced, doc) {
                                for id in doc.ids() {
                                    l.user.remove(id);
                                }
                                state.apply_synced(Some(l));
                            }
                        }
                        Err(_) => message.set(Some(t("admin.defaults.failed").to_string())),
                    }
                }
            }
            busy.set(false);
        });
    });

    if failed() {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    }
    let Some(doc) = defaults() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    // The admin's own changes on this device (with sync on, these are the
    // same as their saved settings).
    let mine = state.settings.read().seed_doc();
    let ids = doc.ids();
    let sections: Vec<(Section, Vec<&'static str>)> = Section::ALL
        .iter()
        .filter_map(|s| {
            let in_section: Vec<&'static str> = ids
                .iter()
                .copied()
                .filter(|id| settings::find(id).is_some_and(|d| d.section == *s))
                .collect();
            (!in_section.is_empty()).then_some((*s, in_section))
        })
        .collect();
    let is_busy = busy();
    let doc_for_mine = mine.clone();
    rsx! {
        div { class: "lm-admin-defaults",
            p { class: "lm-hint", "{t(\"admin.defaults.intro\")}" }
            div { class: "lm-form-actions",
                Button { id: "admin-defaults-mine", primary: true, disabled: is_busy || mine == doc,
                    label: t("admin.defaults.use_mine").to_string(),
                    onactivate: move |_| op.set(Some(Op::Save(doc_for_mine.clone()))) }
                Button { id: "admin-defaults-apply", disabled: is_busy || ids.is_empty(),
                    label: t("admin.defaults.apply").to_string(),
                    onactivate: move |_| confirm.set(true) }
                Button { id: "admin-defaults-clear", disabled: is_busy || doc.is_empty(),
                    label: t("admin.defaults.clear").to_string(),
                    onactivate: move |_| op.set(Some(Op::Save(SyncDoc::default()))) }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            if ids.is_empty() {
                p { class: "lm-hint", "{t(\"admin.defaults.empty\")}" }
            }
            for (section, list) in sections {
                section { key: "{section.id()}", class: "lm-admin-defaults-group",
                    h2 { class: "lm-row-title", "{section_label(section.id())}" }
                    div { class: "lm-admin-list", role: "list",
                        for id in list {
                            DefaultRow { key: "{id}", id, doc: doc.clone(), busy: is_busy,
                                onremove: move |next: SyncDoc| op.set(Some(Op::Save(next))) }
                        }
                    }
                }
            }
            p { class: "lm-hint", "{t(\"admin.defaults.device_only\")}" }
            if confirm() {
                Dialog { scope: "admin-defaults-apply".to_string(), title: t("admin.defaults.apply_title").to_string(),
                    initial: "admin-defaults-apply-cancel".to_string(),
                    onclose: move |_| confirm.set(false),
                    p { class: "lm-dialog-text", "{t(\"admin.defaults.apply_body\")}" }
                    div { class: "lm-form-actions",
                        Button { id: "admin-defaults-apply-go", group: "admin-defaults-apply".to_string(), primary: true,
                            label: t("admin.defaults.apply").to_string(),
                            onactivate: move |_| { confirm.set(false); op.set(Some(Op::Apply)); } }
                        Button { id: "admin-defaults-apply-cancel", group: "admin-defaults-apply".to_string(),
                            label: t("reviews.cancel").to_string(), onactivate: move |_| confirm.set(false) }
                    }
                }
            }
        }
    }
}

/// One default: the setting's name, its value, and Remove.
#[component]
fn DefaultRow(
    id: &'static str,
    doc: SyncDoc,
    busy: bool,
    onremove: EventHandler<SyncDoc>,
) -> Element {
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let Some(value) = doc.get(id) else {
        return rsx! {};
    };
    let label = t(def.label_key);
    let text = value_text(def, &value);
    let remove_label = t("admin.defaults.remove_named").replace("{name}", label);
    // Colours show as the swatch itself; the hex code alone means little.
    let swatch = value
        .as_str()
        .filter(|_| matches!(def.kind, settings::SettingKind::Color(_)))
        .map(str::to_string);
    rsx! {
        div { class: "lm-admin-card lm-admin-default", role: "listitem",
            div { class: "lm-admin-default-text",
                span { class: "lm-admin-default-name", "{label}" }
                span { class: "lm-hint lm-admin-default-value",
                    if let Some(c) = swatch { span { class: "lm-swatch lm-admin-default-swatch", style: "background: {c};", "aria-hidden": "true" } }
                    "{text}"
                }
            }
            Button { id: "admin-default-remove-{id}", disabled: busy, label: t("admin.defaults.remove").to_string(),
                aria_label: remove_label,
                onactivate: move |_| {
                    let mut next = doc.clone();
                    next.remove(id);
                    onremove.call(next);
                } }
        }
    }
}
