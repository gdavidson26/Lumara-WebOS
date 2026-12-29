//! Form controls for screens that edit data outside the settings schema (the
//! Server screen's user, library, playback and network editors): a switch
//! row, a choice field, a tag list, a number field, an ordered on/off list
//! and the floating save bar.
//!
//! They look like Settings rows (same classes: `lm-setting`, `lm-switch`,
//! `lm-choice-pill`, `lm-select`), so an edited user reads like Settings.
//! Settings itself still uses its schema-driven rows in `screens/settings.rs`;
//! moving those onto these controls is a later clean-up, not needed for them
//! to look the same.
//!
//! Both work the same with a remote, a keyboard, a mouse or touch: a choice
//! with a few options shows them as pills; a longer one opens a list in a
//! [`Dialog`], which keeps arrow keys inside it and closes with Back.

use dioxus::prelude::*;

use crate::components::{Dialog, DialogAction};
use crate::focus::Focusable;
use crate::icons::{Icon, IconView};

/// Up to this many options show as pills; more open a list.
const MAX_PILLS: usize = 4;

/// One on/off option with a label and, optionally, a sentence of help.
/// `disabled` shows it dimmed and ignores presses (with `note` saying why).
#[component]
pub fn SwitchRow(
    id: String,
    label: String,
    on: bool,
    #[props(default)] help: Option<String>,
    #[props(default)] note: Option<String>,
    #[props(default)] disabled: bool,
    #[props(default)] group: Option<String>,
    onchange: EventHandler<bool>,
) -> Element {
    let class = if disabled {
        "lm-setting lm-control-disabled"
    } else {
        "lm-setting"
    };
    rsx! {
        Focusable { id, group, class: "{class}", label: label.clone(), role: "switch", pressed: on,
            onactivate: move |_| if !disabled { onchange.call(!on) },
            div { class: "lm-setting-line",
                span { class: "lm-setting-label", "{label}" }
                span { class: "lm-setting-value",
                    span { class: "lm-switch", "data-on": if on { "true" } else { "false" }, "aria-hidden": "true" }
                }
            }
            if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
            if let Some(n) = note { div { class: "lm-setting-help lm-control-note", "{n}" } }
        }
    }
}

/// One option of a [`ChoiceField`]: the stored value and what it says.
#[derive(Clone, PartialEq, Debug)]
pub struct ChoiceOption {
    /// Value passed to `onchange`.
    pub value: String,
    /// Label shown.
    pub label: String,
}

