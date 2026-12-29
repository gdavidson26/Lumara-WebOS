//! Settings blocks listing the titles on one of the viewer's Companion lists
//! (Hidden, Spoiler Guard) with a button to take each one off. Both lists
//! are kept on the user's server, so this shows the same on every device.
//! Rendered only when the server has the Companion plugin.

use dioxus::prelude::*;
use lumara_core::companion::{SCOPE_RESUME, UserList};

use crate::companion::use_companion;
use crate::components::Button;
use crate::i18n::t;

/// The titles on `list`, each with a remove button.
#[component]
pub fn TitleList(list: UserList) -> Element {
    let companion = use_companion();
    if !*companion.available.read() {
        return rsx! {};
    }
    let (signal, title_key, help_key, empty_key, remove_key) = match list {
        UserList::Spoiler => (
            companion.spoiler,
            "lists.spoiler.title",
            "lists.spoiler.help",
            "lists.spoiler.empty",
            "lists.spoiler.remove",
        ),
        // Bookmarks are listed on each title's page, not here.
        UserList::Hidden | UserList::Bookmarks => (
            companion.hidden,
            "lists.hidden.title",
            "lists.hidden.help",
            "lists.hidden.empty",
            "lists.hidden.remove",
        ),
    };
    let items = signal.read().items.clone();
    rsx! {
        section { class: "lm-title-list", "aria-label": "{t(title_key)}",
            h4 { class: "lm-setting-label", "{t(title_key)}" }
            p { class: "lm-setting-help", "{t(help_key)}" }
            if items.is_empty() {
                p { class: "lm-hint", "{t(empty_key)}" }
            }
            for item in items {
                {
                    let (id, name) = (item.id.clone(), item.name.clone());
                    let shown = if name.is_empty() { t("lists.untitled").to_string() } else { name.clone() };
                    // Entries removed only from Continue watching say so, and
                    // their button puts them back there (not "hide everywhere").
                    let resume_only = item.scope == SCOPE_RESUME;
                    let button = t(if resume_only { "lists.hidden.restore" } else { remove_key }).to_string();
                    rsx! {
                        div { key: "{item.id}", class: "lm-title-list-row",
                            span { class: "lm-title-list-name",
                                "{shown}"
                                if resume_only { span { class: "lm-title-list-scope", "{t(\"lists.hidden.resume_only\")}" } }
                            }
                            Button { id: format!("{}-{}", list.path_name(), item.id), label: button,
                                onactivate: move |_| {
                                    match list {
                                        UserList::Spoiler => { companion.toggle_spoiler(&id, &name); }
                                        _ if resume_only => companion.restore_to_resume(&[id.as_str()]),
                                        _ => { companion.toggle_hidden(&id, &name); }
                                    }
                                } }
                        }
                    }
                }
            }
        }
    }
}
