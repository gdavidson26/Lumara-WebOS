//! Server-wide library settings under the list: the metadata language and
//! country libraries use unless they set their own, and how titles are
//! grouped in every app (specials inside seasons, films and shows inside
//! their collections). They live in Jellyfin's main configuration, saved
//! whole, with the same save bar as the other forms.

use dioxus::prelude::*;
use lumara_core::admin::config::ServerConfig;
use lumara_core::admin::libraries::NamedCode;

use crate::controls::{ChoiceField, ChoiceOption, SaveBar, SwitchRow, draft_editor};
use crate::i18n::t;
use crate::screens::admin::use_unsaved;
use crate::session::use_connection;

/// `NamedCode`s as choices, with `current` added when the server's list
/// doesn't have it (so a code set elsewhere still shows).
pub(super) fn code_options(list: &[NamedCode], current: &str) -> Vec<ChoiceOption> {
    let mut out: Vec<ChoiceOption> = list
        .iter()
        .map(|c| ChoiceOption::new(c.code.clone(), c.name.clone()))
        .collect();
    if !current.is_empty() && !list.iter().any(|c| c.code == current) {
        out.insert(0, ChoiceOption::new(current, current));
    }
    out
}

/// The "Metadata and display" section.
#[component]
pub(super) fn DisplaySettings() -> Element {
    let conn = use_connection();
    let mut original = use_signal(|| None::<ServerConfig>);
    let mut draft = use_signal(|| None::<ServerConfig>);
    let mut languages = use_signal(Vec::<NamedCode>::new);
    let mut countries = use_signal(Vec::<NamedCode>::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut save = use_signal(|| None::<ServerConfig>);
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            if let Some(c) = server.config_admin()
                && let Ok(cfg) = c.server_config().await
            {
                original.set(Some(cfg.clone()));
                draft.set(Some(cfg));
            }
            if let Some(l) = server.library_admin() {
                if let Ok(v) = l.metadata_languages().await {
                    languages.set(v);
                }
                if let Ok(v) = l.metadata_countries().await {
                    countries.set(v);
                }
            }
        });
    });
    use_effect(move || {
        let Some(next) = save() else { return };
        save.set(None);
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                return;
            };
            // Saved over a fresh copy, so a change made elsewhere since this
            // page loaded (another tab's resume rules) isn't undone.
            let merged = match c.server_config().await {
                Ok(mut fresh) => {
                    fresh.preferred_metadata_language = next.preferred_metadata_language.clone();
                    fresh.metadata_country_code = next.metadata_country_code.clone();
                    fresh.display_specials_within_seasons = next.display_specials_within_seasons;
                    fresh.enable_grouping_movies_into_collections =
                        next.enable_grouping_movies_into_collections;
                    fresh.enable_grouping_shows_into_collections =
                        next.enable_grouping_shows_into_collections;
                    fresh
                }
                Err(_) => next,
            };
            match c.save_server_config(&merged).await {
                Ok(()) => {
                    original.set(Some(merged.clone()));
                    draft.set(Some(merged));
                    message.set(Some(t("admin.user_saved").to_string()));
                }
                Err(_) => message.set(Some(t("admin.change_failed").to_string())),
            }
            busy.set(false);
        });
    });
    let dirty = draft() != original();
    use_unsaved(dirty);
    let Some(cfg) = draft() else {
        return rsx! {};
    };
    let edit = draft_editor(draft);
    rsx! {
        section { class: "lm-admin-user-section lm-admin-form",
            h2 { class: "lm-row-title", "{t(\"admin.lib_defaults\")}" }
            p { class: "lm-hint", "{t(\"admin.lib_defaults_help\")}" }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            ChoiceField { id: "admin-lib-lang", label: t("admin.lib_language").to_string(),
                options: code_options(&languages(), &cfg.preferred_metadata_language),
                value: cfg.preferred_metadata_language.clone(), fallback: cfg.preferred_metadata_language.clone(),
                onchange: move |v: String| edit.call(Box::new(move |d| d.preferred_metadata_language = v)) }
            ChoiceField { id: "admin-lib-country", label: t("admin.lib_country").to_string(),
                options: code_options(&countries(), &cfg.metadata_country_code),
                value: cfg.metadata_country_code.clone(), fallback: cfg.metadata_country_code.clone(),
                help: t("admin.lib_country_help").to_string(),
                onchange: move |v: String| edit.call(Box::new(move |d| d.metadata_country_code = v)) }
            SwitchRow { id: "admin-lib-specials", label: t("admin.lib_specials").to_string(), on: cfg.display_specials_within_seasons,
                help: t("admin.lib_specials_help").to_string(),
                onchange: move |v: bool| edit.call(Box::new(move |d| d.display_specials_within_seasons = v)) }
            SwitchRow { id: "admin-lib-group-films", label: t("admin.lib_group_films").to_string(),
                on: cfg.enable_grouping_movies_into_collections, help: t("admin.lib_group_films_help").to_string(),
                onchange: move |v: bool| edit.call(Box::new(move |d| d.enable_grouping_movies_into_collections = v)) }
            SwitchRow { id: "admin-lib-group-shows", label: t("admin.lib_group_shows").to_string(),
                on: cfg.enable_grouping_shows_into_collections,
                onchange: move |v: bool| edit.call(Box::new(move |d| d.enable_grouping_shows_into_collections = v)) }
        }
        if dirty {
            SaveBar { id: "admin-lib-defaults", busy: busy(),
                onsave: move |_| if let Some(c) = draft.peek().clone() { save.set(Some(c)) },
                ondiscard: move |_| draft.set(original.peek().clone()) }
        }
    }
}
