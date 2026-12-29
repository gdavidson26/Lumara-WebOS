//! The Household tab: things the Companion plugin shares with everyone on the
//! server.
//!
//! - "Watching now": lets everyone (not just admins) see who is watching what
//!   (`PUT /Lumara/Household/Settings`); people can still hide their own.
//! - List rows: Home rows from public MDBList and TMDB lists. The admin adds a
//!   title and the list's link; the plugin fetches the list with the server's
//!   keys and shows each person the titles they have
//!   (`/Lumara/ListRows/Settings`). Links are checked here as typed
//!   ([`list_link_ok`], the plugin's rules), and again by the plugin.
//!
//! Only shown when the server has the Companion plugin. A plugin from before
//! these features (1.0.x) has neither route: the tab then says so in one line
//! instead of offering a switch and an editor that can't work.

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::companion::{LIST_ROW_TITLE_MAX, LIST_ROWS_MAX, ListRow, list_link_ok};
use lumara_core::http::Method;

use super::use_unsaved;
use crate::components::Button;
use crate::controls::{SaveBar, SwitchRow, draft_editor};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;

/// The Household tab.
#[component]
pub(super) fn Household() -> Element {
    // Set by the list editor when the plugin doesn't know its route.
    let old_plugin = use_signal(|| false);
    if old_plugin() {
        return rsx! {
            div { class: "lm-admin-form lm-admin-user-editor",
                p { class: "lm-setting-help", role: "status", "{t(\"admin.household_old_plugin\")}" }
            }
        };
    }
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            WatchingNowSwitch {}
            ListRowsEditor { old_plugin }
        }
    }
}

/// The server-wide "Watching now" switch.
#[component]
fn WatchingNowSwitch() -> Element {
    let conn = use_connection();
    let companion = crate::companion::use_companion();
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let on = companion.info.read().as_ref().is_some_and(|i| i.household);
    let change = move |want: bool| {
        busy.set(true);
        failed.set(false);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let body = serde_json::json!({ "Enabled": want }).to_string();
            match server
                .companion_call(Method::Put, "Household/Settings", Some(body))
                .await
            {
                // The plugin's status says what everyone's apps will show.
                Ok(_) => companion.refresh_info(),
                Err(_) => failed.set(true),
            }
            busy.set(false);
        });
    };
    rsx! {
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.household_watching\")}" }
            SwitchRow { id: "admin-household", label: t("admin.household_switch").to_string(), on,
                help: Some(t("admin.household_help").to_string()), disabled: busy(), onchange: change }
            if failed() { p { class: "lm-form-error", role: "alert", "{t(\"admin.change_failed\")}" } }
        }
    }
}

/// Why a set of rows can't be saved yet, or `None`.
fn rows_problem(rows: &[ListRow]) -> Option<String> {
    for r in rows {
        let title = r.title.trim();
        if title.is_empty() || title.chars().count() > LIST_ROW_TITLE_MAX {
            return Some(t("admin.lists_need_title").to_string());
        }
        if !list_link_ok(&r.link) {
            return Some(t("admin.lists_bad_link").replace("{title}", title));
        }
    }
    None
}

