//! The Backups tab (Jellyfin 10.11 and later): the server's backups, making
//! one, and restoring one.
//!
//! A backup always holds the database (users, watch history, settings);
//! artwork and metadata, trickplay images and extracted subtitles are
//! optional because they can be large and the server can make them again.
//! Making one can take minutes on a big library; the request only returns
//! when it's done, so the button stays busy meanwhile.
//!
//! Restoring replaces everything with the backup's state and restarts the
//! server, so the confirmation says what's lost. The wait for the server to
//! come back is the same one Restart uses (`AdminCtx::watch_restart`), so it
//! continues if the admin opens another tab. Jellyfin has no API to delete a backup; the
//! intro says where they're kept.

use dioxus::prelude::*;
use lumara_core::admin::config::{Backup, BackupContents};

use super::use_admin;
use crate::components::{Button, ConfirmDialog, Dialog};
use crate::controls::SwitchRow;
use crate::i18n::t;
use crate::session::use_connection;
use crate::time::local_when;

/// What a backup holds, in words ("Database, artwork and metadata").
fn contents_text(c: &BackupContents) -> String {
    let mut parts = vec![t("admin.bk_database")];
    if c.metadata {
        parts.push(t("admin.bk_metadata"));
    }
    if c.trickplay {
        parts.push(t("admin.bk_trickplay"));
    }
    if c.subtitles {
        parts.push(t("admin.bk_subtitles"));
    }
    parts.join(", ")
}

/// The Backups tab.
#[component]
pub(super) fn Backups() -> Element {
    let conn = use_connection();
    let ctx = use_admin();
    let mut list = use_signal(|| None::<Result<Vec<Backup>, bool>>);
    let mut rev = use_signal(|| 0u32);
    let mut making = use_signal(|| None::<BackupContents>);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut create = use_signal(|| None::<BackupContents>);
    let mut restoring = use_signal(|| None::<Backup>);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                list.set(Some(Err(true)));
                return;
            };
            list.set(Some(match c.backups().await {
                Ok(l) => Ok(l),
                // `true` = this server has no backups at all (before 10.11).
                Err(lumara_core::CoreError::Unsupported { .. }) => Err(true),
                Err(_) => Err(false),
            }));
        });
    });
    use_effect(move || {
        let Some(contents) = create() else { return };
        create.set(None);
        busy.set(true);
        message.set(Some(t("admin.bk_making").to_string()));
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                return;
            };
            let made = c.create_backup(contents).await;
            message.set(Some(match &made {
                Ok(b) => t("admin.bk_made").replace("{name}", b.file_name()),
                Err(_) => t("admin.bk_make_failed").to_string(),
            }));
            busy.set(false);
            rev += 1;
        });
    });
    let mut restore = move |b: Backup| {
        restoring.set(None);
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                return;
            };
            match c.restore_backup(&b).await {
                // The Server screen shows the restart and waits for it.
                Ok(()) => {
                    message.set(Some(t("admin.bk_restoring").to_string()));
                    ctx.watch_restart();
                }
                Err(_) => message.set(Some(t("admin.bk_restore_failed").to_string())),
            }
            busy.set(false);
        });
    };

    let backups = match list() {
        None => {
            return rsx! { crate::fault::screens::Loading { } };
        }
        Some(Err(true)) => {
            return rsx! { p { class: "lm-hint", role: "status", "{t(\"admin.bk_unsupported\")}" } };
        }
        Some(Err(false)) => {
            return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
        }
        Some(Ok(l)) => l,
    };
    let is_busy = busy();
    // "Restoring" turns into "Restored" once the restart banner reports the
    // server back (or has faded after that).
    let restoring_text = t("admin.bk_restoring");
    let message = message().map(|m| {
        let restarting = matches!(*ctx.power.read(), Some(super::PowerState::Restarting));
        if m == restoring_text && !restarting {
            t("admin.bk_restored").to_string()
        } else {
            m
        }
    });
    rsx! {
        div { class: "lm-admin-backups",
            p { class: "lm-hint", "{t(\"admin.bk_intro\")}" }
            div { class: "lm-form-actions",
                Button { id: "admin-bk-new", primary: true, disabled: is_busy, label: t("admin.bk_new").to_string(),
                    onactivate: move |_| making.set(Some(BackupContents { metadata: false, trickplay: false, subtitles: false })) }
            }
            if let Some(m) = message { p { class: "lm-hint", role: "status", "{m}" } }
            if backups.is_empty() { p { class: "lm-hint", "{t(\"admin.bk_none\")}" } }
            div { class: "lm-admin-list", role: "list",
                for (i, b) in backups.iter().cloned().enumerate() {
                    {
                        let pick = b.clone();
                        let when = local_when(&b.created);
                        rsx! {
                            article { key: "{b.path}", class: "lm-admin-card", role: "listitem",
                                div { class: "lm-admin-user-body",
                                    div { class: "lm-admin-card-head",
                                        h3 { class: "lm-admin-title", "{when}" }
                                        span { class: "lm-status-pill", "{b.server_version}" }
                                    }
                                    p { class: "lm-admin-status", "{contents_text(&b.contents)}" }
                                    p { class: "lm-admin-status lm-admin-path", "{b.file_name()}" }
                                }
                                Button { id: "admin-bk-restore-{i}", disabled: is_busy, label: t("admin.bk_restore").to_string(),
                                    aria_label: t("admin.bk_restore_named").replace("{when}", &when),
                                    onactivate: move |_| restoring.set(Some(pick.clone())) }
                            }
                        }
                    }
                }
            }
            if let Some(c) = making() {
                Dialog { scope: "admin-bk-make".to_string(), title: t("admin.bk_new").to_string(), initial: "admin-bk-make-go".to_string(),
                    onclose: move |_| making.set(None),
                    p { class: "lm-dialog-text", "{t(\"admin.bk_new_body\")}" }
                    SwitchRow { id: "admin-bk-metadata", group: "admin-bk-make".to_string(), label: t("admin.bk_metadata_long").to_string(),
                        on: c.metadata, onchange: move |v: bool| making.with_mut(|m| if let Some(m) = m { m.metadata = v }) }
                    SwitchRow { id: "admin-bk-trickplay", group: "admin-bk-make".to_string(), label: t("admin.bk_trickplay_long").to_string(),
                        on: c.trickplay, onchange: move |v: bool| making.with_mut(|m| if let Some(m) = m { m.trickplay = v }) }
                    SwitchRow { id: "admin-bk-subtitles", group: "admin-bk-make".to_string(), label: t("admin.bk_subtitles_long").to_string(),
                        on: c.subtitles, onchange: move |v: bool| making.with_mut(|m| if let Some(m) = m { m.subtitles = v }) }
                    div { class: "lm-form-actions",
                        Button { id: "admin-bk-make-go", group: "admin-bk-make".to_string(), primary: true, label: t("admin.bk_make").to_string(),
                            onactivate: move |_| { making.set(None); create.set(Some(c)); } }
                        Button { id: "admin-bk-make-cancel", group: "admin-bk-make".to_string(), label: t("reviews.cancel").to_string(),
                            onactivate: move |_| making.set(None) }
                    }
                }
            }
            if let Some(b) = restoring() {
                ConfirmDialog { scope: "admin-bk-restore-confirm".to_string(),
                    title: t("admin.bk_restore_title").replace("{when}", &local_when(&b.created)),
                    body: t("admin.bk_restore_body").to_string(), action: t("admin.bk_restore").to_string(), danger: true,
                    onconfirm: move |_| restore(b.clone()), onclose: move |_| restoring.set(None) }
            }
        }
    }
}
