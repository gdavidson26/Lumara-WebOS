//! Edit details (admins): title, original and sort titles, year, ratings,
//! genres, tags and summary, plus a lock so a later refresh from the metadata
//! providers doesn't overwrite the edit. Everything else about the title is
//! left exactly as the server has it.

use dioxus::prelude::*;
use lumara_core::manage::{MetadataEdit, split_list};
use lumara_core::model::MediaItem;

use super::{SCOPE, use_item_actions};
use crate::components::Button;
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::session::use_connection;

#[component]
pub(super) fn EditDetails(item: MediaItem, onback: Callback<()>) -> Element {
    let conn = use_connection();
    let id = item.id.clone();
    let loaded = use_resource(move || {
        let id = id.clone();
        async move {
            Some(
                conn.server()?
                    .metadata(&id)
                    .await
                    .map_err(|e| crate::fault::error_text(&e)),
            )
        }
    });
    match loaded.read().clone() {
        None => rsx! { p { class: "lm-hint", role: "status", "{t(\"common.loading\")}" } },
        Some(None) => {
            rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } }
        }
        Some(Some(Err(e))) => rsx! { p { class: "lm-form-error", role: "alert", "{e}" } },
        Some(Some(Ok(edit))) => rsx! { EditForm { item_id: item.id.clone(), start: edit, onback } },
    }
}

#[component]
fn EditForm(item_id: String, start: MetadataEdit, onback: Callback<()>) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let g = SCOPE.to_string();
    let mut name = use_signal(|| start.name.clone());
    let mut original = use_signal(|| start.original_title.clone());
    let mut sort = use_signal(|| start.sort_name.clone());
    let mut year = use_signal(|| start.year.map(|y| y.to_string()).unwrap_or_default());
    let mut rating = use_signal(|| start.official_rating.clone());
    let mut score = use_signal(|| {
        start
            .community_rating
            .map(|r| format!("{r:.1}"))
            .unwrap_or_default()
    });
    let mut genres = use_signal(|| start.genres.join(", "));
    let mut tags = use_signal(|| start.tags.join(", "));
    let mut overview = use_signal(|| start.overview.clone());
    let mut locked = use_signal(|| start.lock_data);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);

    let save = Callback::new(move |_: ()| {
        if *busy.peek() {
            return;
        }
        let title = name.peek().trim().to_string();
        if title.is_empty() {
            error.set(Some(t("actions.edit_need_title").to_string()));
            return;
        }
        let year_text = year.peek().trim().to_string();
        let year_val = if year_text.is_empty() {
            None
        } else {
            match year_text.parse::<i32>() {
                Ok(y) if (1850..=2200).contains(&y) => Some(y),
                _ => {
                    error.set(Some(t("actions.edit_bad_year").to_string()));
                    return;
                }
            }
        };
        let score_text = score.peek().trim().replace(',', ".");
        let score_val = if score_text.is_empty() {
            None
        } else {
            match score_text.parse::<f32>() {
                Ok(s) if (0.0..=10.0).contains(&s) => Some(s),
                _ => {
                    error.set(Some(t("actions.edit_bad_score").to_string()));
                    return;
                }
            }
        };
        let edit = MetadataEdit {
            name: title,
            original_title: original.peek().clone(),
            sort_name: sort.peek().clone(),
            overview: overview.peek().clone(),
            year: year_val,
            official_rating: rating.peek().clone(),
            community_rating: score_val,
            genres: split_list(&genres.peek()),
            tags: split_list(&tags.peek()),
            lock_data: *locked.peek(),
        };
        error.set(None);
        busy.set(true);
        let (id, server) = (item_id.clone(), conn.server());
        spawn(async move {
            let r = match server {
                Some(s) => s.save_metadata(&id, &edit).await,
                None => Ok(()),
            };
            busy.set(false);
            match r {
                Ok(()) => {
                    actions.changed();
                    actions.flash(t("actions.done_saved").to_string());
                    actions.close();
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
        });
    });

    rsx! {
        div { class: "lm-edit-grid",
            TextField { id: "itemmenu-ed-name", group: Some(g.clone()), label: t("actions.edit_name").to_string(), value: name(), maxlength: Some(250),
                oninput: move |v: String| name.set(v) }
            TextField { id: "itemmenu-ed-original", group: Some(g.clone()), label: t("actions.edit_original").to_string(), value: original(), maxlength: Some(250),
                oninput: move |v: String| original.set(v) }
            TextField { id: "itemmenu-ed-sort", group: Some(g.clone()), label: t("actions.edit_sort").to_string(), value: sort(), maxlength: Some(250),
                placeholder: t("actions.edit_sort_hint").to_string(), oninput: move |v: String| sort.set(v) }
            TextField { id: "itemmenu-ed-year", group: Some(g.clone()), label: t("actions.identify_year").to_string(), value: year(), kind: "number".to_string(),
                oninput: move |v: String| year.set(v) }
            TextField { id: "itemmenu-ed-rating", group: Some(g.clone()), label: t("actions.edit_rating").to_string(), value: rating(), maxlength: Some(20),
                placeholder: "PG-13".to_string(), oninput: move |v: String| rating.set(v) }
            TextField { id: "itemmenu-ed-score", group: Some(g.clone()), label: t("actions.edit_score").to_string(), value: score(), maxlength: Some(4),
                placeholder: "7.5".to_string(), oninput: move |v: String| score.set(v) }
        }
        TextField { id: "itemmenu-ed-genres", group: Some(g.clone()), label: t("actions.edit_genres").to_string(), value: genres(),
            placeholder: t("actions.edit_list_hint").to_string(), oninput: move |v: String| genres.set(v) }
        TextField { id: "itemmenu-ed-tags", group: Some(g.clone()), label: t("actions.edit_tags").to_string(), value: tags(),
            placeholder: t("actions.edit_list_hint").to_string(), oninput: move |v: String| tags.set(v) }
        TextField { id: "itemmenu-ed-overview", group: Some(g.clone()), label: t("actions.edit_overview").to_string(), value: overview(),
            multiline: true, maxlength: Some(10000), oninput: move |v: String| overview.set(v) }
        Focusable { id: "itemmenu-ed-lock", group: g.clone(), class: "lm-setting lm-edit-lock", role: "switch", current: locked(),
            label: t("actions.edit_lock").to_string(), onactivate: move |_| { let now = !*locked.peek(); locked.set(now); },
            div { class: "lm-setting-line",
                span { class: "lm-setting-label", "{t(\"actions.edit_lock\")}" }
                span { class: "lm-switch", "data-on": if locked() { "true" } else { "false" }, "aria-hidden": "true" }
            }
            div { class: "lm-setting-help", "{t(\"actions.edit_lock_help\")}" }
        }
        if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
        div { class: "lm-form-actions",
            Button { id: "itemmenu-ed-save", group: Some(g.clone()), primary: true, disabled: busy(), label: t("actions.save").to_string(),
                onactivate: move |_| save.call(()) }
            Button { id: "itemmenu-ed-back", group: Some(g.clone()), label: t("reviews.cancel").to_string(), onactivate: move |_| onback.call(()) }
        }
    }
}
