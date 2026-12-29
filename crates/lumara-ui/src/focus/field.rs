//! Text input that takes part in D-pad navigation.

use dioxus::prelude::*;

use super::use_focus;

/// A text field that takes part in D-pad navigation.
///
/// Up/Down move focus away as usual; Left/Right move the caret and Backspace
/// deletes, because the global handler checks
/// [`super::FocusManager::current_is_text_input`]. On TVs, focusing the field
/// opens the system's on-screen keyboard. Enter calls `onsubmit` (in a
/// `multiline` field Enter starts a new line instead).
///
/// `group` puts the field in a focus group, which a [`crate::components::Dialog`]
/// needs so arrow keys can reach it while the dialog holds focus.
#[component]
pub fn TextField(
    id: String,
    label: String,
    value: String,
    #[props(default)] placeholder: String,
    #[props(default = "text".to_string())] kind: String,
    #[props(default)] autocomplete: String,
    #[props(default)] group: Option<String>,
    #[props(default)] multiline: bool,
    #[props(default)] maxlength: Option<u32>,
    oninput: EventHandler<String>,
    #[props(default)] onsubmit: Option<EventHandler<()>>,
) -> Element {
    let focus = use_focus();
    let reg_id = id.clone();
    let drop_id = id.clone();
    let focus_for_drop = focus.clone();
    use_drop(move || focus_for_drop.unregister(&drop_id));
    let f2 = focus.clone();
    let focus_id = id.clone();
    let max = maxlength.map(|m| m.to_string());
    let auto = if autocomplete.is_empty() {
        "off".to_string()
    } else {
        autocomplete.clone()
    };
    rsx! {
        label { class: "lm-field",
            span { class: "lm-field-label", "{label}" }
            if multiline {
                textarea {
                    class: "lm-focusable lm-field-input lm-field-multiline",
                    "data-focus-id": "{id}",
                    value: "{value}",
                    placeholder: "{placeholder}",
                    rows: "4",
                    maxlength: max,
                    onmounted: move |evt: MountedEvent| {
                        focus.register(reg_id.clone(), group.clone(), evt.data(), true);
                    },
                    onfocus: move |_| f2.did_focus(&focus_id),
                    oninput: move |evt: FormEvent| oninput.call(evt.value()),
                }
            } else {
                input {
                    class: "lm-focusable lm-field-input",
                    "data-focus-id": "{id}",
                    r#type: "{kind}",
                    value: "{value}",
                    placeholder: "{placeholder}",
                    autocomplete: "{auto}",
                    maxlength: max,
                    spellcheck: "false",
                    "autocapitalize": "off",
                    onmounted: move |evt: MountedEvent| {
                        focus.register(reg_id.clone(), group.clone(), evt.data(), true);
                    },
                    onfocus: move |_| f2.did_focus(&focus_id),
                    oninput: move |evt: FormEvent| oninput.call(evt.value()),
                    onkeydown: move |evt: KeyboardEvent| {
                        if evt.key().to_string() == "Enter"
                            && let Some(h) = &onsubmit
                        {
                            evt.prevent_default();
                            h.call(());
                        }
                    },
                }
            }
        }
    }
}
