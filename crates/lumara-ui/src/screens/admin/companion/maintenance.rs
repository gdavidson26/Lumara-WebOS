//! The maintenance notice: what it says, when, and who can still get in.

use dioxus::prelude::*;
use lumara_core::admin::companion::{MAX_MESSAGE, MaintenanceForm};

use super::use_form;
use crate::controls::{ChoiceField, ChoiceOption, SwitchRow};
use crate::focus::TextField;
use crate::form::FormFactor;
use crate::i18n::t;
use crate::time::{from_local_input, iso_after, local_when, minutes_until, to_local_input};

/// Countdown lengths offered, in minutes.
const ANNOUNCE: [(u32, &str); 6] = [
    (0, "companion.announce_none"),
    (15, "companion.minutes_15"),
    (60, "companion.hours_1"),
    (180, "companion.hours_3"),
    (1440, "companion.days_1"),
    (4320, "companion.days_3"),
];

/// How far from now a TV offers to start or end it.
const LATER: [(i64, &str); 6] = [
    (15, "companion.in_15"),
    (30, "companion.in_30"),
    (60, "companion.in_60"),
    (120, "companion.in_120"),
    (240, "companion.in_240"),
    (480, "companion.in_480"),
];

/// The maintenance part.
#[component]
pub(super) fn Maintenance() -> Element {
    let form = use_form::<MaintenanceForm>(
        "Maintenance",
        |s| s.maintenance.clone(),
        |s, v| s.maintenance = v,
    );
    let edit = form.edit();
    let Some(d) = form.now() else {
        return rsx! {};
    };
    let backwards = match (&d.start_utc, &d.end_utc) {
        // Both are the same kind of ISO text, so they compare as text.
        (Some(start), Some(end)) => start.get(..16) >= end.get(..16),
        (None, Some(end)) => d.enabled && minutes_until(end).is_some_and(|m| m <= 0),
        _ => false,
    };
    let problem = backwards.then(|| t("companion.maintenance_backwards").to_string());
    let announce: Vec<ChoiceOption> = ANNOUNCE
        .iter()
        .map(|(m, key)| ChoiceOption::new(m.to_string(), t(key)))
        .collect();
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            h2 { class: "lm-row-title", "{t(\"companion.maintenance\")}" }
            p { class: "lm-setting-help", "{t(\"companion.maintenance_intro\")}" }
            SwitchRow { id: "companion-maint-on", label: t("companion.maintenance_on").to_string(), on: d.enabled,
                onchange: move |on| edit.call(Box::new(move |d: &mut MaintenanceForm| d.enabled = on)) }
            div { class: "lm-setting lm-setting-static lm-plugin-text",
                TextField { id: "companion-maint-message", label: t("companion.maintenance_message").to_string(), value: d.message.clone(),
                    placeholder: t("companion.maintenance_example").to_string(), maxlength: Some(MAX_MESSAGE as u32),
                    oninput: move |v: String| edit.call(Box::new(move |d| d.message = v)) }
            }
            When { id: "companion-maint-start", label: t("companion.starts").to_string(), empty: t("companion.starts_now").to_string(),
                value: d.start_utc.clone(), onchange: move |v| edit.call(Box::new(move |d: &mut MaintenanceForm| d.start_utc = v)) }
            When { id: "companion-maint-end", label: t("companion.ends").to_string(), empty: t("companion.ends_never").to_string(),
                value: d.end_utc.clone(), onchange: move |v| edit.call(Box::new(move |d: &mut MaintenanceForm| d.end_utc = v)) }
            // A countdown needs a start to count down to.
            if d.start_utc.is_some() {
                ChoiceField { id: "companion-maint-announce", label: t("companion.announce").to_string(), options: announce,
                    value: d.announce_minutes.to_string(), fallback: crate::time::runtime(d.announce_minutes),
                    onchange: move |v: String| if let Ok(m) = v.parse::<u32>() { edit.call(Box::new(move |d: &mut MaintenanceForm| d.announce_minutes = m)) } }
            }
            SwitchRow { id: "companion-maint-lock", label: t("companion.lock_out").to_string(), on: d.lock_out,
                help: Some(t("companion.lock_out_help").to_string()),
                onchange: move |on| edit.call(Box::new(move |d: &mut MaintenanceForm| d.lock_out = on)) }
            {form.footer("companion-maintenance", problem)}
        }
    }
}

/// A moment, or nothing. A date field where there's a keyboard; a short list
/// on a TV, whose browsers have no way to fill in a date field with a remote.
#[component]
fn When(
    id: String,
    label: String,
    /// What it means to leave it empty.
    empty: String,
    value: Option<String>,
    onchange: EventHandler<Option<String>>,
) -> Element {
    let app = crate::state::use_app();
    if app.form() == FormFactor::Tv {
        let mut options = vec![ChoiceOption::new("", empty)];
        options.extend(
            LATER
                .iter()
                .map(|(m, key)| ChoiceOption::new(m.to_string(), t(key))),
        );
        // A chosen time shows as that time: "in 30 minutes" would be wrong a
        // minute later.
        let now = value.as_deref().map(local_when).unwrap_or_default();
        return rsx! {
            ChoiceField { id, label, options, value: if value.is_some() { "set".to_string() } else { String::new() }, fallback: now,
                onchange: move |v: String| onchange.call(v.parse::<i64>().ok().map(iso_after)) }
        };
    }
    let text = value.as_deref().map(to_local_input).unwrap_or_default();
    rsx! {
        div { class: "lm-setting lm-setting-static lm-plugin-text",
            TextField { id, label, kind: "datetime-local".to_string(), value: text,
                oninput: move |v: String| onchange.call(from_local_input(&v)) }
            if value.is_none() { div { class: "lm-setting-help", "{empty}" } }
        }
    }
}
