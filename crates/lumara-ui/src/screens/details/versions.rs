//! The version choice on a title that comes as several files (a 4K and a
//! 1080p copy, a theatrical and an extended cut). The choice holds for this
//! visit: Play, Resume and "From the beginning" use it, and so does playing
//! the title from anywhere else until the app is closed.

use dioxus::prelude::*;
use lumara_core::model::{MediaItem, Version};

use super::facts::file_size;
use crate::components::{Dialog, DialogAction};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::queue::use_play_queue;

const SCOPE: &str = "versions";

#[component]
pub fn VersionPicker(item: MediaItem) -> Element {
    let queue = use_play_queue();
    let mut open = use_signal(|| false);
    // Re-read when a choice is made (the queue's map isn't a signal we
    // subscribe to here).
    let mut chosen = use_signal(|| queue.version_for(&item.id));
    if item.versions.len() < 2 {
        return rsx! {};
    }
    // Without a choice the server plays its first version.
    let current = chosen()
        .and_then(|id| item.versions.iter().find(|v| v.id == id).cloned())
        .unwrap_or_else(|| item.versions[0].clone());
    let label = t("details.version").replace("{name}", &version_name(&current));
    rsx! {
        div { class: "lm-version-line",
            Focusable { id: "details-version", class: "lm-select", label: label.clone(), current: open(),
                onactivate: move |_| open.set(true),
                span { "{label}" }
                span { class: "lm-select-caret", "aria-hidden": "true" }
            }
        }
        if open() {
            Dialog { scope: SCOPE.to_string(), title: t("details.version_title").to_string(),
                initial: Some(format!("version-{}", current.id)), onclose: move |_| open.set(false),
                for v in item.versions.iter() {
                    {
                        let (item_id, source_id) = (item.id.clone(), v.id.clone());
                        rsx! {
                            DialogAction { key: "{v.id}", id: format!("version-{}", v.id), group: SCOPE.to_string(), icon: Icon::Play,
                                label: version_name(v), detail: version_detail(v), checked: v.id == current.id,
                                onactivate: move |_| {
                                    queue.choose_version(&item_id, &source_id);
                                    chosen.set(Some(source_id.clone()));
                                    open.set(false);
                                } }
                        }
                    }
                }
            }
        }
    }
}

/// The server's name, or the resolution when it has none.
fn version_name(v: &Version) -> String {
    if !v.name.trim().is_empty() {
        return v.name.clone();
    }
    v.height
        .map(|h| format!("{h}p"))
        .unwrap_or_else(|| t("details.version_unnamed").to_string())
}

/// "1080p · 3.2 GB": resolution (when the name doesn't already say it) and size.
fn version_detail(v: &Version) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(h) = v.height {
        let res = format!("{h}p");
        if !v.name.contains(&res) {
            parts.push(res);
        }
    }
    if let Some(s) = v.size {
        parts.push(file_size(s));
    }
    (!parts.is_empty()).then(|| parts.join(" \u{00b7} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(name: &str, height: Option<u32>, size: Option<u64>) -> Version {
        Version {
            id: "x".into(),
            name: name.into(),
            size,
            height,
        }
    }

    #[test]
    fn names_and_details() {
        assert_eq!(
            version_name(&v("Director's Cut", Some(1080), None)),
            "Director's Cut"
        );
        assert_eq!(version_name(&v("", Some(2160), None)), "2160p");
        assert_eq!(version_detail(&v("1080p", Some(1080), None)), None);
        assert_eq!(
            version_detail(&v("Extended", Some(720), None)),
            Some("720p".to_string())
        );
    }
}
