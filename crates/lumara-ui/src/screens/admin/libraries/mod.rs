//! The Libraries tab: every library with its folders and scan progress, Scan
//! all, adding a library, the editor for one library (`editor.rs`, its
//! option sections in `options.rs`) and the server-wide metadata and display
//! settings (`display.rs`).
//!
//! A new library is created with the server's default providers and opens in
//! the editor straight away, the same way a new user does, so the admin can
//! go through its options while the first scan runs.
//!
//! While anything is scanning the list refreshes every few seconds, and for
//! a short while after a scan was started (Jellyfin takes a moment to report
//! it).

mod display;
mod editor;
mod options;

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::libraries::{
    LibraryFolder, LibraryKind, LibraryOptions, MAX_LIBRARY_NAME, valid_library_name,
};

use super::folder_picker::FolderPicker;
use crate::components::{Button, Dialog};
use crate::controls::{ChoiceField, ChoiceOption};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;
use editor::LibraryEditor;

/// How often the list refreshes while a scan runs.
const POLL: Duration = Duration::from_secs(3);
/// Refreshes after starting a scan before giving up waiting for it to show.
const POLLS_AFTER_SCAN: u32 = 10;

/// What a kind of library is called.
pub(super) fn kind_label(kind: &LibraryKind) -> String {
    match kind {
        LibraryKind::Movies => t("admin.lib_kind.movies").to_string(),
        LibraryKind::Shows => t("admin.lib_kind.tvshows").to_string(),
        LibraryKind::Music => t("admin.lib_kind.music").to_string(),
        LibraryKind::MusicVideos => t("admin.lib_kind.musicvideos").to_string(),
        LibraryKind::HomeVideos => t("admin.lib_kind.homevideos").to_string(),
        LibraryKind::Books => t("admin.lib_kind.books").to_string(),
        LibraryKind::Mixed => t("admin.lib_kind.mixed").to_string(),
        LibraryKind::Other(s) => s.clone(),
    }
}

/// "Scanning, 42%".
pub(super) fn scan_text(progress: f64) -> String {
    t("admin.lib_scanning").replace("{n}", &format!("{}", progress.round() as i64))
}

/// Adding a library: the dialog's fields, kept here so they survive the
/// folder picker replacing the dialog for a moment.
#[derive(Clone, PartialEq, Default)]
struct NewLibrary {
    name: String,
    kind: String,
    paths: Vec<String>,
}

