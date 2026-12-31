//! Which web app opens at the server's address.

use dioxus::prelude::*;
use lumara_core::admin::companion::{WebMode, WebSettings};

use super::use_form;
use crate::controls::SwitchRow;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};

/// The choices: id, mode, name and what people will see.
const MODES: [(&str, WebMode, &str, &str); 3] = [
    (
        "companion-mode-off",
        WebMode::Off,
        "companion.mode_off",
        "companion.mode_off_help",
    ),
    (
        "companion-mode-side",
        WebMode::SideBySide,
        "companion.mode_side",
        "companion.mode_side_help",
    ),
    (
        "companion-mode-replace",
        WebMode::Replace,
        "companion.mode_replace",
        "companion.mode_replace_help",
    ),
];

/// The web app part.
#[component]
pub(super) fn WebApp() -> Element {
    let form = use_form::<WebSettings>(
        "Web/Settings",
        |s| WebSettings {
            web_mode: s.web_mode,
            show_stock_button: s.show_stock_button,
        },
        |s, v| {
            s.web_mode = v.web_mode;
            s.show_stock_button = v.show_stock_button;
        },
    );
    let edit = form.edit();
    let Some(d) = form.now() else {
        return rsx! {};
    };
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            h2 { class: "lm-row-title", "{t(\"companion.web\")}" }
            p { class: "lm-setting-help", "{t(\"companion.web_intro\")}" }
            div { class: "lm-mode-list", role: "radiogroup", "aria-label": "{t(\"companion.web\")}",
                for (id, mode, name, help) in MODES {
                    Focusable { key: "{id}", id: id.to_string(), group: "companion-modes".to_string(), class: "lm-mode",
                        role: "radio", current: d.web_mode == mode, label: format!("{}. {}", t(name), t(help)),
                        onactivate: move |_| edit.call(Box::new(move |d| d.web_mode = mode)),
                        // A small drawing of the browser: whose app fills it.
                        span { class: "lm-mode-art", "data-mode": "{id}", "aria-hidden": "true",
                            span { class: "lm-mode-app" }
                            span { class: "lm-mode-lumara" }
                        }
                        span { class: "lm-mode-text",
                            strong { "{t(name)}" }
                            span { class: "lm-setting-help", "{t(help)}" }
                        }
                        span { class: "lm-mode-check", "aria-hidden": "true",
                            if d.web_mode == mode { IconView { icon: Icon::Check } }
                        }
                    }
                }
            }
            if d.web_mode != WebMode::Off {
                SwitchRow { id: "companion-stock-button", label: t("companion.stock_button").to_string(), on: d.show_stock_button,
                    help: Some(t("companion.stock_button_help").to_string()),
                    onchange: move |on| edit.call(Box::new(move |d: &mut WebSettings| d.show_stock_button = on)) }
            }
            {form.footer("companion-web", None)}
        }
    }
}
