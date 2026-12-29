//! The server's activity log, newest first, a page at a time.

use dioxus::prelude::*;
use lumara_core::admin::{ActivityEntry, Severity};

use crate::components::Button;
use crate::i18n::t;
use crate::session::use_connection;
use crate::time::local_when;

/// Activity entries per page.
const PAGE: u32 = 50;

/// The Activity tab.
#[component]
pub(super) fn Activity() -> Element {
    let conn = use_connection();
    let mut entries = use_signal(Vec::<ActivityEntry>::new);
    let mut total = use_signal(|| 0u32);
    let mut loading = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let mut load_more = move || {
        if *loading.peek() {
            return;
        }
        loading.set(true);
        let start = entries.peek().len() as u32;
        spawn(async move {
            match conn.server() {
                Some(server) => match server.activity(start, PAGE).await {
                    Ok(page) => {
                        total.set(page.total);
                        entries.write().extend(page.entries);
                    }
                    Err(_) => failed.set(true),
                },
                None => failed.set(true),
            }
            loading.set(false);
        });
    };
    use_hook(load_more);
    let list = entries.read().clone();
    let more = (list.len() as u32) < total();
    rsx! {
        if failed() { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } }
        div { class: "lm-admin-activity", role: "list",
            for e in list {
                ActivityRow { key: "{e.id}", entry: e.clone() }
            }
        }
        if loading() { crate::fault::screens::Loading { } }
        if more && !loading() {
            div { class: "lm-form-actions",
                Button { id: "admin-activity-more", label: t("admin.more").to_string(), onactivate: move |_| load_more() }
            }
        }
    }
}

/// One activity line: time, what happened and any detail. Also used by the
/// Overview's recent activity.
#[component]
pub(super) fn ActivityRow(entry: ActivityEntry) -> Element {
    let e = entry;
    rsx! {
        div { class: "lm-activity-row", role: "listitem", "data-severity": severity_attr(e.severity),
            span { class: "lm-activity-when", "{local_when(&e.date)}" }
            div { class: "lm-activity-body",
                p { class: "lm-activity-name", "{e.name}" }
                if !e.detail.is_empty() { p { class: "lm-activity-detail", "{e.detail}" } }
            }
        }
    }
}

fn severity_attr(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}