impl ChoiceOption {
    /// Shorthand.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Pick one of several options. When `value` matches none of them, the field
/// shows `fallback` (for example "Custom" for a value set elsewhere).
#[component]
pub fn ChoiceField(
    id: String,
    label: String,
    options: Vec<ChoiceOption>,
    value: String,
    #[props(default)] help: Option<String>,
    #[props(default)] group: Option<String>,
    #[props(default)] fallback: String,
    onchange: EventHandler<String>,
) -> Element {
    let mut open = use_signal(|| false);
    let current = options
        .iter()
        .find(|o| o.value == value)
        .map(|o| o.label.clone())
        .unwrap_or(fallback);
    let control = if options.len() <= MAX_PILLS {
        rsx! {
            span { class: "lm-setting-value lm-choice-pills", role: "radiogroup", "aria-label": "{label}",
                for o in options.iter().cloned() {
                    Focusable { key: "{o.value}", id: format!("{id}-{}", o.value), group: group.clone(),
                        class: "lm-choice-pill", role: "radio", current: o.value == value, label: o.label.clone(),
                        onactivate: move |_| onchange.call(o.value.clone()),
                        "{o.label}"
                    }
                }
            }
        }
    } else {
        rsx! {
            span { class: "lm-setting-value",
                Focusable { id: id.clone(), group: group.clone(), class: "lm-select", label: format!("{label}: {current}"),
                    current: open(), onactivate: move |_| open.set(true),
                    span { "{current}" }
                    span { class: "lm-select-caret", "aria-hidden": "true" }
                }
            }
        }
    };
    let scope = format!("{id}-list");
    let selected = format!("{scope}-{value}");
    rsx! {
        div { class: "lm-setting lm-setting-static",
            div { class: "lm-setting-line",
                span { class: "lm-setting-label", "{label}" }
                {control}
            }
            if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
        }
        if open() {
            Dialog { scope: scope.clone(), title: label.clone(), initial: selected, onclose: move |_| open.set(false),
                for o in options.iter().cloned() {
                    DialogAction { key: "{o.value}", id: format!("{scope}-{}", o.value), group: scope.clone(),
                        label: o.label.clone(), checked: o.value == value,
                        onactivate: move |_| { open.set(false); onchange.call(o.value.clone()); } }
                }
            }
        }
    }
}

/// A list of short words (tags): each shows as a chip that removes it, and a
/// field plus Add puts a new one in. Duplicates (ignoring case) and blanks
/// are dropped.
#[component]
pub fn TagListField(
    id: String,
    label: String,
    tags: Vec<String>,
    #[props(default)] help: Option<String>,
    /// The add field's label ("New tag" when not given).
    #[props(default)]
    add_label: Option<String>,
    onchange: EventHandler<Vec<String>>,
) -> Element {
    let mut text = use_signal(String::new);
    let current = tags.clone();
    let add = Callback::new(move |_: ()| {
        let word = text.peek().trim().to_string();
        if word.is_empty() || current.iter().any(|t| t.eq_ignore_ascii_case(&word)) {
            text.set(String::new());
            return;
        }
        let mut next = current.clone();
        next.push(word);
        text.set(String::new());
        onchange.call(next);
    });
    let field_id = format!("{id}-new");
    rsx! {
        div { class: "lm-setting lm-setting-static lm-tag-list",
            div { class: "lm-setting-label", "{label}" }
            if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
            if !tags.is_empty() {
                div { class: "lm-choice-pills lm-admin-chips", role: "list",
                    for (i, tag) in tags.iter().enumerate() {
                        {
                            let rest: Vec<String> = tags.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| x.clone()).collect();
                            rsx! {
                                Focusable { key: "{tag}", id: format!("{id}-tag-{i}"), class: "lm-choice-pill lm-tag-chip",
                                    label: crate::i18n::t("controls.remove_tag").replace("{tag}", tag),
                                    onactivate: move |_| onchange.call(rest.clone()),
                                    span { "{tag}" }
                                    span { class: "lm-tag-x", "aria-hidden": "true", IconView { icon: Icon::Close } }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "lm-tag-add",
                crate::focus::TextField { id: field_id, label: add_label.unwrap_or_else(|| crate::i18n::t("controls.new_tag").to_string()), value: text(), maxlength: Some(100),
                    oninput: move |v: String| text.set(v), onsubmit: move |_| add.call(()) }
                crate::components::Button { id: format!("{id}-add"), label: crate::i18n::t("controls.add").to_string(),
                    onactivate: move |_| add.call(()) }
            }
        }
    }
}

/// A change to a draft, as the editors pass them around.
pub type DraftEdit<T> = Callback<Box<dyn FnOnce(&mut T)>>;

/// A Copy handle that applies a change to the draft in `draft` (nothing
/// happens while it's still loading), so every control in a form can share
/// it: `edit.call(Box::new(move |d| d.field = v))`.
pub fn draft_editor<T: 'static>(mut draft: Signal<Option<T>>) -> DraftEdit<T> {
    Callback::new(move |f: Box<dyn FnOnce(&mut T)>| {
        draft.with_mut(|d| {
            if let Some(d) = d.as_mut() {
                f(d);
            }
        });
    })
}

/// Parses what's typed in a [`NumberField`] ("2,5" counts as 2.5).
fn parse_number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok()
}

/// A number with a label, an allowed range and an optional unit after the
/// field ("seconds"). What's typed is kept as text, so a half-typed value
/// isn't snapped back; `onchange` only hears numbers inside `min..=max`, and
/// anything else shows a note under the field until focus leaves it, when the
/// last good value comes back. `decimals` allows a fraction.
/// When `value` changes from outside (Discard), the field follows it.
#[component]
pub fn NumberField(
    id: String,
    label: String,
    value: f64,
    min: f64,
    max: f64,
    #[props(default)] decimals: bool,
    #[props(default)] unit: Option<String>,
    #[props(default)] help: Option<String>,
    onchange: EventHandler<f64>,
) -> Element {
    let show = move |v: f64| {
        if decimals {
            // Up to two places, without trailing zeros ("2", "0.25").
            let s = format!("{v:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            format!("{}", v.round() as i64)
        }
    };
    let fits =
        move |v: f64| v.is_finite() && v >= min && v <= max && (decimals || v.fract() == 0.0);
    let mut text = use_signal(|| show(value));
    use_effect(use_reactive!(|value| {
        if parse_number(&text.peek()) != Some(value) {
            text.set(show(value));
        }
    }));
    let ok = parse_number(&text()).is_some_and(fits);
    let range = crate::i18n::t("controls.number_range")
        .replace("{min}", &show(min))
        .replace("{max}", &show(max));
    rsx! {
        div { class: "lm-setting lm-setting-static lm-number-row",
            // Leaving the field with something that isn't allowed puts the
            // current value back, so the field never shows a number the
            // form won't save.
            onfocusout: move |_| if !parse_number(&text.peek()).is_some_and(fits) { text.set(show(value)) },
            div { class: "lm-number-line",
                crate::focus::TextField { id, label, value: text(), maxlength: Some(12),
                    oninput: move |v: String| {
                        if let Some(n) = parse_number(&v).filter(|n| fits(*n)) {
                            onchange.call(n);
                        }
                        text.set(v);
                    } }
                if let Some(u) = unit { span { class: "lm-number-unit", "{u}" } }
            }
            if !ok { div { class: "lm-form-error", role: "alert", "{range}" } }
            if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
        }
    }
}

/// An on/off list of providers (metadata downloaders, image sources) where
/// the order can matter: each row has a switch, and with `ordered` also Move
/// up and Move down buttons. Rows are
/// `lumara_core::admin::libraries::Choice`.
#[component]
pub fn OrderedSwitchList(
    id: String,
    label: String,
    rows: Vec<lumara_core::admin::libraries::Choice>,
    #[props(default)] help: Option<String>,
    #[props(default = true)] ordered: bool,
    onchange: EventHandler<Vec<lumara_core::admin::libraries::Choice>>,
) -> Element {
    let t = crate::i18n::t;
    let last = rows.len().saturating_sub(1);
    let movable = ordered && rows.len() > 1;
    // Without an order, plain switch rows match every other switch on the
    // page (switch on the right). Ordered lists put it on the left so the
    // move buttons can sit on the right.
    if !ordered {
        return rsx! {
            div { class: "lm-setting lm-setting-static lm-ordered-list",
                div { class: "lm-setting-label", "{label}" }
                if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
            }
            for (i, row) in rows.iter().enumerate() {
                {
                    let flip = rows.clone();
                    rsx! {
                        SwitchRow { key: "{row.name}", id: format!("{id}-{i}"), label: row.name.clone(), on: row.on,
                            onchange: move |v: bool| { let mut r = flip.clone(); r[i].on = v; onchange.call(r); } }
                    }
                }
            }
        };
    }
    rsx! {
        div { class: "lm-setting lm-setting-static lm-ordered-list",
            div { class: "lm-setting-label", "{label}" }
            if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
            div { role: "list",
                for (i, row) in rows.iter().enumerate() {
                    {
                        let (flip, up, down) = (rows.clone(), rows.clone(), rows.clone());
                        rsx! {
                            div { key: "{row.name}", class: "lm-ordered-row", role: "listitem",
                                Focusable { id: format!("{id}-{i}"), class: "lm-ordered-switch", role: "switch", pressed: row.on,
                                    label: row.name.clone(),
                                    onactivate: move |_| { let mut r = flip.clone(); r[i].on = !r[i].on; onchange.call(r); },
                                    span { class: "lm-switch", "data-on": if row.on { "true" } else { "false" }, "aria-hidden": "true" }
                                    span { class: "lm-ordered-name", "{row.name}" }
                                }
                                if movable {
                                    Focusable { id: format!("{id}-{i}-up"), class: "lm-icon-button lm-ordered-move",
                                        label: t("controls.move_up").replace("{name}", &row.name),
                                        tooltip: t("controls.move_up_short").to_string(),
                                        onactivate: move |_| if i > 0 { let mut r = up.clone(); r.swap(i, i - 1); onchange.call(r); },
                                        span { class: if i == 0 { "lm-ordered-dim" } else { "" }, IconView { icon: Icon::ChevronUp } }
                                    }
                                    Focusable { id: format!("{id}-{i}-down"), class: "lm-icon-button lm-ordered-move",
                                        label: t("controls.move_down").replace("{name}", &row.name),
                                        tooltip: t("controls.move_down_short").to_string(),
                                        onactivate: move |_| if i < last { let mut r = down.clone(); r.swap(i, i + 1); onchange.call(r); },
                                        span { class: if i == last { "lm-ordered-dim" } else { "" }, IconView { icon: Icon::ChevronDown } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The bar that floats at the bottom while a form has unsaved changes:
/// "Unsaved changes", Save changes, Discard. `blocked` turns Save off, with
/// `note` saying why (a port out of range, a missing certificate).
#[component]
pub fn SaveBar(
    id: String,
    busy: bool,
    #[props(default)] blocked: bool,
    #[props(default)] note: Option<String>,
    onsave: EventHandler<()>,
    ondiscard: EventHandler<()>,
) -> Element {
    let t = crate::i18n::t;
    let text = note.unwrap_or_else(|| t("admin.unsaved").to_string());
    rsx! {
        div { class: "lm-admin-savebar lm-glass", role: "region", "aria-label": "{t(\"admin.unsaved\")}",
            span { class: "lm-admin-savebar-text", "data-blocked": if blocked { "true" } else { "false" }, "{text}" }
            crate::components::Button { id: format!("{id}-save"), primary: true, disabled: busy || blocked,
                label: t("admin.save_changes").to_string(), onactivate: move |_| onsave.call(()) }
            crate::components::Button { id: format!("{id}-discard"), disabled: busy, label: t("admin.discard").to_string(),
                onactivate: move |_| ondiscard.call(()) }
        }
    }
}
