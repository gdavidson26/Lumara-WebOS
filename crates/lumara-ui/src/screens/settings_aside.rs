//! The pane beside the settings on a TV: what the selected setting does and
//! what there is to choose from.
//!
//! With the explanation here instead of under every row, the rows are one line
//! each, twice as many fit, and the text can be large enough to read from a
//! sofa. Nothing in it can be selected.

use dioxus::prelude::*;
use lumara_core::settings::{self, Section, SettingDef, SettingKind, SettingValue};

use crate::i18n::{section_label, t};
use crate::icons::{Icon, IconView};
use crate::screens::settings::value_text;
use crate::state::use_app;

/// Longest list of options drawn in full; a longer one (the languages) shows
/// the chosen one only.
const MAX_OPTIONS: usize = 7;

/// The setting the focus id `at` belongs to, in `section`.
fn setting_at(section: Section, at: &str) -> Option<&'static SettingDef> {
    if let Some(id) = at.strip_prefix("setting-") {
        return settings::find(id);
    }
    at.starts_with("list-").then_some(())?;
    settings::all()
        .iter()
        .find(|d| d.section == section && matches!(d.kind, SettingKind::OrderedList(_)))
}

/// The pane. `at` is the focus id of the selected control: a setting's row, a
/// section in the menu, or something else in the panel, which gets the open
/// section's introduction.
#[component]
pub(super) fn SettingAside(section: Section, at: Option<String>) -> Element {
    let at = at.unwrap_or_default();
    let preview = section == Section::Subtitles;
    // Its row or its menu of options.
    let over_hdr = at.starts_with("setting-playback.subtitle_hdr_");
    rsx! {
        aside { class: "lm-settings-aside", role: "status",
            // Keyed, so a new text fades in instead of changing under the eyes.
            for key in [at.clone()] {
                div { key: "{key}", class: "lm-aside-text",
                    if let Some(def) = setting_at(section, &at) {
                        SettingText { def: def.id }
                    } else {
                        SectionText { id: at.strip_prefix("section-").unwrap_or(section.id()).to_string() }
                    }
                }
            }
            if preview { crate::screens::player::subtitles::SubtitlePreview { over_hdr } }
        }
    }
}

/// What a section is for.
#[component]
fn SectionText(id: String) -> Element {
    let help = t(&format!("settings.section.{id}.help"));
    rsx! {
        h4 { "{section_label(&id)}" }
        p { "{help}" }
    }
}

/// One setting: its name, what it does, its options and the keys that need
/// saying.
#[component]
fn SettingText(def: &'static str) -> Element {
    let state = use_app();
    let Some(def) = settings::find(def) else {
        return rsx! {};
    };
    let value = state.resolve(def.id).map(|r| r.value);
    let chosen = value.as_ref().and_then(SettingValue::as_str).unwrap_or("");
    // Only where OK does something other than what the row already shows.
    let hint = match def.kind {
        SettingKind::Range { .. } => Some(t("settings.hint.slider")),
        SettingKind::OrderedList(_) => Some(t("settings.hint.list")),
        _ => None,
    };
    rsx! {
        h4 { "{t(def.label_key)}" }
        p { "{t(def.help_key)}" }
        if let SettingKind::Choice(options) = def.kind {
            if options.len() <= MAX_OPTIONS {
                ul { class: "lm-aside-options",
                    for o in options.iter() {
                        li { key: "{o.id}", "data-current": if o.id == chosen { "true" },
                            span { class: "lm-aside-mark", if o.id == chosen { IconView { icon: Icon::Check } } }
                            "{t(o.label_key)}"
                        }
                    }
                }
            } else if let Some(v) = &value {
                p { class: "lm-aside-now", "{value_text(def, v)}" }
            }
        }
        if let Some(h) = hint { p { class: "lm-aside-hint", "{h}" } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_leads_to_its_setting() {
        let id = |s, at| setting_at(s, at).map(|d| d.id);
        assert_eq!(
            id(Section::Appearance, "setting-appearance.theme"),
            Some("appearance.theme")
        );
        assert_eq!(id(Section::Home, "list-favorites"), Some("home.rows"));
        assert_eq!(
            id(Section::Navigation, "list-search"),
            Some("navigation.places")
        );
        assert_eq!(id(Section::Home, "reset-home"), None);
        assert_eq!(id(Section::About, "section-about"), None);
    }
}
