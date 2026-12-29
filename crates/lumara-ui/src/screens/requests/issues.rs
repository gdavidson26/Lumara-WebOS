//! The Problems tab: reports people made about films and shows (their own,
//! or everyone's for people Seerr lets see them), with the conversation and,
//! for those who can, "Mark as fixed".

use dioxus::prelude::*;
use lumara_core::requests::{IssueInfo, IssuePage, MAX_ISSUE_TEXT};

use crate::components::{Button, Dialog};
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::requests::cards::PosterArt;
use crate::requests::{asset, gateway, use_requests};
use crate::session::use_connection;

/// The report list.
#[component]
pub fn IssueList() -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let mut filter = use_signal(|| "open");
    let mut pages = use_signal(|| 1u32);
    let mut open = use_signal(|| None::<IssueInfo>);
    let list = use_resource(move || {
        let (f, n) = (filter(), pages());
        let _ = requests.revision.read();
        async move {
            let server = conn.server()?;
            let mut out = IssuePage::default();
            for p in 1..=n {
                let page = gateway(&server).issues(f, p).await.ok()?;
                out.page = p;
                out.total_pages = page.total_pages;
                out.results.extend(page.results);
            }
            Some(out)
        }
    });
    rsx! {
        div { class: "lm-request-filters",
            for f in ["open", "resolved", "all"] {
                Focusable { key: "{f}", id: format!("issue-filter-{f}"), group: "issue-filters".to_string(), class: "lm-chip-toggle",
                    current: filter() == f, onactivate: move |_| { filter.set(f); pages.set(1); },
                    "{filter_label(f)}"
                }
            }
        }
        match list.read().clone() {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"requests.load_failed\")}" } },
            Some(Some(page)) if page.results.is_empty() => rsx! { p { class: "lm-empty", "{t(\"requests.issue.none\")}" } },
            Some(Some(page)) => rsx! {
                ul { class: "lm-req-list",
                    for i in page.results.iter() {
                        IssueRow { key: "{i.id}", issue: i.clone(), onopen: move |x| open.set(Some(x)) }
                    }
                }
                if page.page < page.total_pages {
                    div { class: "lm-grid-more",
                        Button { id: "issue-more", label: t("admin.more").to_string(), onactivate: move |_| pages += 1 }
                    }
                }
            },
        }
        if let Some(i) = open() {
            IssueDialog { issue: i, onclose: move |_| open.set(None) }
        }
    }
}

fn filter_label(f: &str) -> &'static str {
    t(&format!("requests.issue.filter.{f}"))
}

/// "S2 E4" / "Season 2" / "" for a report's place in a show.
fn place(i: &IssueInfo) -> String {
    match (i.season, i.episode) {
        (0, _) => String::new(),
        (s, 0) => t("requests.dialog.season").replace("{n}", &s.to_string()),
        (s, e) => format!("S{s} E{e}"),
    }
}

#[component]
fn IssueRow(issue: IssueInfo, onopen: EventHandler<IssueInfo>) -> Element {
    let conn = use_connection();
    let poster = conn
        .server()
        .as_ref()
        .and_then(|s| asset(s, issue.poster.as_deref()));
    let kind = t(&format!("requests.issue.type.{}", known_kind(&issue.kind)));
    let where_ = place(&issue);
    let summary = [kind.to_string(), where_]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{00b7} ");
    let status = t(if issue.is_open() {
        "requests.issue.open"
    } else {
        "requests.issue.resolved"
    });
    let first = issue
        .comments
        .first()
        .map(|c| c.message.clone())
        .unwrap_or_default();
    let who = t("requests.issue.by").replace("{who}", &issue.created_by);
    let when = crate::time::local_when(&issue.created);
    let i = issue.clone();
    rsx! {
        li { class: "lm-req-row",
            Focusable { id: format!("issue-{}", issue.id), group: "issue-list".to_string(), class: "lm-req-main",
                label: format!("{}. {summary}. {status}", issue.title), onactivate: move |_| onopen.call(i.clone()),
                div { class: "lm-req-thumb", PosterArt { src: poster, title: issue.title.clone() } }
                div { class: "lm-req-text",
                    div { class: "lm-req-title", "{issue.title}" }
                    div { class: "lm-req-detail", "{summary}" }
                    if !first.is_empty() { div { class: "lm-req-quote", "{first}" } }
                    div { class: "lm-req-detail", "{who} \u{00b7} {when}" }
                }
                span { class: "lm-status-pill", "data-status": if issue.is_open() { "pending" } else { "available" }, "{status}" }
            }
        }
    }
}

fn known_kind(k: &str) -> &'static str {
    match k {
        "video" => "video",
        "audio" => "audio",
        "subtitles" => "subtitles",
        _ => "other",
    }
}

/// A report with its comments, a reply box and (when allowed) fixed / reopen.
#[component]
fn IssueDialog(issue: IssueInfo, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let mut text = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let id = issue.id;
    // The list has no comment authors; the full report does.
    let full = use_resource(move || async move { gateway(&conn.server()?).issue(id).await.ok() });
    let issue = full.read().clone().flatten().unwrap_or(issue);
    let open_now = issue.is_open();
    let send = move |_| {
        let message = text.peek().trim().to_string();
        if message.is_empty() || *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let r = gateway(&server).comment(id, &message).await;
                actions.flash(match r {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                });
                requests.changed();
                onclose.call(());
            }
            busy.set(false);
        });
    };
    let toggle = move |_| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let r = gateway(&server).issue_status(id, open_now).await;
                actions.flash(match r {
                    Ok(r) => r.message,
                    Err(_) => t("requests.failed").to_string(),
                });
                requests.changed();
                onclose.call(());
            }
            busy.set(false);
        });
    };
    let heading = format!(
        "{} \u{00b7} {}",
        issue.title,
        t(&format!("requests.issue.type.{}", known_kind(&issue.kind)))
    );
    rsx! {
        Dialog { scope: "issue".to_string(), title: heading, wide: true, initial: "issue-reply".to_string(), onclose: move |_| onclose.call(()),
            div { class: "lm-dialog-body",
                ul { class: "lm-comments",
                    for (n, c) in issue.comments.iter().enumerate() {
                        li { key: "{n}", class: "lm-comment",
                            div { class: "lm-comment-head", span { class: "lm-comment-who", "{c.user}" } span { class: "lm-hint", " {crate::time::local_when(&c.created)}" } }
                            p { class: "lm-comment-text", "{c.message}" }
                        }
                    }
                }
                TextField { id: "issue-reply", label: t("requests.issue.reply").to_string(), value: text(),
                    group: Some("issue-form".to_string()), multiline: true, maxlength: Some(MAX_ISSUE_TEXT as u32),
                    oninput: move |v| text.set(v) }
                div { class: "lm-form-actions",
                    Button { id: "issue-send", group: Some("issue-form".to_string()), primary: true, disabled: busy() || text().trim().is_empty(),
                        label: t("requests.issue.reply_send").to_string(), onactivate: send }
                    if issue.can_manage {
                        Button { id: "issue-toggle", group: Some("issue-form".to_string()), disabled: busy(),
                            label: t(if open_now { "requests.issue.mark_fixed" } else { "requests.issue.reopen" }).to_string(),
                            onactivate: toggle }
                    }
                }
            }
        }
    }
}