/// Add, edit, reorder and remove list rows, saved together.
#[component]
fn ListRowsEditor(old_plugin: Signal<bool>) -> Element {
    let conn = use_connection();
    let mut original = use_signal(|| None::<Vec<ListRow>>);
    let mut draft = use_signal(|| None::<Vec<ListRow>>);
    let mut failed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut save = use_signal(|| None::<Vec<ListRow>>);
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let answer = server
                .companion_call(Method::Get, "ListRows/Settings", None)
                .await;
            // The tab is only offered with the plugin, so a missing route
            // means a plugin from before list rows.
            if matches!(answer, Err(CoreError::NoCompanion)) {
                old_plugin.set(true);
                return;
            }
            match answer
                .ok()
                .and_then(|b| serde_json::from_str::<Vec<ListRow>>(&b).ok())
            {
                Some(rows) => {
                    original.set(Some(rows.clone()));
                    draft.set(Some(rows));
                }
                None => failed.set(true),
            }
        });
    });
    // Saving runs in this editor's scope, so it finishes even if focus moves on.
    use_effect(move || {
        let Some(next) = save() else { return };
        save.set(None);
        busy.set(true);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let body = serde_json::to_string(&next).unwrap_or_default();
            match server
                .companion_call(Method::Put, "ListRows/Settings", Some(body))
                .await
                .ok()
                .and_then(|b| serde_json::from_str::<Vec<ListRow>>(&b).ok())
            {
                Some(saved) => {
                    original.set(Some(saved.clone()));
                    draft.set(Some(saved));
                    message.set(Some(t("admin.lists_saved").to_string()));
                }
                None => message.set(Some(t("admin.lists_save_failed").to_string())),
            }
            busy.set(false);
        });
    });
    let edit = draft_editor(draft);
    let dirty = draft() != original();
    use_unsaved(dirty);
    if failed() {
        return rsx! {
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lists_title\")}" }
                p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" }
            }
        };
    }
    let Some(rows) = draft() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let problem = rows_problem(&rows);
    let count = rows.len();
    rsx! {
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.lists_title\")}" }
            p { class: "lm-setting-help", "{t(\"admin.lists_intro\")}" }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            if rows.is_empty() { p { class: "lm-empty", "{t(\"admin.lists_none\")}" } }
            for (i, r) in rows.into_iter().enumerate() {
                div { key: "{i}", class: "lm-admin-inline-form lm-list-row-edit",
                    TextField { id: format!("list-{i}-title"), label: t("admin.lists_row_title").to_string(), value: r.title.clone(),
                        maxlength: Some(LIST_ROW_TITLE_MAX as u32),
                        oninput: move |v: String| edit.call(Box::new(move |d: &mut Vec<ListRow>| d[i].title = v)) }
                    TextField { id: format!("list-{i}-link"), label: t("admin.lists_row_link").to_string(), value: r.link.clone(),
                        kind: "url".to_string(), maxlength: Some(300), placeholder: "https://mdblist.com/lists/…".to_string(),
                        oninput: move |v: String| edit.call(Box::new(move |d: &mut Vec<ListRow>| d[i].link = v)) }
                    Button { id: format!("list-{i}-up"), label: t("admin.lists_up").to_string(), disabled: i == 0,
                        aria_label: Some(t("admin.lists_up_named").replace("{title}", &r.title)),
                        onactivate: move |_| edit.call(Box::new(move |d: &mut Vec<ListRow>| d.swap(i, i - 1))) }
                    Button { id: format!("list-{i}-down"), label: t("admin.lists_down").to_string(), disabled: i + 1 == count,
                        aria_label: Some(t("admin.lists_down_named").replace("{title}", &r.title)),
                        onactivate: move |_| edit.call(Box::new(move |d: &mut Vec<ListRow>| d.swap(i, i + 1))) }
                    Button { id: format!("list-{i}-remove"), label: t("admin.lists_remove").to_string(), danger: true,
                        aria_label: Some(t("admin.lists_remove_named").replace("{title}", &r.title)),
                        onactivate: move |_| edit.call(Box::new(move |d: &mut Vec<ListRow>| { d.remove(i); })) }
                }
            }
            div { class: "lm-form-actions",
                Button { id: "list-add", label: t("admin.lists_add").to_string(), disabled: count >= LIST_ROWS_MAX,
                    onactivate: move |_| edit.call(Box::new(|d: &mut Vec<ListRow>| d.push(ListRow::default()))) }
            }
            if dirty {
                SaveBar { id: "lists", busy: busy(), blocked: problem.is_some(), note: problem.clone(),
                    onsave: move |_| save.set(draft.peek().clone()),
                    ondiscard: move |_| draft.set(original.peek().clone()) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_need_a_title_and_a_list_link() {
        let row = |title: &str, link: &str| ListRow {
            id: String::new(),
            title: title.into(),
            link: link.into(),
        };
        assert_eq!(
            rows_problem(&[row("Oscars", "https://www.themoviedb.org/list/8136")]),
            None
        );
        assert!(rows_problem(&[row(" ", "8136")]).is_some());
        assert!(
            rows_problem(&[row("Oscars", "https://example.com")])
                .is_some_and(|p| p.contains("Oscars"))
        );
    }
}
