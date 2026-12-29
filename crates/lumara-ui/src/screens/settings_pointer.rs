//! Settings rows for a mouse or a finger: short choices as a row of pills,
//! longer ones as a dropdown list, colors as a menu and ranges as a slider to
//! drag. The remote's rows are in `settings.rs`.

use dioxus::prelude::*;
use lumara_core::settings::{self, SettingKind, SettingValue};

use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::screens::settings::{OpenMenu, source_label};
use crate::screens::settings_color::{ColorValue, color_name};
use crate::state::use_app;

/// Most options a choice can have and still show as a row of pills on desktop;
/// longer lists, and every choice on phones and tablets, open as a dropdown.
pub(super) const MAX_PILLS: usize = 4;

/// A settings row for mouse and touch: every option is something you can
/// point at. The row itself isn't focusable; its controls are, so keyboard
/// arrows still move between them.
#[component]
pub(super) fn PointerRow(id: &'static str) -> Element {
    let mut state = use_app();
    let focus = use_focus();
    let mut open = use_signal(|| false);
    let mut menu = use_context::<OpenMenu>();
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let Some(resolved) = state.resolve(id) else {
        return rsx! {};
    };
    let value = resolved.value.clone();
    let source = source_label(&resolved.source);
    let label = t(def.label_key);

    let mut choose = move |v: SettingValue| state.set(id, v);
    // Phones get a dropdown for every choice: a row of pills wraps into a
    // block of buttons on a narrow screen (the user's review, 2026-11-23).
    let wide = if matches!(def.kind, SettingKind::Range { .. }) {
        "lm-setting-line lm-setting-wide"
    } else {
        "lm-setting-line"
    };
    let max_pills = if state.form() == crate::form::FormFactor::Touch {
        1
    } else {
        MAX_PILLS
    };
    let control = match (def.kind, &value) {
        (SettingKind::Choice(opts), SettingValue::Choice(c)) if opts.len() <= max_pills => rsx! {
            span { class: "lm-setting-value lm-choice-pills", role: "radiogroup", "aria-label": "{label}",
                for o in opts.iter() {
                    Focusable {
                        key: "{o.id}",
                        id: format!("setting-{id}-{}", o.id),
                        group: "settings-rows".to_string(),
                        class: "lm-choice-pill",
                        role: "radio",
                        current: o.id == c,
                        label: t(o.label_key).to_string(),
                        onactivate: move |_| choose(SettingValue::Choice(o.id.to_string())),
                        "{t(o.label_key)}"
                    }
                }
            }
        },
        (SettingKind::Choice(opts), SettingValue::Choice(c)) => {
            let current = opts
                .iter()
                .find(|o| o.id == c)
                .map(|o| t(o.label_key))
                .unwrap_or("");
            let selected = format!("setting-{id}-{c}");
            let focus = focus.clone();
            rsx! {
                Focusable {
                    id: "setting-{id}",
                    group: "settings-rows".to_string(),
                    class: "lm-select",
                    label: format!("{label}: {current}"),
                    current: open(),
                    onactivate: move |_| {
                        let now = !open();
                        open.set(now);
                        if now {
                            // Put focus on the current option, so the
                            // keyboard continues from there.
                            let f = focus.clone();
                            let target = selected.clone();
                            spawn(async move {
                                crate::time::sleep(std::time::Duration::from_millis(16)).await;
                                f.focus(&target);
                            });
                        }
                    },
                    span { "{current}" }
                    span { class: "lm-select-caret", "aria-hidden": "true" }
                }
            }
        }
        (SettingKind::Color(_), SettingValue::Color(c)) => rsx! {
            Focusable {
                id: "setting-{id}",
                group: "settings-rows".to_string(),
                class: "lm-select lm-color-value",
                label: format!("{label}: {}", color_name(c)),
                onactivate: move |_| menu.0.set(Some(id)),
                ColorValue { value: c.clone() }
            }
        },
        (
            SettingKind::Range {
                min,
                max,
                step,
                unit_key,
                ..
            },
            SettingValue::Int(i),
        ) => {
            let unit = unit_key.map(t).unwrap_or("");
            let pct = if max > min {
                (i - min) as f64 * 100.0 / (max - min) as f64
            } else {
                0.0
            };
            rsx! {
                span { class: "lm-setting-value lm-range-wrap",
                    // A native range input: click anywhere on it or drag the
                    // thumb, and arrow keys work once it has focus.
                    input {
                        class: "lm-range",
                        r#type: "range",
                        min: "{min}",
                        max: "{max}",
                        step: "{step}",
                        value: "{i}",
                        style: "--lm-range-fill: {pct:.1}%;",
                        "aria-label": "{label}",
                        oninput: move |e: FormEvent| {
                            if let Ok(v) = e.value().parse::<i64>() {
                                choose(SettingValue::Int(v.clamp(min, max)));
                            }
                        },
                    }
                    span { class: "lm-range-value", "{i}{unit}" }
                }
            }
        }
        _ => rsx! {},
    };

    let options = match (def.kind, &value, open()) {
        (SettingKind::Choice(opts), SettingValue::Choice(c), true) if opts.len() > max_pills => {
            let c = c.clone();
            rsx! {
                div { class: "lm-option-list lm-glass", role: "listbox", "aria-label": "{label}",
                    for (o, focus) in opts.iter().map(|o| (o, focus.clone())) {
                        Focusable {
                            key: "{o.id}",
                            id: format!("setting-{id}-{}", o.id),
                            group: format!("options-{id}"),
                            class: "lm-option",
                            role: "option",
                            current: o.id == c,
                            label: t(o.label_key).to_string(),
                            onactivate: move |_| {
                                choose(SettingValue::Choice(o.id.to_string()));
                                open.set(false);
                                let f = focus.clone();
                                spawn(async move {
                                    crate::time::sleep(std::time::Duration::from_millis(16)).await;
                                    f.focus(&format!("setting-{id}"));
                                });
                            },
                            onkey: move |key: String| {
                                if key == "Escape" {
                                    open.set(false);
                                    true
                                } else {
                                    false
                                }
                            },
                            "{t(o.label_key)}"
                        }
                    }
                }
            }
        }
        _ => rsx! {},
    };

    rsx! {
        div { class: "lm-setting lm-setting-static", role: "group", "aria-label": "{label}",
            div { class: wide,
                span { class: "lm-setting-label",
                    "{label}"
                    if let Some(src) = source { span { class: "lm-setting-source", "{src}" } }
                }
                {control}
            }
            {options}
            div { class: "lm-setting-help", "{t(def.help_key)}" }
        }
    }
}
