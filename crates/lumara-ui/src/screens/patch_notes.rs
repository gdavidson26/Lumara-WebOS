//! Patch notes, on a screen of Lumara's own: what changed in each version of
//! this app (`WhatsNew`), and what a version that isn't installed yet
//! would bring (`UpdateNotes`). Reached from the notifications, and from
//! Settings > About.
//!
//! The first is built into the app (`crate::whats_new`), so it needs no
//! request. The second asks the person's own server for what its plugin
//! catalogue says. Opening it is asking for it, so it doesn't depend on the
//! automatic checks being on (CLAUDE.md §10a).

use dioxus::prelude::*;
use lumara_core::http::Method;
use lumara_core::patch_notes::{NoteGroup, NoteSection, parse_sections};
use lumara_core::updates::{Channel, PluginUpdate, Release};

use crate::app::{Route, use_initial_focus};
use crate::components::Button;
use crate::fault::screens::Loading;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::reading::ReadingPane;
use crate::screens::about::plugin_version;
use crate::session::use_connection;
use crate::time::{DateStyle, date_text, days_from_civil};

/// In place of a version: whichever is newest.
pub const NEWEST: &str = "newest";
/// Most versions to pick from at once, so the notes stay in view on a TV.
const TABS: usize = 8;

/// The notes of the newest version.
pub fn newest_notes() -> Route {
    Route::WhatsNew {
        version: NEWEST.to_string(),
    }
}

/// Which of `all` versions get a tab: the newest ones, and the open one.
fn tabs(all: usize, open: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..all.min(TABS)).collect();
    if open >= TABS && open < all {
        out.pop();
        out.push(open);
    }
    out
}

/// Focus id of a version's tab.
fn version_tab(id: &str) -> String {
    format!("notes-version-{id}")
}

/// Back to where the notes were opened from. The remote's Back does the same;
/// a pointer needs something to press.
#[component]
fn BackButton() -> Element {
    rsx! {
        div { class: "lm-notes-back",
            Button { id: "notes-back", group: "notes-head".to_string(), icon: Icon::Back, label: t("common.back").to_string(),
                onactivate: move |_| {
                    let nav = navigator();
                    if nav.can_go_back() { crate::app::go_back(); } else { nav.replace(Route::Home {}); }
                }
            }
        }
    }
}

/// The heading over a group of notes.
fn group_name(g: &NoteGroup) -> String {
    match g {
        NoteGroup::Features => t("notes.features").to_string(),
        NoteGroup::Improvements => t("notes.improvements").to_string(),
        NoteGroup::Fixes => t("notes.fixes").to_string(),
        NoteGroup::Other(name) => name.clone(),
    }
}

/// The notes themselves. Drawn as text only: an update's notes come from
/// whoever runs the plugin repository.
#[component]
fn NotesText(sections: Vec<NoteSection>) -> Element {
    rsx! {
        for (n, s) in sections.iter().enumerate() {
            h2 { key: "h{n}", "{group_name(&s.group)}" }
            ul {
                for (i, note) in s.notes.iter().enumerate() {
                    li { key: "{i}",
                        if !note.area.is_empty() { strong { "{note.area}: " } }
                        "{note.text}"
                    }
                }
            }
        }
    }
}

/// What changed in one version of this Lumara, with the others a tab away.
#[component]
pub fn WhatsNew(version: String) -> Element {
    let versions = use_hook(crate::whats_new::versions);
    // A version that's no longer listed gives way to the newest.
    let asked = versions.iter().position(|v| v.id == version).unwrap_or(0);
    let first = use_hook(|| asked);
    let mut open = use_signal(|| first);
    // On the version, so it's clear which notes these are; Down reads them.
    let start = match versions.get(first) {
        Some(v) if versions.len() > 1 => version_tab(&v.id),
        _ => "notes-text".to_string(),
    };
    use_initial_focus(start);
    let Some(shown) = versions.get(open()).cloned() else {
        return rsx! {
            section { class: "lm-form lm-glass lm-notes",
                BackButton {}
                h1 { "{t(\"notes.title\")}" }
                p { class: "lm-empty", "{t(\"notes.none\")}" }
            }
        };
    };
    let released = shown
        .release
        .date
        .map(|(y, m, d)| date_text(days_from_civil(y, m, d), DateStyle::Long));
    // The tabs stay as they were on opening while others are looked at.
    let tabs = tabs(versions.len(), first);
    rsx! {
        section { class: "lm-form lm-glass lm-notes", "aria-label": "{t(\"notes.title\")}",
            BackButton {}
            header { class: "lm-page-head",
                h1 { "{shown.name}" }
                if let Some(day) = released { span { class: "lm-count", "{day}" } }
            }
            if tabs.len() > 1 {
                div { class: "lm-notes-versions", role: "tablist", "aria-label": "{t(\"notes.versions\")}",
                    for (i, v) in tabs.into_iter().filter_map(|i| Some((i, versions.get(i)?))) {
                        Focusable { key: "{v.id}", id: version_tab(&v.id), group: "notes-versions".to_string(),
                            class: "lm-nav-item", role: "tab", current: i == open(), label: v.name.clone(),
                            onactivate: move |_| open.set(i),
                            "{v.id}"
                        }
                    }
                }
            }
            // Another version is another text: start it at its top.
            for i in [open()] {
                ReadingPane { key: "{i}", id: "notes-text", class: "lm-notes-text", prose: true,
                    label: t("notes.label").replace("{v}", &shown.name),
                    NotesText { sections: shown.release.sections.clone() }
                }
            }
        }
    }
}