/// The Libraries tab.
#[component]
pub(in crate::screens::admin) fn Libraries() -> Element {
    let conn = use_connection();
    let mut list = use_signal(|| None::<Result<Vec<LibraryFolder>, ()>>);
    let mut rev = use_signal(|| 0u32);
    let mut polls = use_signal(|| 0u32);
    let mut editing = use_signal(|| None::<String>);
    let mut adding = use_signal(|| None::<NewLibrary>);
    let mut picking = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut create = use_signal(|| None::<NewLibrary>);
    let mut scan = use_signal(|| None::<Option<String>>);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                list.set(Some(Err(())));
                return;
            };
            match admin.library_folders().await {
                Ok(l) => list.set(Some(Ok(l))),
                // A failed refresh keeps the list already shown.
                Err(_) if list.peek().is_some() => {}
                Err(_) => list.set(Some(Err(()))),
            }
        });
    });
    // Refresh while scanning (or just after asking for a scan).
    use_hook(move || {
        spawn(async move {
            loop {
                crate::time::sleep(POLL).await;
                // Also while one is still being set up (just added or renamed).
                let scanning = matches!(&*list.peek(), Some(Ok(l))
                    if l.iter().any(|f| f.scanning.is_some() || f.options.is_none()));
                let waiting = *polls.peek();
                if scanning || waiting > 0 {
                    if waiting > 0 {
                        polls.set(waiting - 1);
                    }
                    rev += 1;
                }
            }
        });
    });
    // Scanning and creating run here, not in a dialog or card (CLAUDE.md §15i).
    use_effect(move || {
        let Some(which) = scan() else { return };
        scan.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                return;
            };
            let sent = match &which {
                Some(id) => admin.scan_library(id).await,
                None => admin.scan_all_libraries().await,
            };
            message.set(Some(
                t(if sent.is_ok() {
                    "admin.lib_scan_started"
                } else {
                    "admin.change_failed"
                })
                .to_string(),
            ));
            polls.set(POLLS_AFTER_SCAN);
            rev += 1;
        });
    });
    use_effect(move || {
        let Some(new) = create() else { return };
        create.set(None);
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.library_admin() else {
                return;
            };
            let kind = LibraryKind::from_api(Some(&new.kind));
            let available = admin
                .available_options(&kind, true)
                .await
                .unwrap_or_default();
            let options = LibraryOptions::new_for(&kind, &available, "", "");
            match admin
                .create_library(&new.name, &kind, &new.paths, &options)
                .await
            {
                Ok(()) => {
                    adding.set(None);
                    message.set(Some(t("admin.lib_created").replace("{name}", &new.name)));
                    if let Ok(l) = admin.library_folders().await {
                        list.set(Some(Ok(l)));
                    }
                    polls.set(POLLS_AFTER_SCAN);
                    editing.set(Some(new.name.clone()));
                }
                Err(_) => message.set(Some(t("admin.lib_create_failed").to_string())),
            }
            busy.set(false);
        });
    });

    let folders = match list() {
        Some(Ok(l)) => l,
        Some(Err(())) => {
            return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
        }
        None => {
            return rsx! { crate::fault::screens::Loading { } };
        }
    };
    if let Some(name) = editing()
        && let Some(f) = folders.iter().find(|f| f.name == name).cloned()
    {
        let names: Vec<String> = folders.iter().map(|f| f.name.clone()).collect();
        return rsx! {
            for key in [f.item_id.clone()] {
                LibraryEditor { key: "{key}", library: f.clone(), names: names.clone(),
                    onback: move |_| { editing.set(None); rev += 1; },
                    // Renamed in the list straight away, so the editor
                    // (and its unsaved draft) stays open meanwhile.
                    onrenamed: move |n: String| {
                        let old = editing.peek().clone().unwrap_or_default();
                        list.with_mut(|l| if let Some(Ok(l)) = l {
                            for f in l.iter_mut().filter(|f| f.name == old) { f.name = n.clone(); }
                        });
                        editing.set(Some(n));
                        polls.set(POLLS_AFTER_SCAN);
                        rev += 1;
                    },
                    onscan: move |id: String| scan.set(Some(Some(id))),
                    ondone: move |m: String| { message.set(Some(m)); editing.set(None); rev += 1; } }
            }
        };
    }

    let kinds: Vec<ChoiceOption> = LibraryKind::CREATABLE
        .iter()
        .map(|k| ChoiceOption::new(k.api(), kind_label(k)))
        .collect();
    let draft = adding();
    let typed = draft
        .as_ref()
        .map(|d| d.name.trim().to_string())
        .unwrap_or_default();
    let taken = folders.iter().any(|f| f.name.eq_ignore_ascii_case(&typed));
    let can_create = draft
        .as_ref()
        .is_some_and(|d| valid_library_name(&typed) && !taken && !d.paths.is_empty())
        && !busy();
    let mut set_draft = move |f: Box<dyn FnOnce(&mut NewLibrary)>| {
        adding.with_mut(|d| {
            if let Some(d) = d.as_mut() {
                f(d);
            }
        });
    };
    let submit = Callback::new(move |_: ()| {
        if let Some(mut d) = adding.peek().clone() {
            d.name = d.name.trim().to_string();
            create.set(Some(d));
        }
    });
    let any_scanning = folders.iter().any(|f| f.scanning.is_some());

    rsx! {
        div { class: "lm-admin-libraries",
            div { class: "lm-form-actions",
                Button { id: "admin-lib-add", primary: true, label: t("admin.lib_add").to_string(),
                    onactivate: move |_| adding.set(Some(NewLibrary { kind: "movies".into(), ..Default::default() })) }
                Button { id: "admin-lib-scan-all", disabled: any_scanning, label: t("admin.lib_scan_all").to_string(),
                    onactivate: move |_| scan.set(Some(None)) }
            }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            if folders.is_empty() {
                p { class: "lm-hint", "{t(\"admin.lib_none\")}" }
            }
            div { class: "lm-admin-list", role: "list",
                for f in folders.iter().cloned() {
                    {
                        let open = f.name.clone();
                        let id = f.item_id.clone();
                        let where_ = match f.locations.as_slice() {
                            [] => t("admin.lib_no_folders").to_string(),
                            [one] => one.clone(),
                            [first, rest @ ..] => t("admin.lib_folders_more").replace("{path}", first).replace("{n}", &rest.len().to_string()),
                        };
                        rsx! {
                            article { key: "{f.item_id}", class: "lm-admin-card lm-admin-lib", role: "listitem",
                                div { class: "lm-admin-user-body",
                                    div { class: "lm-admin-card-head",
                                        h3 { class: "lm-admin-title", "{f.name}" }
                                        span { class: "lm-status-pill", "{kind_label(&f.kind)}" }
                                        if let Some(p) = f.scanning {
                                            span { class: "lm-status-pill", "data-status": "current", "{scan_text(p)}" }
                                        } else if f.options.is_none() {
                                            span { class: "lm-status-pill", "data-status": "current", "{t(\"admin.lib_setting_up\")}" }
                                        }
                                    }
                                    p { class: "lm-admin-status lm-admin-path", "{where_}" }
                                }
                                div { class: "lm-admin-card-actions",
                                    Button { id: "admin-lib-scan-{f.item_id}", disabled: f.scanning.is_some() || f.item_id.is_empty(), label: t("admin.lib_scan").to_string(),
                                        aria_label: t("admin.lib_scan_named").replace("{name}", &f.name),
                                        onactivate: move |_| scan.set(Some(Some(id.clone()))) }
                                    Button { id: "admin-lib-edit-{f.item_id}", label: t("admin.user_edit").to_string(),
                                        aria_label: t("admin.user_edit_named").replace("{name}", &f.name),
                                        onactivate: move |_| editing.set(Some(open.clone())) }
                                }
                            }
                        }
                    }
                }
            }
            display::DisplaySettings {}
            if let Some(d) = draft.clone() {
                if picking() {
                    FolderPicker { scope: "admin-lib-new-picker".to_string(), title: t("admin.lib_add_folder").to_string(),
                        help: t("admin.lib_folder_help").to_string(),
                        onpick: move |p: String| {
                            set_draft(Box::new(move |d| if !d.paths.contains(&p) { d.paths.push(p) }));
                            picking.set(false);
                        },
                        onclose: move |_| picking.set(false) }
                } else {
                    Dialog { scope: "admin-lib-new".to_string(), title: t("admin.lib_add").to_string(), wide: true,
                        initial: "admin-lib-new-name".to_string(), onclose: move |_| adding.set(None),
                        TextField { id: "admin-lib-new-name", group: Some("admin-lib-new".to_string()), label: t("admin.lib_name").to_string(),
                            value: d.name.clone(), maxlength: Some(MAX_LIBRARY_NAME as u32),
                            oninput: move |v: String| set_draft(Box::new(move |d| d.name = v)) }
                        if taken { p { class: "lm-form-error", role: "alert", "{t(\"admin.lib_name_taken\")}" } }
                        else if !typed.is_empty() && !valid_library_name(&typed) {
                            p { class: "lm-form-error", role: "alert", "{t(\"admin.lib_name_invalid\")}" }
                        }
                        ChoiceField { id: "admin-lib-new-kind", group: "admin-lib-new".to_string(), label: t("admin.lib_kind").to_string(),
                            options: kinds.clone(), value: d.kind.clone(),
                            onchange: move |v: String| set_draft(Box::new(move |d| d.kind = v)) }
                        div { class: "lm-setting lm-setting-static",
                            div { class: "lm-setting-label", "{t(\"admin.lib_folders\")}" }
                            if d.paths.is_empty() { div { class: "lm-setting-help", "{t(\"admin.lib_folders_needed\")}" } }
                            for (i, p) in d.paths.iter().enumerate() {
                                {
                                    let gone = p.clone();
                                    rsx! {
                                        div { key: "{p}", class: "lm-admin-folder-row",
                                            span { class: "lm-admin-path", "{p}" }
                                            Button { id: "admin-lib-new-rm-{i}", group: "admin-lib-new".to_string(), label: t("admin.device_remove").to_string(),
                                                aria_label: t("admin.lib_folder_remove_named").replace("{path}", p),
                                                onactivate: move |_| { let g = gone.clone(); set_draft(Box::new(move |d| d.paths.retain(|x| *x != g))) } }
                                        }
                                    }
                                }
                            }
                            div { class: "lm-form-actions",
                                Button { id: "admin-lib-new-pick", group: "admin-lib-new".to_string(), label: t("admin.lib_add_folder").to_string(),
                                    onactivate: move |_| picking.set(true) }
                            }
                        }
                        div { class: "lm-form-actions",
                            Button { id: "admin-lib-new-go", group: "admin-lib-new".to_string(), primary: true, disabled: !can_create,
                                label: t("admin.user_create").to_string(), onactivate: move |_| submit.call(()) }
                            Button { id: "admin-lib-new-cancel", group: "admin-lib-new".to_string(), label: t("reviews.cancel").to_string(),
                                onactivate: move |_| adding.set(None) }
                        }
                    }
                }
            }
        }
    }
}
