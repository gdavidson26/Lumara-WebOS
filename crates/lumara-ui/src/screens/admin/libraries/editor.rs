//! Editing one library: its name, its folders, every option
//! (`options.rs`), scanning it and removing it.
//!
//! Like the user editor, the options are a draft of the whole
//! `LibraryOptions`, saved in one request with the save bar; the name and
//! folders change straight away because they're separate requests on the
//! server too. Removing a library or a folder never deletes files; the
//! confirmations say so.

use dioxus::prelude::*;
use lumara_core::admin::libraries::{
    AvailableOptions, LibraryFolder, LibraryOptions, MAX_LIBRARY_NAME, NamedCode,
    valid_library_name,
};

use super::options::OptionsForm;
use super::{kind_label, scan_text};
use crate::components::{Button, ConfirmDialog};
use crate::controls::SaveBar;
use crate::focus::TextField;
use crate::i18n::t;
use crate::screens::admin::folder_picker::FolderPicker;
use crate::screens::admin::use_unsaved;
use crate::session::use_connection;

#[derive(Clone, PartialEq)]
enum Op {
    Save(Box<LibraryOptions>),
    Rename(String),
    AddPath(String),
    RemovePath(String),
    Delete,
}

/// The editor for `library`. `names` are every library's names (duplicates).
/// `onrenamed` reopens the editor under the new name; `onscan` starts a scan
/// in the list's scope; `ondone` returns to the list with a message.
#[component]
pub(super) fn LibraryEditor(
    library: LibraryFolder,
    names: Vec<String>,
    onback: EventHandler<()>,
    onrenamed: EventHandler<String>,
    onscan: EventHandler<String>,
    ondone: EventHandler<String>,
) -> Element {
    let conn = use_connection();
    // `None` while the server is still registering the library. The list
    // keys this editor by item id, which changes once it's registered (and
    // after a rename), so a fresh editor then starts from the real options.
    let mut original = use_signal(|| library.options.clone());
    let mut draft = use_signal(|| library.options.clone());
    let mut available = use_signal(|| None::<AvailableOptions>);
    let mut languages = use_signal(Vec::<NamedCode>::new);
    let mut countries = use_signal(Vec::<NamedCode>::new);
    let mut name = use_signal(|| library.name.clone());
    let mut paths = use_signal(|| library.locations.clone());
    let mut message = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut op = use_signal(|| None::<Op>);
    let mut picking = use_signal(|| false);
    let mut confirm_delete = use_signal(|| false);
    let mut confirm_path = use_signal(|| None::<String>);
    let mut confirm_leave = use_signal(|| false);
    let kind = library.kind.clone();
    let load_kind = kind.clone();
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                return;
            };
            available.set(Some(
                admin
                    .available_options(&load_kind, false)
                    .await
                    .unwrap_or_default(),
            ));
            if let Ok(v) = admin.metadata_languages().await {
                languages.set(v);
            }
            if let Ok(v) = admin.metadata_countries().await {
                countries.set(v);
            }
        });
    });
    // The name the server knows it by now (the effect below outlives a
    // rename, so it reads this instead of the first render's props).
    let mut lib_name = use_signal(|| library.name.clone());
    let item_id = library.item_id.clone();
    use_effect(move || {
        let Some(next) = op() else { return };
        op.set(None);
        busy.set(true);
        message.set(None);
        let (lib, id) = (lib_name.peek().clone(), item_id.clone());
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                return;
            };
            let text = match next {
                Op::Save(o) => match admin.save_library_options(&id, &o).await {
                    Ok(()) => {
                        original.set(Some(*o));
                        "admin.user_saved"
                    }
                    Err(_) => "admin.change_failed",
                },
                Op::Rename(n) => match admin.rename_library(&lib, &n).await {
                    Ok(()) => {
                        busy.set(false);
                        message.set(Some(t("admin.user_renamed").to_string()));
                        lib_name.set(n.clone());
                        onrenamed.call(n);
                        return;
                    }
                    Err(_) => "admin.lib_rename_failed",
                },
                Op::AddPath(p) => match admin.add_library_path(&lib, &p).await {
                    Ok(()) => {
                        paths.with_mut(|l| l.push(p));
                        "admin.lib_folder_added"
                    }
                    Err(_) => "admin.change_failed",
                },
                Op::RemovePath(p) => match admin.remove_library_path(&lib, &p).await {
                    Ok(()) => {
                        paths.with_mut(|l| l.retain(|x| *x != p));
                        confirm_path.set(None);
                        "admin.lib_folder_removed"
                    }
                    Err(_) => "admin.change_failed",
                },
                Op::Delete => {
                    let done = admin.delete_library(&lib).await.is_ok();
                    busy.set(false);
                    if done {
                        ondone.call(t("admin.lib_deleted").replace("{name}", &lib));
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

    let dirty = draft() != original();
    use_unsaved(dirty);
    let typed = name().trim().to_string();
    let taken = names
        .iter()
        .any(|n| *n != library.name && n.eq_ignore_ascii_case(&typed));
    // Renaming gives the library a new id and reopens this editor, so it
    // waits until the options are saved or discarded.
    let name_ok = valid_library_name(&typed) && !taken && typed != library.name && !dirty;
    let back = move |_| {
        if dirty {
            confirm_leave.set(true);
        } else {
            onback.call(());
        }
    };
    let is_busy = busy();
    let scan_id = library.item_id.clone();

    rsx! {
        div { class: "lm-admin-user-editor",
            div { class: "lm-admin-card-head lm-admin-editor-head",
                Button { id: "lib-back", label: t("admin.lib_back").to_string(), onactivate: back }
                h2 { class: "lm-admin-title", "{library.name}" }
                span { class: "lm-status-pill", "{kind_label(&kind)}" }
                if let Some(p) = library.scanning {
                    span { class: "lm-status-pill", "data-status": "current", "{scan_text(p)}" }
                }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_name_folders\")}" }
                div { class: "lm-admin-inline-form",
                    TextField { id: "lib-name", label: t("admin.lib_name").to_string(), value: name(),
                        maxlength: Some(MAX_LIBRARY_NAME as u32),
                        oninput: move |v: String| name.set(v),
                        onsubmit: move |_| if name_ok { op.set(Some(Op::Rename(name.peek().trim().to_string()))) } }
                    Button { id: "lib-name-save", disabled: is_busy || !name_ok, label: t("admin.rename").to_string(),
                        onactivate: move |_| op.set(Some(Op::Rename(name.peek().trim().to_string()))) }
                }
                if taken { p { class: "lm-form-error", role: "alert", "{t(\"admin.lib_name_taken\")}" } }
                else if dirty && typed != library.name { p { class: "lm-hint", "{t(\"admin.lib_rename_save_first\")}" } }
                else if !typed.is_empty() && !valid_library_name(&typed) {
                    p { class: "lm-form-error", role: "alert", "{t(\"admin.lib_name_invalid\")}" }
                }
                div { class: "lm-setting lm-setting-static",
                    div { class: "lm-setting-label", "{t(\"admin.lib_folders\")}" }
                    if paths().is_empty() { div { class: "lm-setting-help", "{t(\"admin.lib_no_folders\")}" } }
                    for (i, p) in paths().into_iter().enumerate() {
                        {
                            let gone = p.clone();
                            rsx! {
                                div { key: "{p}", class: "lm-admin-folder-row",
                                    span { class: "lm-admin-path", "{p}" }
                                    Button { id: "lib-path-rm-{i}", disabled: is_busy, label: t("admin.device_remove").to_string(),
                                        aria_label: t("admin.lib_folder_remove_named").replace("{path}", &p),
                                        onactivate: move |_| confirm_path.set(Some(gone.clone())) }
                                }
                            }
                        }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "lib-path-add", disabled: is_busy, label: t("admin.lib_add_folder").to_string(),
                            onactivate: move |_| picking.set(true) }
                        Button { id: "lib-scan", disabled: library.scanning.is_some(), label: t("admin.lib_scan").to_string(),
                            onactivate: move |_| onscan.call(scan_id.clone()) }
                    }
                }
            }
            match available() {
                _ if draft().is_none() => rsx! { p { class: "lm-hint", role: "status", "{t(\"admin.lib_not_ready\")}" } },
                None => rsx! { crate::fault::screens::Loading { } },
                Some(a) => rsx! {
                    OptionsForm { draft, kind: kind.clone(), available: a, languages: languages(), countries: countries() }
                },
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_delete\")}" }
                p { class: "lm-hint", "{t(\"admin.lib_delete_help\")}" }
                div { class: "lm-form-actions",
                    Button { id: "lib-delete", danger: true, disabled: is_busy, label: t("admin.lib_delete").to_string(),
                        onactivate: move |_| confirm_delete.set(true) }
                }
            }
            if dirty {
                SaveBar { id: "lib", busy: is_busy,
                    onsave: move |_| if let Some(o) = draft.peek().clone() { op.set(Some(Op::Save(Box::new(o)))) },
                    ondiscard: move |_| draft.set(original.peek().clone()) }
            }
            if picking() {
                FolderPicker { scope: "lib-picker".to_string(), title: t("admin.lib_add_folder").to_string(),
                    help: t("admin.lib_folder_help").to_string(),
                    onpick: move |p: String| {
                        picking.set(false);
                        if !paths.peek().contains(&p) { op.set(Some(Op::AddPath(p))); }
                    },
                    onclose: move |_| picking.set(false) }
            }
            if let Some(p) = confirm_path() {
                ConfirmDialog { scope: "lib-path-confirm".to_string(),
                    title: t("admin.lib_folder_remove_title").to_string(),
                    body: t("admin.lib_folder_remove_body").replace("{path}", &p), action: t("admin.device_remove").to_string(),
                    danger: true, busy: is_busy,
                    onconfirm: move |_| op.set(Some(Op::RemovePath(p.clone()))), onclose: move |_| confirm_path.set(None) }
            }
            if confirm_delete() {
                ConfirmDialog { scope: "lib-delete-confirm".to_string(),
                    title: t("admin.lib_delete_title").replace("{name}", &library.name),
                    body: t("admin.lib_delete_body").to_string(), action: t("admin.lib_delete").to_string(),
                    danger: true, busy: is_busy,
                    onconfirm: move |_| op.set(Some(Op::Delete)), onclose: move |_| confirm_delete.set(false) }
            }
            if confirm_leave() {
                ConfirmDialog { scope: "lib-leave-confirm".to_string(), title: t("admin.discard_title").to_string(),
                    body: t("admin.discard_body_page").to_string(), action: t("admin.discard").to_string(), danger: true,
                    onconfirm: move |_| { confirm_leave.set(false); onback.call(()); },
                    onclose: move |_| confirm_leave.set(false) }
            }
        }
    }
}
