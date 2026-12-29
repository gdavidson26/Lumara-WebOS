//! The accent color in Settings: the current color as a circle with its name,
//! and the menu of colors it opens.
//!
//! The same on every device. With a remote, OK on the row opens the menu and
//! the arrows move through the grid; with a mouse or a finger, the circle does.
//! It used to be a line of circles inside the row, which had no room for more
//! than seven colors and no names on them.

use dioxus::prelude::*;

use crate::components::Dialog;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};

/// The name of an accent color ("Pink"), or the value itself for a color this
/// version doesn't offer (set elsewhere).
pub fn color_name(hex: &str) -> String {
    let key = format!(
        "settings.appearance.accent.{}",
        hex.trim_start_matches('#').to_ascii_lowercase()
    );
    if crate::i18n::has(&key) {
        t(&key).to_string()
    } else {
        hex.to_uppercase()
    }
}

/// The current color inside a settings row: circle, name and a caret that
/// says there's a menu behind it.
#[component]
pub fn ColorValue(value: String) -> Element {
    rsx! {
        span { class: "lm-swatch", style: "background: {value};", "aria-hidden": "true" }
        span { "{color_name(&value)}" }
        span { class: "lm-select-caret", "aria-hidden": "true" }
    }
}

/// The menu: every color as a circle with its name, the current one ticked.
#[component]
pub fn ColorMenu(
    /// The setting's id; names the menu's focus scope.
    id: &'static str,
    title: String,
    colors: &'static [&'static str],
    value: String,
    onpick: EventHandler<String>,
    onclose: EventHandler<()>,
) -> Element {
    let scope = format!("setting-{id}-menu");
    let option = |hex: &str| format!("{scope}-{}", hex.trim_start_matches('#'));
    // A color set elsewhere has no circle here: start at the first one.
    let current = colors.iter().find(|c| c.eq_ignore_ascii_case(&value));
    let start = option(current.or(colors.first()).copied().unwrap_or_default());
    rsx! {
        Dialog { scope: scope.clone(), title: title.clone(), initial: start, onclose: move |_| onclose.call(()),
            div { class: "lm-color-grid", role: "radiogroup", "aria-label": "{title}",
                for &c in colors.iter() {
                    Focusable {
                        key: "{c}",
                        id: option(c),
                        group: scope.clone(),
                        class: "lm-color-option",
                        role: "radio",
                        current: current == Some(&c),
                        label: color_name(c),
                        onactivate: move |_| onpick.call(c.to_string()),
                        span { class: "lm-swatch", style: "background: {c};",
                            if current == Some(&c) { IconView { icon: Icon::Check } }
                        }
                        span { class: "lm-color-name", "{color_name(c)}" }
                    }
                }
            }
        }
    }
}
