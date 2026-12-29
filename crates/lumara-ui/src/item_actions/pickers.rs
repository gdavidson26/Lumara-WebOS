//! "Add to collection" and "Add to playlist": the existing ones as a list,
//! plus a field to make a new one with this title in it.
//!
//! Collections show a tick on the ones that already hold the title, and
//! choosing a ticked one takes it out again, the way Jellyfin's own web app
//! works. Playlists can hold a title more than once, so choosing one always
//! adds.

use dioxus::prelude::*;
use lumara_core::model::MediaItem;

use super::{ItemActions, SCOPE, use_item_actions};
use crate::components::{Button, DialogAction};
use crate::focus::TextField;
use crate::i18n::{count, t};
use crate::icons::Icon;
use crate::session::use_connection;

#[component]
pub(super) fn CollectionPicker(item: MediaItem, onback: Callback<()>) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let item_id = item.id.clone();
    let mut lists = use_resource(move || {
        let id = item_id.clone();
        async move {
            let server = conn.server()?;
            let all = server.collections().await.ok()?;
            let mine = server.item_collections(&id).await.unwrap_or_default();
            Some((all, mine))
        }
    });
    let mut name = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let g = SCOPE.to_string();

    let create_id = item.id.clone();
    let create = Callback::new(move |_: ()| {
        let n = name.peek().trim().to_string();
        if n.is_empty() || *busy.peek() {
            return;
        }
        busy.set(true);
        let (id, server) = (create_id.clone(), conn.server());
        spawn(async move {
            let result = match server {
                Some(s) => s.create_collection(&n, &[id]).await.map(|_| ()),
                None => Ok(()),
            };
            busy.set(false);
            // The server makes a "Collections" library with the first one:
            // reload the library list so it shows up straight away.
            if result.is_ok() {
                let mut c = conn;
                c.libraries.set(None);
                c.ensure_libraries().await;
            }
            finish(
                actions,
                result,
                t("actions.done_added").replace("{name}", &n),
            );
        });
    });

    let loaded = lists.read().clone();
    rsx! {
        match loaded {
            None => rsx! { p { class: "lm-hint", role: "status", "{t(\"common.loading\")}" } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
            Some(Some((all, mine))) => rsx! {
                if all.is_empty() { p { class: "lm-dialog-text", "{t(\"actions.no_collections\")}" } }
                for c in all {
                    {
                        let inside = mine.iter().any(|m| m.id == c.id);
                        let (cid, cname, iid) = (c.id.clone(), c.title.clone(), item.id.clone());
                        rsx! {
                            DialogAction { key: "{c.id}", id: format!("itemmenu-col-{}", c.id), group: g.clone(), icon: Icon::Stack,
                                label: c.title.clone(), checked: inside,
                                detail: c.child_count.map(|n| count(n as usize, "actions.titles_one", "actions.titles_count")),
                                onactivate: move |_| {
                                    let (cid, iid, cname) = (cid.clone(), iid.clone(), cname.clone());
                                    let server = conn.server();
                                    spawn(async move {
                                        let result = match server {
                                            Some(s) if inside => s.remove_from_collection(&cid, &[iid]).await,
                                            Some(s) => s.add_to_collection(&cid, &[iid]).await,
                                            None => Ok(()),
                                        };
                                        let key = if inside { "actions.done_removed" } else { "actions.done_added" };
                                        finish(actions, result, t(key).replace("{name}", &cname));
                                        lists.restart();
                                    });
                                } }
                        }
                    }
                }
            },
        }
        div { class: "lm-dialog-divider" }
        TextField { id: "itemmenu-col-new", group: Some(g.clone()), label: t("actions.new_collection").to_string(), value: name(),
            placeholder: t("actions.new_collection_hint").to_string(), maxlength: Some(100),
            oninput: move |v: String| name.set(v), onsubmit: move |_| create.call(()) }
        div { class: "lm-form-actions",
            Button { id: "itemmenu-col-create", group: Some(g.clone()), primary: true, disabled: name().trim().is_empty() || busy(),
                label: t("actions.create").to_string(), onactivate: move |_| create.call(()) }
            Button { id: "itemmenu-col-back", group: Some(g.clone()), label: t("common.back").to_string(), onactivate: move |_| onback.call(()) }
        }
    }
}

#[component]
pub(super) fn PlaylistPicker(item: MediaItem, onback: Callback<()>) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let lists = use_resource(move || async move { conn.server()?.playlists().await.ok() });
    let mut name = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let g = SCOPE.to_string();

    let create_id = item.id.clone();
    let create = Callback::new(move |_: ()| {
        let n = name.peek().trim().to_string();
        if n.is_empty() || *busy.peek() {
            return;
        }
        busy.set(true);
        let (id, server) = (create_id.clone(), conn.server());
        spawn(async move {
            let result = match server {
                Some(s) => s.create_playlist(&n, &[id]).await.map(|_| ()),
                None => Ok(()),
            };
            busy.set(false);
            // The first playlist makes a "Playlists" library appear.
            if result.is_ok() {
                let mut c = conn;
                c.libraries.set(None);
                c.ensure_libraries().await;
            }
            finish(
                actions,
                result,
                t("actions.done_added").replace("{name}", &n),
            );
        });
    });

    let loaded = lists.read().clone();
    rsx! {
        match loaded {
            None => rsx! { p { class: "lm-hint", role: "status", "{t(\"common.loading\")}" } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } },
            Some(Some(all)) => rsx! {
                if all.is_empty() { p { class: "lm-dialog-text", "{t(\"actions.no_playlists\")}" } }
                for p in all {
                    {
                        let (pid, pname, iid) = (p.id.clone(), p.title.clone(), item.id.clone());
                        rsx! {
                            DialogAction { key: "{p.id}", id: format!("itemmenu-pl-{}", p.id), group: g.clone(), icon: Icon::Playlist,
                                label: p.title.clone(),
                                detail: p.child_count.map(|n| count(n as usize, "actions.items_one", "actions.items_count")),
                                onactivate: move |_| {
                                    let (pid, iid, pname) = (pid.clone(), iid.clone(), pname.clone());
                                    let server = conn.server();
                                    spawn(async move {
                                        let result = match server {
                                            Some(s) => s.add_to_playlist(&pid, &[iid]).await,
                                            None => Ok(()),
                                        };
                                        finish(actions, result, t("actions.done_added").replace("{name}", &pname));
                                    });
                                } }
                        }
                    }
                }
            },
        }
        div { class: "lm-dialog-divider" }
        TextField { id: "itemmenu-pl-new", group: Some(g.clone()), label: t("actions.new_playlist").to_string(), value: name(),
            placeholder: t("actions.new_playlist_hint").to_string(), maxlength: Some(100),
            oninput: move |v: String| name.set(v), onsubmit: move |_| create.call(()) }
        div { class: "lm-form-actions",
            Button { id: "itemmenu-pl-create", group: Some(g.clone()), primary: true, disabled: name().trim().is_empty() || busy(),
                label: t("actions.create").to_string(), onactivate: move |_| create.call(()) }
            Button { id: "itemmenu-pl-back", group: Some(g.clone()), label: t("common.back").to_string(), onactivate: move |_| onback.call(()) }
        }
    }
}

/// Closes the menu with a message on success, or shows the error.
fn finish(actions: ItemActions, result: lumara_core::CoreResult<()>, done: String) {
    match result {
        Ok(()) => {
            actions.changed();
            actions.flash(done);
            actions.close();
        }
        Err(e) => actions.flash(crate::fault::error_text(&e)),
    }
}
