//! A library's option sections, all editing one draft `LibraryOptions`:
//! metadata (language, country, refresh, downloaders and image sources per
//! kind of title, NFO files), files and folders, chapter and preview images,
//! subtitles, music, and intro/credits detection. Sections and rows that
//! don't apply to the library's kind, or need a provider the server doesn't
//! have, are left out.

use dioxus::prelude::*;
use lumara_core::admin::libraries::{
    AvailableOptions, EMBEDDED_SUBTITLES, LibraryKind, LibraryOptions, NamedCode, REFRESH_DAYS,
};

use super::display::code_options;
use crate::controls::{
    ChoiceField, ChoiceOption, OrderedSwitchList, SwitchRow, TagListField, draft_editor,
};
use crate::focus::TextField;
use crate::i18n::t;

/// What a kind of title is called in the downloader headings. Item types
/// Lumara has no word for show as the server names them.
fn type_label(type_name: &str) -> String {
    let key = format!("admin.lib_type.{type_name}");
    if crate::i18n::has(&key) {
        t(&key).to_string()
    } else {
        type_name.to_string()
    }
}

/// The option sections for `draft`.
#[component]
pub(super) fn OptionsForm(
    draft: Signal<Option<LibraryOptions>>,
    kind: LibraryKind,
    available: AvailableOptions,
    languages: Vec<NamedCode>,
    countries: Vec<NamedCode>,
) -> Element {
    let Some(o) = draft() else {
        return rsx! {};
    };
    let edit = draft_editor(draft);
    macro_rules! switch {
        ($id:literal, $label:literal, $help:expr, $field:ident) => {
            rsx! {
                SwitchRow { id: $id, label: t($label).to_string(), on: o.$field, help: $help,
                    onchange: move |v: bool| edit.call(Box::new(move |d| d.$field = v)) }
            }
        };
    }
    let none: Option<String> = None;
    let video = kind.is_video();
    let shows = matches!(kind, LibraryKind::Shows | LibraryKind::Mixed);
    let music = kind == LibraryKind::Music;
    // "" = use the server-wide setting.
    let with_default = |list: &[NamedCode], current: &str| -> Vec<ChoiceOption> {
        std::iter::once(ChoiceOption::new("", t("admin.lib_server_default")))
            .chain(code_options(list, current))
            .collect()
    };
    let lang = o.preferred_metadata_language.clone().unwrap_or_default();
    let country = o.metadata_country_code.clone().unwrap_or_default();
    let refresh: Vec<ChoiceOption> = REFRESH_DAYS
        .iter()
        .map(|d| {
            let label = if *d == 0 {
                t("admin.lib_refresh_never").to_string()
            } else {
                t("admin.lib_refresh_days").replace("{n}", &d.to_string())
            };
            ChoiceOption::new(d.to_string(), label)
        })
        .collect();
    let embedded: Vec<ChoiceOption> = EMBEDDED_SUBTITLES
        .iter()
        .map(|v| ChoiceOption::new(*v, t(&format!("admin.lib_subs.{v}"))))
        .collect();
    let savers = o.savers(&available);
    let subtitle_rows = o.subtitle_fetchers(&available);
    let lyric_rows = o.lyric_fetchers(&available);
    let segment_rows = o.segment_providers(&available);

    rsx! {
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.lib_metadata\")}" }
            ChoiceField { id: "lib-lang", label: t("admin.lib_language").to_string(),
                options: with_default(&languages, &lang), value: lang.clone(), fallback: lang.clone(),
                onchange: move |v: String| edit.call(Box::new(move |d| d.preferred_metadata_language = (!v.is_empty()).then_some(v))) }
            ChoiceField { id: "lib-country", label: t("admin.lib_country").to_string(),
                options: with_default(&countries, &country), value: country.clone(), fallback: country.clone(),
                onchange: move |v: String| edit.call(Box::new(move |d| d.metadata_country_code = (!v.is_empty()).then_some(v))) }
            ChoiceField { id: "lib-refresh", label: t("admin.lib_refresh").to_string(), options: refresh,
                value: o.automatic_refresh_interval_days.to_string(), fallback: t("admin.custom").to_string(),
                help: t("admin.lib_refresh_help").to_string(),
                onchange: move |v: String| if let Ok(n) = v.parse::<i32>() { edit.call(Box::new(move |d| d.automatic_refresh_interval_days = n)) } }
            for (i, ty) in available.types.iter().cloned().enumerate() {
                {
                    let (meta, images) = o.fetchers(&ty);
                    let label = type_label(&ty.type_name);
                    let (tn1, tn2) = (ty.type_name.clone(), ty.type_name.clone());
                    let (images_keep, meta_keep) = (images.clone(), meta.clone());
                    rsx! {
                        if !meta.is_empty() {
                            OrderedSwitchList { key: "m{ty.type_name}", id: format!("lib-meta-{i}"),
                                label: t("admin.lib_meta_sources").replace("{kind}", &label), rows: meta,
                                help: if i == 0 { Some(t("admin.lib_sources_help").to_string()) } else { None },
                                onchange: move |rows: Vec<_>| { let (tn, imgs) = (tn1.clone(), images_keep.clone());
                                    edit.call(Box::new(move |d| d.set_fetchers(&tn, &rows, &imgs))) } }
                        }
                        if !images.is_empty() {
                            OrderedSwitchList { key: "i{ty.type_name}", id: format!("lib-img-{i}"),
                                label: t("admin.lib_image_sources").replace("{kind}", &label), rows: images,
                                onchange: move |rows: Vec<_>| { let (tn, m) = (tn2.clone(), meta_keep.clone());
                                    edit.call(Box::new(move |d| d.set_fetchers(&tn, &m, &rows))) } }
                        }
                    }
                }
            }
            if !savers.is_empty() {
                OrderedSwitchList { id: "lib-savers", label: t("admin.lib_savers").to_string(), rows: savers, ordered: false,
                    help: t("admin.lib_savers_help").to_string(),
                    onchange: move |rows: Vec<_>| edit.call(Box::new(move |d| d.set_savers(&rows))) }
            }
            {switch!("lib-save-art", "admin.lib_save_art", Some(t("admin.lib_save_art_help").to_string()), save_local_metadata)}
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.lib_files\")}" }
            {switch!("lib-monitor", "admin.lib_monitor", Some(t("admin.lib_monitor_help").to_string()), enable_realtime_monitor)}
            if kind.has_photos() { {switch!("lib-photos", "admin.lib_photos", none.clone(), enable_photos)} }
            if shows {
                {switch!("lib-group-series", "admin.lib_group_series", Some(t("admin.lib_group_series_help").to_string()), enable_automatic_series_grouping)}
                div { class: "lm-setting lm-setting-static",
                    TextField { id: "lib-season-zero", label: t("admin.lib_season_zero").to_string(), value: o.season_zero_display_name.clone(),
                        maxlength: Some(60), oninput: move |v: String| edit.call(Box::new(move |d| d.season_zero_display_name = v)) }
                }
            }
            if kind == LibraryKind::Movies {
                {switch!("lib-collections", "admin.lib_auto_collections", Some(t("admin.lib_auto_collections_help").to_string()), automatically_add_to_collection)}
            }
            if video {
                {switch!("lib-embedded-titles", "admin.lib_embedded_titles", Some(t("admin.lib_embedded_titles_help").to_string()), enable_embedded_titles)}
                {switch!("lib-embedded-extras", "admin.lib_embedded_extras", none.clone(), enable_embedded_extras_titles)}
            }
            if shows {
                {switch!("lib-embedded-episodes", "admin.lib_embedded_episodes", none.clone(), enable_embedded_episode_infos)}
            }
        }
        if video {
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_images\")}" }
                {switch!("lib-trickplay", "admin.lib_trickplay", Some(t("admin.lib_trickplay_help").to_string()), enable_trickplay_image_extraction)}
                if o.enable_trickplay_image_extraction {
                    {switch!("lib-trickplay-scan", "admin.lib_during_scan", Some(t("admin.lib_during_scan_help").to_string()), extract_trickplay_images_during_library_scan)}
                    {switch!("lib-trickplay-media", "admin.lib_trickplay_with_media", none.clone(), save_trickplay_with_media)}
                }
                {switch!("lib-chapters", "admin.lib_chapters", Some(t("admin.lib_chapters_help").to_string()), enable_chapter_image_extraction)}
                if o.enable_chapter_image_extraction {
                    {switch!("lib-chapters-scan", "admin.lib_during_scan", Some(t("admin.lib_during_scan_help").to_string()), extract_chapter_images_during_library_scan)}
                }
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_subtitles\")}" }
                ChoiceField { id: "lib-embedded-subs", label: t("admin.lib_embedded_subs").to_string(), options: embedded,
                    value: o.allow_embedded_subtitles.clone(), fallback: t("admin.custom").to_string(),
                    help: t("admin.lib_embedded_subs_help").to_string(),
                    onchange: move |v: String| edit.call(Box::new(move |d| d.allow_embedded_subtitles = v)) }
                if subtitle_rows.is_empty() {
                    p { class: "lm-hint", "{t(\"admin.lib_no_sub_sources\")}" }
                } else {
                    OrderedSwitchList { id: "lib-sub-sources", label: t("admin.lib_sub_sources").to_string(), rows: subtitle_rows,
                        onchange: move |rows: Vec<_>| edit.call(Box::new(move |d| d.set_subtitle_fetchers(&rows))) }
                    TagListField { id: "lib-sub-langs", label: t("admin.lib_sub_languages").to_string(),
                        tags: o.subtitle_download_languages.clone(), help: t("admin.lib_sub_languages_help").to_string(),
                        onchange: move |v: Vec<String>| edit.call(Box::new(move |d| d.subtitle_download_languages = v)) }
                    {switch!("lib-sub-skip-embedded", "admin.lib_sub_skip_embedded", none.clone(), skip_subtitles_if_embedded_subtitles_present)}
                    {switch!("lib-sub-skip-audio", "admin.lib_sub_skip_audio", none.clone(), skip_subtitles_if_audio_track_matches)}
                    {switch!("lib-sub-perfect", "admin.lib_sub_perfect", Some(t("admin.lib_sub_perfect_help").to_string()), require_perfect_subtitle_match)}
                    {switch!("lib-sub-with-media", "admin.lib_sub_with_media", none.clone(), save_subtitles_with_media)}
                }
            }
        }
        if music {
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_music\")}" }
                {switch!("lib-lufs", "admin.lib_lufs", Some(t("admin.lib_lufs_help").to_string()), enable_lufs_scan)}
                if !lyric_rows.is_empty() {
                    OrderedSwitchList { id: "lib-lyric-sources", label: t("admin.lib_lyric_sources").to_string(), rows: lyric_rows,
                        onchange: move |rows: Vec<_>| edit.call(Box::new(move |d| d.set_lyric_fetchers(&rows))) }
                    {switch!("lib-lyrics-with-media", "admin.lib_lyrics_with_media", none.clone(), save_lyrics_with_media)}
                }
            }
        }
        if !segment_rows.is_empty() {
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.lib_segments\")}" }
                OrderedSwitchList { id: "lib-segments", label: t("admin.lib_segment_sources").to_string(), rows: segment_rows,
                    help: t("admin.lib_segments_help").to_string(),
                    onchange: move |rows: Vec<_>| edit.call(Box::new(move |d| d.set_segment_providers(&rows))) }
            }
        }
    }
}
