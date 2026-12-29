//! Picking a folder on the server's disk (library folders, the transcoding
//! folder, the fallback font folder).
//!
//! The dialog starts at the server's drives (or at `start`), lists the
//! folders inside the open one, and has "Up one level" and a field to type a
//! path directly, which is quicker with a keyboard and the only way to reach
//! a network share the server doesn't list. "Use this folder" asks the server
//! whether the folder exists (and, with `writable`, whether it can write
//! there) before handing the path back, so a typo is caught here rather than
//! by a failed scan later.

use dioxus::prelude::*;
use lumara_core::admin::libraries::FsEntry;

use crate::components::{Button, Dialog, DialogAction};
use crate::focus::TextField;
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::use_connection;

/// The folder picker. `onpick` gets the chosen path; the caller closes it.
#[component]
pub(super) fn FolderPicker(
    scope: String,
    title: String,
    #[props(default)] help: Option<String>,
    #[props(default)] writable: bool,
    #[props(default)] start: Option<String>,
    onpick: EventHandler<String>,
    onclose: EventHandler<()>,
) -> Element {
    let conn = use_connection();
    // `None` = the list of drives.
    let mut at = use_signal(|| start.clone().filter(|s| !s.trim().is_empty()));
    let mut entries = use_signal(|| None::<Result<Vec<FsEntry>, ()>>);
    let mut parent = use_signal(|| None::<String>);
    let mut typed = use_signal(|| start.clone().unwrap_or_default());
    let mut note = use_signal(|| None::<String>);
    let mut checking = use_signal(|| false);
    use_effect(move || {
        let here = at();
        entries.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                entries.set(Some(Err(())));
                return;
            };
            let list = match &here {
                Some(p) => admin.folders_in(p).await,
                None => admin.drives().await,
            };
            let up = match &here {
                Some(p) => admin.parent_folder(p).await.ok().flatten(),
                None => None,
            };
            // Only take the answer if the picker is still on this folder.
            if *at.peek() == here {
                parent.set(up);
                entries.set(Some(list.map_err(|_| ())));
            }
        });
    });
    let mut open = move |path: Option<String>| {
        note.set(None);
        typed.set(path.clone().unwrap_or_default());
        at.set(path);
    };
    let pick = Callback::new(move |path: String| {
        let path = path.trim().to_string();
        if path.is_empty() {
            return;
        }
        checking.set(true);
        note.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                return;
            };
            match admin.folder_ok(&path, writable).await {
                Ok(true) => onpick.call(path),
                Ok(false) => note.set(Some(
                    t(if writable {
                        "admin.folder_not_writable"
                    } else {
                        "admin.folder_missing"
                    })
                    .to_string(),
                )),
                Err(_) => note.set(Some(t("admin.load_failed").to_string())),
            }
            checking.set(false);
        });
    });
    let here = at();
    let up_target = parent();
    let field = format!("{scope}-path");
    rsx! {
        Dialog { scope: scope.clone(), title, wide: true, initial: field.clone(), onclose: move |_| onclose.call(()),
            if let Some(h) = help { p { class: "lm-dialog-text", "{h}" } }
            div { class: "lm-admin-inline-form",
                TextField { id: field.clone(), group: Some(scope.clone()), label: t("admin.folder_path").to_string(), value: typed(),
                    maxlength: Some(1024),
                    oninput: move |v: String| typed.set(v),
                    onsubmit: move |_| { let p = typed.peek().trim().to_string(); if !p.is_empty() { open(Some(p)); } } }
                Button { id: format!("{scope}-go"), group: scope.clone(), label: t("admin.folder_open").to_string(),
                    onactivate: move |_| { let p = typed.peek().trim().to_string(); if !p.is_empty() { open(Some(p)); } } }
            }
            if let Some(n) = note() { p { class: "lm-form-error", role: "alert", "{n}" } }
            p { class: "lm-hint lm-folder-here", role: "status",
                match &here {
                    Some(p) => t("admin.folder_in").replace("{path}", p),
                    None => t("admin.folder_drives").to_string(),
                }
            }
            div { class: "lm-folder-list",
                if here.is_some() {
                    DialogAction { id: format!("{scope}-up"), group: scope.clone(), icon: Icon::Back,
                        label: t(if up_target.is_some() { "admin.folder_up" } else { "admin.folder_to_drives" }).to_string(),
                        onactivate: move |_| open(up_target.clone()) }
                }
                match entries() {
                    None => rsx! { crate::fault::screens::Loading { retry: false } },
                    Some(Err(())) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.folder_list_failed\")}" } },
                    Some(Ok(list)) if list.is_empty() => rsx! { p { class: "lm-hint", "{t(\"admin.folder_empty\")}" } },
                    Some(Ok(list)) => rsx! {
                        for (i, e) in list.into_iter().enumerate() {
                            DialogAction { key: "{e.path}", id: format!("{scope}-f{i}"), group: scope.clone(), icon: Icon::Folder,
                                label: e.name.clone(), onactivate: move |_| open(Some(e.path.clone())) }
                        }
                    },
                }
            }
            div { class: "lm-form-actions",
                if let Some(p) = here.clone() {
                    Button { id: format!("{scope}-use"), group: scope.clone(), primary: true, disabled: checking(),
                        label: t("admin.folder_use").to_string(), onactivate: move |_| pick.call(p.clone()) }
                }
                Button { id: format!("{scope}-cancel"), group: scope.clone(), label: t("reviews.cancel").to_string(),
                    onactivate: move |_| onclose.call(()) }
            }
        }
    }
}
