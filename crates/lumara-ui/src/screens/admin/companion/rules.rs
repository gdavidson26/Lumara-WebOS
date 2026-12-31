//! Requests Lumara makes by itself, who sees the calendar, and copied tags.

use dioxus::prelude::*;
use lumara_core::admin::companion::{MAX_TAG_PREFIX, RequestForm};

use super::use_form;
use crate::controls::SwitchRow;
use crate::focus::TextField;
use crate::i18n::t;

/// The requests and calendar part.
#[component]
pub(super) fn Rules() -> Element {
    let form = use_form::<RequestForm>(
        "Requests/Settings",
        |s| s.requests.clone(),
        |s, v| s.requests = v,
    );
    let edit = form.edit();
    let Some(d) = form.now() else {
        return rsx! {};
    };
    let problem = (d.copy_arr_tags && d.tag_prefix.trim().is_empty())
        .then(|| t("companion.tag_prefix_empty").to_string());
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            h2 { class: "lm-row-title", "{t(\"companion.auto_requests\")}" }
            p { class: "lm-setting-help", "{t(\"companion.auto_requests_help\")}" }
            SwitchRow { id: "companion-auto-season", label: t("companion.auto_season").to_string(), on: d.auto_request_next_season,
                onchange: move |on| edit.call(Box::new(move |d: &mut RequestForm| d.auto_request_next_season = on)) }
            SwitchRow { id: "companion-auto-film", label: t("companion.auto_film").to_string(), on: d.auto_request_next_movie,
                help: Some(t("companion.auto_film_help").to_string()),
                onchange: move |on| edit.call(Box::new(move |d: &mut RequestForm| d.auto_request_next_movie = on)) }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"companion.calendar\")}" }
                SwitchRow { id: "companion-calendar", label: t("companion.calendar_everyone").to_string(), on: d.calendar_for_everyone,
                    help: Some(t("companion.calendar_everyone_help").to_string()),
                    onchange: move |on| edit.call(Box::new(move |d: &mut RequestForm| d.calendar_for_everyone = on)) }
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"companion.tags\")}" }
                SwitchRow { id: "companion-tags", label: t("companion.tags_copy").to_string(), on: d.copy_arr_tags,
                    help: Some(t("companion.tags_copy_help").to_string()),
                    onchange: move |on| edit.call(Box::new(move |d: &mut RequestForm| d.copy_arr_tags = on)) }
                if d.copy_arr_tags {
                    div { class: "lm-setting lm-setting-static lm-plugin-text",
                        TextField { id: "companion-tag-prefix", label: t("companion.tag_prefix").to_string(), value: d.tag_prefix.clone(),
                            maxlength: Some(MAX_TAG_PREFIX as u32),
                            oninput: move |v: String| edit.call(Box::new(move |d: &mut RequestForm| d.tag_prefix = v)) }
                        div { class: "lm-setting-help", "{t(\"companion.tag_prefix_help\")}" }
                    }
                }
            }
            {form.footer("companion-rules", problem)}
        }
    }
}