/// A version that isn't installed yet, or was the last to be found.
#[derive(Clone, PartialEq)]
struct Newest {
    /// "Lumara Companion 1.2.1", "Lumara 1.2.1".
    title: String,
    version: String,
    /// Whether it's here already, and if not, who can install it and how.
    status: &'static str,
    notes: String,
    /// The person reading can install it from Settings > About.
    can_install: bool,
}

/// The newest version of the app itself, from its page on GitHub.
fn from_release(r: Release) -> Newest {
    Newest {
        title: t("notes.app_title").replace("{v}", &r.version),
        status: if crate::screens::about_updates::newer(&r) {
            t("updates.how_lg")
        } else {
            t("notes.have")
        },
        version: r.version,
        notes: r.notes,
        can_install: false,
    }
}

/// The newest version of the plugin, from the server's catalogue.
fn from_catalogue(u: PluginUpdate, admin: bool) -> Newest {
    let version = u
        .latest
        .as_deref()
        .map(|v| plugin_version(v).0)
        .unwrap_or_default();
    Newest {
        title: t("notes.update_title").replace("{v}", &version),
        version,
        status: match (u.update_available, admin, u.auto_update) {
            (false, _, _) => t("notes.installed"),
            (true, _, true) => t("notes.auto"),
            (true, true, false) => t("notes.can_install"),
            (true, false, false) => t("updates.ask_admin"),
        },
        notes: u.notes.unwrap_or_default(),
        can_install: admin && u.update_available,
    }
}

/// What the newest version of the Companion plugin (and with it Lumara Web),
/// or of the LG app, would change, before it's installed.
#[component]
pub fn UpdateNotes() -> Element {
    let conn = use_connection();
    let nav = navigator();
    let channel = crate::screens::about_updates::update_channel(crate::state::use_app().platform());
    let found = use_resource(move || async move {
        if let Channel::GitHub(repo) = channel {
            return crate::release_check::newest(repo)
                .await
                .ok()
                .map(from_release);
        }
        let admin = *conn.admin.read();
        let server = conn.server()?;
        let body = server
            .companion_call(Method::Get, "Updates", None)
            .await
            .ok()?;
        PluginUpdate::parse(&body)
            .ok()
            .map(|u| from_catalogue(u, admin))
    });
    let state = found.read().clone();
    use_initial_focus("notes-about");
    rsx! {
        section { class: "lm-form lm-glass lm-notes",
            BackButton {}
            match state {
                None => rsx! { h1 { "{t(\"updates.title\")}" } Loading {} },
                Some(None) => rsx! {
                    h1 { "{t(\"updates.title\")}" }
                    p { class: "lm-empty", "{t(\"updates.failed\")}" }
                },
                Some(Some(u)) => {
                    let sections = parse_sections(&u.notes);
                    rsx! {
                        h1 { "{u.title}" }
                        p { class: "lm-setting-help", role: "status", "{u.status}" }
                        div { class: "lm-form-actions",
                            Button { id: "notes-about", label: t("notes.open_about").to_string(), primary: u.can_install,
                                onactivate: move |_| { nav.push(Route::Settings { section: "about".to_string() }); } }
                        }
                        if sections.is_empty() {
                            p { class: "lm-empty", "{t(\"notes.none_sent\")}" }
                        } else {
                            ReadingPane { id: "notes-text", class: "lm-notes-text", prose: true,
                                label: t("notes.label").replace("{v}", &u.version),
                                NotesText { sections }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_version_always_has_a_tab() {
        assert_eq!(tabs(2, 0), [0, 1]);
        assert_eq!(tabs(40, 3), (0..8).collect::<Vec<_>>());
        assert_eq!(tabs(40, 20), [0, 1, 2, 3, 4, 5, 6, 20]);
        assert_eq!(tabs(0, 0), [0usize; 0]);
    }
}
