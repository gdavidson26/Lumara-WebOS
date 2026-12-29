//! The Logs tab: the server's log files and a viewer with search, a
//! "problems only" filter, newest-first order and a line-wrap switch.
//!
//! Privacy: the text goes through `lumara_secure::redact::redact_log` as soon
//! as it arrives, before it's split, searched or drawn, so tokens, API keys,
//! server addresses, the server's user names and home-folder names never
//! reach the DOM. Searching for a user name therefore finds nothing; that's
//! the price of never showing them. Nothing is stored: leaving the tab drops
//! the text.
//!
//! A log entry is a line starting with Jellyfin's "[2026-11-12 06:23:16.908
//! -06:00] [INF] [10] ..." header plus any lines under it (stack traces), so
//! filtering and reordering never split an error from its trace. At most
//! [`MAX_SHOWN`] entries are drawn; search narrows it down.
//!
//! On a TV the viewer is one focus stop: Up and Down scroll it a page at a
//! time, and Up at the top moves focus back to the toolbar.

use std::rc::Rc;

use dioxus::prelude::*;
use lumara_core::admin::system::LogFile;

use crate::components::{Button, ToggleChip};
use crate::focus::{Focusable, TextField};
use crate::i18n::t;
use crate::reading::ReadingPane;
use crate::screens::details::facts::file_size;
use crate::session::use_connection;
use crate::time::local_when;

/// Most entries drawn at once (a busy server writes tens of thousands a day;
/// drawing them all would stall a TV).
const MAX_SHOWN: usize = 1500;

/// How serious a log entry is, from its `[INF]`-style tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    /// VRB, DBG, INF, or no tag.
    Info,
    /// WRN.
    Warning,
    /// ERR, FTL.
    Error,
}

impl Level {
    fn attr(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// One log entry: its header line and any lines under it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    /// How serious it is.
    pub level: Level,
    /// The entry's text (already redacted), lines joined with `\n`.
    pub text: String,
    /// Lowercased copy for case-insensitive search.
    lower: String,
}

/// Jellyfin's entry header: "[" + a digit (the date).
fn starts_entry(line: &str) -> bool {
    let mut c = line.chars();
    c.next() == Some('[') && c.next().is_some_and(|d| d.is_ascii_digit())
}

/// The level from "[date] [WRN] ...".
fn level_of(line: &str) -> Level {
    let tag = line
        .find("] [")
        .and_then(|p| line.get(p + 3..p + 6))
        .unwrap_or("");
    match tag {
        "WRN" => Level::Warning,
        "ERR" | "FTL" => Level::Error,
        _ => Level::Info,
    }
}

/// Splits (redacted) log text into entries, in file order.
pub(super) fn entries(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        match out.last_mut() {
            Some(last) if !starts_entry(line) => {
                last.text.push('\n');
                last.text.push_str(line);
            }
            _ => out.push(Entry {
                level: level_of(line),
                text: line.to_string(),
                lower: String::new(),
            }),
        }
    }
    for e in &mut out {
        e.lower = e.text.to_lowercase();
    }
    // A trailing empty line in the file isn't an entry.
    out.retain(|e| !e.text.trim().is_empty());
    out
}

/// The entries to draw: matching `query` (case-insensitive) and, with
/// `problems`, only warnings and errors; newest first when asked; at most
/// [`MAX_SHOWN`] (the newest ones). Returns them with the number that
/// matched before the cap.
pub(super) fn visible<'a>(
    all: &'a [Entry],
    query: &str,
    problems: bool,
    newest_first: bool,
) -> (Vec<&'a Entry>, usize) {
    let q = query.trim().to_lowercase();
    let mut out: Vec<&Entry> = all
        .iter()
        .filter(|e| !problems || e.level != Level::Info)
        .filter(|e| q.is_empty() || e.lower.contains(&q))
        .collect();
    let matched = out.len();
    if out.len() > MAX_SHOWN {
        out.drain(..out.len() - MAX_SHOWN);
    }
    if newest_first {
        out.reverse();
    }
    (out, matched)
}

/// The Logs tab.
#[component]
pub(super) fn Logs() -> Element {
    let conn = use_connection();
    let files = use_resource(move || async move { conn.server()?.log_files().await.ok() });
    let mut open = use_signal(|| None::<LogFile>);
    if let Some(f) = open() {
        return rsx! {
            for key in [f.name.clone()] {
                Viewer { key: "{key}", file: f.clone(), onclose: move |_| open.set(None) }
            }
        };
    }
    let Some(loaded) = files.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let Some(list) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    rsx! {
        p { class: "lm-hint lm-admin-intro", "{t(\"admin.logs_intro\")}" }
        if list.is_empty() { p { class: "lm-hint", "{t(\"admin.no_logs\")}" } }
        div { class: "lm-admin-list", role: "list",
            for f in list {
                {
                    let pick = f.clone();
                    rsx! {
                        Focusable { key: "{f.name}", id: format!("admin-log-{}", f.name), group: "admin-logs".to_string(),
                            class: "lm-admin-row", role: "listitem", label: f.name.clone(),
                            onactivate: move |_| open.set(Some(pick.clone())),
                            span { class: "lm-admin-row-main", "{f.name}" }
                            span { class: "lm-admin-row-side", "{file_size(f.size)} · {local_when(&f.modified)}" }
                        }
                    }
                }
            }
        }
    }
}

