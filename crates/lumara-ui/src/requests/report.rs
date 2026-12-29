//! "Report a problem": what kind of problem, then a short description. The
//! report goes to Seerr's issue list as the person, where the server admin
//! sees it (and Lumara's Requests screen shows its replies).

use dioxus::prelude::*;
use lumara_core::requests::{ISSUE_TYPES, MAX_ISSUE_TEXT, NewIssue};

use super::{gateway, use_requests};
use crate::components::{Button, Dialog, DialogAction};
use crate::focus::TextField;
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::use_connection;

/// What the report is about.
#[derive(Debug, Clone, PartialEq)]
pub enum ReportTarget {
    /// A library film, show, season or episode (the plugin works out the
    /// title, season and episode).
    Item {
        /// Jellyfin item id.
        id: String,
        /// Shown in the dialog title.
        name: String,
    },
    /// A title from Seerr.
    Title {
        /// "movie" or "tv".
        media_type: String,
        /// TMDB id.
        tmdb_id: u64,
        /// Shown in the dialog title.
        name: String,
    },
}

impl ReportTarget {
    fn name(&self) -> &str {
        match self {
            ReportTarget::Item { name, .. } | ReportTarget::Title { name, .. } => name,
        }
    }
}

fn type_label(kind: &str) -> &'static str {
    t(&format!("requests.issue.type.{kind}"))
}

fn type_icon(kind: &str) -> Icon {
    match kind {
        "video" => Icon::Tv,
        "audio" => Icon::Audio,
        "subtitles" => Icon::Subtitles,
        _ => Icon::Flag,
    }
}

/// The two-step report dialog.
#[component]
pub fn ReportDialog(target: ReportTarget, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let mut kind = use_signal(|| None::<&'static str>);
    let mut text = use_signal(String::new);
    let mut sending = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let heading = t("requests.issue.title").replace("{title}", target.name());
    let send_target = target.clone();
    let send = move |_| {
        let Some(k) = *kind.peek() else { return };
        let message = text.peek().trim().to_string();
        if message.is_empty() {
            error.set(Some(t("requests.issue.empty").to_string()));
            return;
        }
        if *sending.peek() {
            return;
        }
        let mut issue = NewIssue {
            kind: k.to_string(),
            message,
            ..Default::default()
        };
        match &send_target {
            ReportTarget::Item { id, .. } => issue.item_id = Some(id.clone()),
            ReportTarget::Title {
                media_type,
                tmdb_id,
                ..
            } => {
                issue.media_type = Some(media_type.clone());
                issue.tmdb_id = Some(*tmdb_id);
            }
        }
        sending.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let result = gateway(&server).report(&issue).await;
            sending.set(false);
            match result {
                Ok(r) if r.ok => {
                    actions.flash(t("requests.issue.sent").to_string());
                    requests.changed();
                    onclose.call(());
                }
                Ok(r) => error.set(Some(r.message)),
                Err(_) => error.set(Some(t("requests.failed").to_string())),
            }
        });
    };
    let chosen = kind();
    rsx! {
        Dialog { scope: "report".to_string(), title: heading, initial: format!("report-{}", ISSUE_TYPES[0]), onclose: move |_| onclose.call(()),
            onback: if chosen.is_some() { Some(EventHandler::new(move |_| kind.set(None))) } else { None },
            div { class: "lm-dialog-body",
                match chosen {
                    None => rsx! {
                        p { class: "lm-hint", "{t(\"requests.issue.pick\")}" }
                        for k in ISSUE_TYPES {
                            DialogAction { key: "{k}", id: format!("report-{k}"), group: "report-types".to_string(),
                                icon: type_icon(k), label: type_label(k).to_string(),
                                onactivate: move |_| { kind.set(Some(k)); crate::item_actions::focus_soon("report-text"); } }
                        }
                    },
                    Some(k) => rsx! {
                        p { class: "lm-hint", "{type_label(k)}" }
                        TextField { id: "report-text", label: t("requests.issue.describe").to_string(), value: text(),
                            group: Some("report-form".to_string()), multiline: true, maxlength: Some(MAX_ISSUE_TEXT as u32),
                            placeholder: t("requests.issue.placeholder").to_string(),
                            oninput: move |v| { text.set(v); error.set(None); } }
                        if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
                        div { class: "lm-form-actions",
                            Button { id: "report-send", group: Some("report-form".to_string()), primary: true, disabled: sending(),
                                label: t(if sending() { "requests.dialog.sending" } else { "requests.issue.send" }).to_string(),
                                onactivate: send }
                        }
                    },
                }
            }
        }
    }
}
