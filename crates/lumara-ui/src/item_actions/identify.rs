//! Identify (admins): search the server's metadata providers for the right
//! title and replace this one's details and artwork with the chosen match.
//! Useful when a file was matched to the wrong film or show.
//!
//! Each result shows its poster, so similar titles are easy to tell apart.
//! The providers' images live on their own servers and Lumara never has a
//! device contact anything but the user's Jellyfin server, so the posters come
//! through the Companion plugin's image proxy (`RemoteMatch::image`). Without
//! the plugin the results show a plain placeholder and the name, year,
//! provider and ids, as before.

use dioxus::prelude::*;
use lumara_core::manage::RemoteMatch;
use lumara_core::model::MediaItem;

use super::{SCOPE, use_item_actions};
use crate::components::Button;
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::session::use_connection;

#[component]
pub(super) fn Identify(item: MediaItem, onback: Callback<()>) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let mut name = use_signal(|| item.title.clone());
    let mut year = use_signal(|| item.year.map(|y| y.to_string()).unwrap_or_default());
    let mut results = use_signal(|| None::<Result<Vec<RemoteMatch>, String>>);
    let mut chosen = use_signal(|| None::<RemoteMatch>);
    let mut busy = use_signal(|| false);
    let g = SCOPE.to_string();

    let search_item = item.clone();
    let search = Callback::new(move |_: ()| {
        if *busy.peek() || name.peek().trim().is_empty() {
            return;
        }
        busy.set(true);
        results.set(None);
        let (it, n) = (search_item.clone(), name.peek().clone());
        let y = year.peek().trim().parse::<i32>().ok();
        let server = conn.server();
        spawn(async move {
            let r = match server {
                Some(s) => s
                    .identify_search(&it, &n, y)
                    .await
                    .map_err(|e| crate::fault::error_text(&e)),
                None => Ok(Vec::new()),
            };
            busy.set(false);
            results.set(Some(r));
            super::focus_soon("itemmenu-id-r0");
        });
    });

    let apply_id = item.id.clone();
    let apply = Callback::new(move |_: ()| {
        let Some(m) = chosen.peek().clone() else {
            return;
        };
        if *busy.peek() {
            return;
        }
        busy.set(true);
        let (id, server) = (apply_id.clone(), conn.server());
        spawn(async move {
            let r = match server {
                Some(s) => s.identify_apply(&id, &m).await,
                None => Ok(()),
            };
            busy.set(false);
            match r {
                Ok(()) => {
                    actions.changed();
                    actions.flash(t("actions.done_identified").replace("{name}", &m.name));
                    actions.close();
                }
                Err(e) => actions.flash(crate::fault::error_text(&e)),
            }
        });
    });

    if let Some(m) = chosen() {
        let line = match m.year {
            Some(y) => format!("{} ({y})", m.name),
            None => m.name.clone(),
        };
        let text = t("actions.identify_confirm")
            .replace("{title}", &item.title)
            .replace("{match}", &line)
            .replace("{provider}", &m.provider);
        return rsx! {
            div { class: "lm-identify-chosen",
                Poster { image: m.image.clone(), alt: line.clone() }
                div { class: "lm-identify-body",
                    p { class: "lm-dialog-text", "{text}" }
                    if let Some(o) = m.overview.clone() { p { class: "lm-dialog-text lm-clamp-3", "{o}" } }
                }
            }
            div { class: "lm-form-actions",
                Button { id: "itemmenu-id-apply", group: Some(g.clone()), primary: true, disabled: busy(),
                    label: t("actions.identify_apply").to_string(), onactivate: move |_| apply.call(()) }
                Button { id: "itemmenu-id-cancel", group: Some(g.clone()), label: t("common.back").to_string(),
                    onactivate: move |_| { chosen.set(None); super::focus_soon("itemmenu-id-r0"); } }
            }
        };
    }

    rsx! {
        p { class: "lm-dialog-text", "{t(\"actions.identify_text\")}" }
        div { class: "lm-identify-fields",
            TextField { id: "itemmenu-id-name", group: Some(g.clone()), label: t("actions.identify_name").to_string(), value: name(),
                oninput: move |v: String| name.set(v), onsubmit: move |_| search.call(()) }
            TextField { id: "itemmenu-id-year", group: Some(g.clone()), label: t("actions.identify_year").to_string(), value: year(),
                kind: "number".to_string(), oninput: move |v: String| year.set(v), onsubmit: move |_| search.call(()) }
        }
        div { class: "lm-form-actions",
            Button { id: "itemmenu-id-search", group: Some(g.clone()), primary: true, disabled: busy(),
                label: if busy() { t("actions.searching").to_string() } else { t("actions.search").to_string() },
                onactivate: move |_| search.call(()) }
            Button { id: "itemmenu-id-back", group: Some(g.clone()), label: t("common.back").to_string(), onactivate: move |_| onback.call(()) }
        }
        match results() {
            None => rsx! {},
            Some(Err(e)) => rsx! { p { class: "lm-form-error", role: "alert", "{e}" } },
            Some(Ok(list)) if list.is_empty() => rsx! { p { class: "lm-hint", "{t(\"actions.identify_none\")}" } },
            Some(Ok(list)) => rsx! {
                div { class: "lm-dialog-divider" }
                for (i, m) in list.into_iter().enumerate() {
                    {
                        let label = match m.year { Some(y) => format!("{} ({y})", m.name), None => m.name.clone() };
                        let ids = m.ids.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ");
                        let detail = if ids.is_empty() { m.provider.clone() } else { format!("{} \u{00b7} {ids}", m.provider) };
                        let overview = m.overview.clone();
                        let image = m.image.clone();
                        rsx! {
                            Focusable { key: "{i}", id: format!("itemmenu-id-r{i}"), group: g.clone(), class: "lm-identify-result",
                                label: format!("{label}, {detail}"),
                                onactivate: move |_| {
                                    chosen.set(Some(m.clone()));
                                    super::focus_soon("itemmenu-id-apply");
                                },
                                Poster { image, alt: String::new() }
                                div { class: "lm-identify-body",
                                    span { class: "lm-identify-title", "{label}" }
                                    span { class: "lm-identify-detail", "{detail}" }
                                    if let Some(o) = overview { span { class: "lm-identify-overview lm-clamp-2", "{o}" } }
                                }
                            }
                        }
                    }
                }
            },
        }
    }
}

/// A result's poster, or a quiet placeholder with the search icon when the
/// provider had none (or there's no Companion plugin to fetch it).
#[component]
fn Poster(image: Option<String>, alt: String) -> Element {
    rsx! {
        div { class: "lm-identify-poster",
            match image {
                Some(src) => rsx! { img { src: "{src}", alt: "{alt}", loading: "lazy", draggable: "false" } },
                None => rsx! { span { class: "lm-identify-poster-empty", "aria-hidden": "true", IconView { icon: Icon::Search } } },
            }
        }
    }
}
