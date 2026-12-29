//! The notifications list behind the bell in the top bar: newest first, each
//! one opening what it's about. Opening the screen marks them seen; "Clear"
//! empties the list. What shows up is chosen in Settings > Notifications.
//! "What's new in Lumara" is always there, update or not.

use dioxus::prelude::*;
use lumara_core::notify::{Notice, NoticeKind, NoticeTarget};

use crate::app::{Route, use_initial_focus};
use crate::components::Button;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::notices::use_notices;
use crate::screens::patch_notes::newest_notes;

/// Where a notification leads. `version` is the one it's about, for an update.
fn route_for(target: &NoticeTarget, version: Option<String>) -> Route {
    match target {
        NoticeTarget::Item(id) => Route::Details { id: id.clone() },
        NoticeTarget::Title(media, tmdb) => Route::RequestTitle {
            media: media.clone(),
            tmdb: *tmdb,
        },
        NoticeTarget::Requests => Route::Requests {
            tab: "requests".to_string(),
        },
        NoticeTarget::Server => Route::Admin {},
        NoticeTarget::WhatsNew => {
            version.map_or_else(newest_notes, |version| Route::WhatsNew { version })
        }
        NoticeTarget::Update => Route::UpdateNotes {},
    }
}

/// The notifications screen.
#[component]
pub fn Notices() -> Element {
    let notices = use_notices();
    let nav = navigator();
    // On the newest one, ready to open; the list is why people come here.
    let newest = use_hook(|| {
        let list = notices.list.peek();
        list.first()
            .map_or(String::new(), |n| format!("notice-{}", n.id))
    });
    use_initial_focus(newest);
    // Seen once on screen, including ones that arrive while it's open.
    use_effect(move || {
        let _ = notices.list.read();
        notices.mark_all_read();
    });
    let list: Vec<Notice> = notices.list.read().clone();
    rsx! {
        section { class: "lm-form lm-glass lm-notices",
            header { class: "lm-page-head lm-notices-head",
                h1 { "{t(\"notices.title\")}" }
                div { class: "lm-notices-actions",
                    Button { id: "notices-whats-new", group: "notices-head".to_string(), label: t("notes.title").to_string(),
                        onactivate: move |_| { nav.push(newest_notes()); } }
                    if !list.is_empty() {
                        Button { group: "notices-head".to_string(), id: "notices-clear", label: t("notices.clear").to_string(),
                            onactivate: move |_| notices.clear() }
                    }
                }
            }
            if list.is_empty() {
                p { class: "lm-empty", "{t(\"notices.none\")}" }
                p { class: "lm-setting-help", "{t(\"notices.none_help\")}" }
            }
            ul { class: "lm-plain-list", role: "list",
                for n in list {
                    li { key: "{n.id}", class: "lm-notice-item",
                        {
                            // Worked out anew: one written before builds had
                            // numbers gets its number too.
                            let update = crate::whats_new::from_notice(&n.id);
                            let text = update.as_ref().map_or_else(|| n.text.clone(), |v| v.updated.clone());
                            let route = n.target.as_ref().map(|t| route_for(t, update.map(|v| v.id)));
                            let when = crate::time::local_clock(n.at);
                            let day = crate::time::local_day(n.at);
                            rsx! {
                                Focusable { id: format!("notice-{}", n.id), group: "notices".to_string(),
                                    class: "lm-plain-row lm-notice-row", role: if route.is_some() { "link" } else { "button" },
                                    onactivate: move |_| if let Some(r) = &route { nav.push(r.clone()); },
                                    span { class: "lm-notice-mark", "data-kind": if n.kind == NoticeKind::Update { "update" }, IconView { icon: mark(n.kind) } }
                                    span { class: "lm-plain-main", "{text}" }
                                    span { class: "lm-plain-detail", "{day} {when}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The picture that starts a line, so the kinds can be told apart at a glance.
fn mark(kind: NoticeKind) -> Icon {
    match kind {
        NoticeKind::NewMedia => Icon::Film,
        NoticeKind::Request => Icon::Inbox,
        NoticeKind::Message => Icon::Bell,
        NoticeKind::Admin => Icon::Server,
        NoticeKind::Update => Icon::Download,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_lead_somewhere_sensible() {
        assert_eq!(
            route_for(&NoticeTarget::Item("x".into()), None),
            Route::Details { id: "x".into() }
        );
        assert_eq!(
            route_for(&NoticeTarget::Title("movie".into(), 603), None),
            Route::RequestTitle {
                media: "movie".into(),
                tmdb: 603
            }
        );
        assert_eq!(route_for(&NoticeTarget::Server, None), Route::Admin {});
        assert_eq!(
            route_for(&NoticeTarget::WhatsNew, Some("1.0.1".into())),
            Route::WhatsNew {
                version: "1.0.1".into()
            }
        );
        assert_eq!(route_for(&NoticeTarget::WhatsNew, None), newest_notes());
        assert_eq!(
            route_for(&NoticeTarget::Update, None),
            Route::UpdateNotes {}
        );
    }
}