/// One log file, redacted, with its toolbar.
#[component]
fn Viewer(file: LogFile, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let name = file.name.clone();
    // None = loading; Some(None) = failed.
    let text = use_resource(move || {
        let name = name.clone();
        async move {
            let server = conn.server()?;
            // Names to mask; if the list can't be read, show nothing rather
            // than unmasked names.
            let names = server.user_names().await.ok()?;
            let raw = server.log_file(&name).await.ok()?;
            Some(Rc::new(entries(&lumara_secure::redact::redact_log(
                &raw, &names,
            ))))
        }
    });
    let mut query = use_signal(String::new);
    let mut wrap = use_signal(|| true);
    let mut problems = use_signal(|| false);
    let mut newest = use_signal(|| true);
    let focus = crate::focus::use_focus();
    use_hook(move || {
        let f = focus.clone();
        spawn(async move {
            crate::time::sleep(std::time::Duration::from_millis(40)).await;
            f.focus("admin-log-back");
        });
    });

    let loaded = text.read().clone();
    rsx! {
        div { class: "lm-admin-log-head",
            Button { id: "admin-log-back", icon: crate::icons::Icon::Back, group: "admin-log-tools".to_string(),
                label: t("admin.all_logs").to_string(), onactivate: move |_| onclose.call(()) }
            h2 { class: "lm-row-title lm-admin-log-name", "{file.name}" }
        }
        div { class: "lm-admin-log-tools",
            div { class: "lm-admin-log-search",
                TextField { id: "admin-log-search", label: t("admin.log_search").to_string(), value: query(),
                    group: "admin-log-tools".to_string(), placeholder: t("admin.log_search_hint").to_string(),
                    oninput: move |v: String| query.set(v) }
            }
            div { class: "lm-admin-log-toggles",
                ToggleChip { id: "admin-log-problems", group: "admin-log-tools".to_string(), label: t("admin.log_problems").to_string(),
                    on: problems(), onchange: move |v| problems.set(v) }
                ToggleChip { id: "admin-log-newest", group: "admin-log-tools".to_string(), label: t("admin.log_newest").to_string(),
                    on: newest(), onchange: move |v| newest.set(v) }
                ToggleChip { id: "admin-log-wrap", group: "admin-log-tools".to_string(), label: t("admin.log_wrap").to_string(),
                    on: wrap(), onchange: move |v| wrap.set(v) }
            }
        }
        match loaded {
            None => rsx! { crate::fault::screens::Loading { } },
            Some(None) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.log_failed\")}" } },
            Some(Some(all)) => rsx! { LogBody { all, query: query(), problems: problems(), newest: newest(), wrap: wrap() } },
        }
    }
}

/// The entries themselves, in a scroll box that Up/Down move on a remote.
#[component]
fn LogBody(
    all: Rc<Vec<Entry>>,
    query: String,
    problems: bool,
    newest: bool,
    wrap: bool,
) -> Element {
    let (shown, matched) = visible(&all, &query, problems, newest);
    let summary = if matched > shown.len() {
        t("admin.log_capped")
            .replace("{n}", &shown.len().to_string())
            .replace("{total}", &matched.to_string())
    } else {
        crate::i18n::count(matched, "admin.log_entry", "admin.log_entries")
    };
    let class = if wrap { "lm-log lm-log-wrap" } else { "lm-log" };
    rsx! {
        p { class: "lm-hint", role: "status", "{summary}" }
        if shown.is_empty() {
            p { class: "lm-hint", "{t(\"admin.log_none_match\")}" }
        } else {
            ReadingPane { id: "admin-log-body", label: t("admin.log_region").to_string(), class,
                for (n, e) in shown.into_iter().enumerate() {
                    pre { key: "{n}", class: "lm-log-entry", "data-level": e.level.attr(), "{e.text}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[2026-11-12 06:23:16.908 -06:00] [INF] [10] Main: Starting\r\n\
[2026-11-12 06:23:17.000 -06:00] [ERR] [12] Tasks: Failed\n\
System.IO.IOException: Disk full\n\
   at Thing.Do()\n\
[2026-11-12 06:23:18.000 -06:00] [WRN] [12] Net: slow\n";

    #[test]
    fn groups_traces_with_their_entry() {
        let e = entries(SAMPLE);
        assert_eq!(e.len(), 3);
        assert_eq!(e[1].level, Level::Error);
        assert!(e[1].text.ends_with("at Thing.Do()"));
        assert_eq!(e[2].level, Level::Warning);
        assert!(!e[0].text.ends_with('\r'));
    }

    #[test]
    fn filters_and_orders() {
        let e = entries(SAMPLE);
        let (v, n) = visible(&e, "DISK", false, true);
        assert_eq!((v.len(), n), (1, 1));
        let (v, _) = visible(&e, "", true, true);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].level, Level::Warning, "newest first");
        let (v, _) = visible(&e, "", false, false);
        assert!(v[0].text.contains("Starting"));
    }

    #[test]
    fn caps_to_the_newest() {
        let text: String = (0..MAX_SHOWN + 10)
            .map(|i| format!("[2026-11-12 00:00:00.000 +00:00] [INF] [1] line {i}\n"))
            .collect();
        let e = entries(&text);
        let (v, n) = visible(&e, "", false, false);
        assert_eq!(n, MAX_SHOWN + 10);
        assert_eq!(v.len(), MAX_SHOWN);
        assert!(v[0].text.ends_with("line 10"));
    }
}
