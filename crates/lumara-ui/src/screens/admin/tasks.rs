//! The Tasks tab: the server's scheduled tasks grouped by category, how each
//! one's last run went and how long it took, when it runs on its own (shown
//! read-only; triggers are edited in the standard dashboard for now), live
//! progress while it runs, and Run now / Stop.
//!
//! Progress comes from polling `/ScheduledTasks` every 2 seconds while a task
//! runs (and for a short while after Run now, before the server reports it
//! as running), and every 20 seconds otherwise. That's simpler and lighter on
//! a TV than keeping a websocket open for this one screen.

use std::collections::BTreeMap;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::tasks::{ScheduledTask, TaskRun, TaskState, TaskStatus, TaskTrigger};

use crate::components::Button;
use crate::i18n::{count, t};
use crate::session::use_connection;
use crate::time::local_when;

/// Poll interval while something runs.
const FAST: Duration = Duration::from_secs(2);
/// Poll interval when everything is idle.
const SLOW: Duration = Duration::from_secs(20);
/// How often the wait between polls re-checks whether to poll sooner.
const TICK: Duration = Duration::from_millis(500);
/// Fast polls after Run now, before the server may report the task running.
const AFTER_START: u32 = 5;

/// The Tasks tab.
#[component]
pub(super) fn Tasks() -> Element {
    let conn = use_connection();
    // None = loading, Some(None) = failed.
    let mut tasks = use_signal(|| None::<Option<Vec<ScheduledTask>>>);
    // Fast polls still owed after a Run now.
    let mut eager = use_signal(|| 0u32);
    let load = move || async move {
        let r = match conn.server() {
            Some(s) => s.scheduled_tasks().await.ok(),
            None => None,
        };
        // Keep the last good list on a failed refresh, so a blip doesn't
        // blank the screen.
        if r.is_some() || tasks.peek().is_none() {
            tasks.set(Some(r));
        }
    };
    use_future(move || async move {
        loop {
            load().await;
            let owed = *eager.peek();
            if owed > 0 {
                eager.set(owed - 1);
            }
            // Wait in short steps and re-check, so a Run now during a long
            // idle wait switches to fast polling straight away.
            let mut waited = Duration::ZERO;
            loop {
                crate::time::sleep(TICK).await;
                waited += TICK;
                let running = tasks
                    .peek()
                    .as_ref()
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.iter().any(|t| t.state != TaskState::Idle));
                let want = if running || *eager.peek() > 0 {
                    FAST
                } else {
                    SLOW
                };
                if waited >= want {
                    break;
                }
            }
        }
    });
    let mut message = use_signal(|| None::<String>);
    let act = Callback::new(move |(id, start): (String, bool)| {
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let r = if start {
                server.start_task(&id).await
            } else {
                server.stop_task(&id).await
            };
            eager.set(AFTER_START);
            load().await;
            // Stopping a task that finished a moment ago fails (Jellyfin
            // answers 500 for an idle task); that's not worth an error.
            let still_running = tasks
                .peek()
                .as_ref()
                .and_then(|l| l.as_ref())
                .and_then(|l| l.iter().find(|t| t.id == id))
                .is_some_and(|t| t.state != TaskState::Idle);
            if r.is_err() && (start || still_running) {
                message.set(Some(t("admin.task_failed").to_string()));
            }
        });
    });

    let Some(loaded) = tasks.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let Some(list) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    let groups = by_category(list);
    rsx! {
        if let Some(m) = message() { p { class: "lm-form-error", role: "alert", "{m}" } }
        if groups.is_empty() { p { class: "lm-hint", "{t(\"admin.no_tasks\")}" } }
        for (category, tasks) in groups {
            section { key: "{category}", class: "lm-admin-section",
                h2 { class: "lm-row-title", "{category}" }
                div { class: "lm-admin-list", role: "list",
                    for task in tasks { TaskCard { key: "{task.id}", task: task.clone(), onact: act } }
                }
            }
        }
    }
}

/// Tasks grouped by category (alphabetical), each group sorted by name.
fn by_category(list: Vec<ScheduledTask>) -> BTreeMap<String, Vec<ScheduledTask>> {
    let mut out: BTreeMap<String, Vec<ScheduledTask>> = BTreeMap::new();
    for task in list {
        let key = if task.category.trim().is_empty() {
            t("admin.task_other").to_string()
        } else {
            task.category.clone()
        };
        out.entry(key).or_default().push(task);
    }
    for tasks in out.values_mut() {
        tasks.sort_by_key(|t| t.name.to_lowercase());
    }
    out
}

#[component]
fn TaskCard(task: ScheduledTask, onact: Callback<(String, bool)>) -> Element {
    let running = task.state != TaskState::Idle;
    let stopping = task.state == TaskState::Cancelling;
    let pct = task.progress.unwrap_or(0.0);
    let (id_run, id_stop) = (task.id.clone(), task.id.clone());
    let schedule = schedule_line(&task.triggers);
    let pill = if stopping {
        t("admin.task_stopping").to_string()
    } else {
        t("admin.task_running").replace("{n}", &format!("{pct:.0}"))
    };
    let failed = task
        .last
        .as_ref()
        .is_some_and(|r| r.status == TaskStatus::Failed && !r.error.is_empty());
    rsx! {
        article { class: "lm-admin-card lm-admin-task", role: "listitem", "data-state": if running { "running" } else { "idle" },
            div { class: "lm-admin-task-body",
            div { class: "lm-admin-card-head",
                strong { class: "lm-admin-task-name", "{task.name}" }
                if running {
                    span { class: "lm-status-pill", "data-status": "processing",
                        "{pill}"
                    }
                }
            }
            if !task.description.is_empty() { p { class: "lm-hint lm-admin-task-desc", "{task.description}" } }
            if running {
                div { class: "lm-progress lm-admin-progress", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100",
                    "aria-valuenow": "{pct:.0}", "aria-label": "{task.name}",
                    div { class: "lm-progress-fill", style: "width: {pct:.1}%;" }
                }
            }
            p { class: "lm-admin-status",
                span { "{last_line(task.last.as_ref())}" }
                span { "{schedule}" }
            }
            if failed {
                if let Some(r) = task.last.as_ref() { p { class: "lm-hint lm-admin-issue", "data-level": "error", "{r.error}" } }
            }
            }
            div { class: "lm-admin-task-actions",
                if running {
                    Button { id: format!("admin-task-stop-{}", task.id), label: t("admin.task_stop").to_string(),
                        aria_label: t("admin.task_stop_named").replace("{name}", &task.name), disabled: stopping,
                        onactivate: move |_| onact.call((id_stop.clone(), false)) }
                } else {
                    Button { id: format!("admin-task-run-{}", task.id), label: t("admin.task_run").to_string(),
                        aria_label: t("admin.task_run_named").replace("{name}", &task.name),
                        onactivate: move |_| onact.call((id_run.clone(), true)) }
                }
            }
        }
    }
}

/// "Completed 12 Nov 06:23, took 3 s" / "Never run".
fn last_line(last: Option<&TaskRun>) -> String {
    let Some(run) = last else {
        return t("admin.task_never").to_string();
    };
    let key = match run.status {
        TaskStatus::Completed => "admin.task_completed",
        TaskStatus::Failed => "admin.task_failed_at",
        TaskStatus::Cancelled => "admin.task_cancelled",
        TaskStatus::Aborted => "admin.task_aborted",
        TaskStatus::Unknown => "admin.task_ended",
    };
    let when = local_when(&run.end);
    let mut line = t(key).replace("{when}", &when);
    if let Some(d) = run.duration_secs() {
        line.push_str(&t("admin.task_took").replace("{d}", &duration(d)));
    }
    line
}

/// "under 1 s", "3 s", "4 min", "1 h 5 min".
fn duration(secs: f64) -> String {
    let s = secs.round() as u64;
    if s < 1 {
        t("admin.under_second").to_string()
    } else if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", s / 60)
    } else if s % 3600 < 60 {
        format!("{} h", s / 3600)
    } else {
        format!("{} h {} min", s / 3600, s % 3600 / 60)
    }
}

/// "Every 12 hours · Daily at 02:00" or "Only when started by hand".
fn schedule_line(triggers: &[TaskTrigger]) -> String {
    if triggers.is_empty() {
        return t("admin.trigger_manual").to_string();
    }
    triggers
        .iter()
        .map(trigger_text)
        .collect::<Vec<_>>()
        .join(" · ")
}

fn trigger_text(tr: &TaskTrigger) -> String {
    let (text, limit) = match tr {
        TaskTrigger::Daily { at, limit } => (
            t("admin.trigger_daily").replace("{at}", &clock(*at)),
            *limit,
        ),
        TaskTrigger::Weekly { day, at, limit } => (
            t("admin.trigger_weekly")
                .replace("{day}", day)
                .replace("{at}", &clock(*at)),
            *limit,
        ),
        TaskTrigger::Interval { every, limit } => (interval(*every), *limit),
        TaskTrigger::Startup => (t("admin.trigger_startup").to_string(), None),
    };
    match limit {
        Some(l) => format!(
            "{text} {}",
            t("admin.trigger_limit").replace("{d}", &duration(l as f64))
        ),
        None => text,
    }
}

/// Seconds after midnight as "02:00" (the server's own time zone).
fn clock(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 3600 % 24, secs / 60 % 60)
}

/// "Every 12 hours", "Every 7 days", "Every 30 minutes".
fn interval(secs: u32) -> String {
    if secs >= 86_400 && secs.is_multiple_of(86_400) {
        count(
            (secs / 86_400) as usize,
            "admin.every_day",
            "admin.every_days",
        )
    } else if secs >= 3600 && secs.is_multiple_of(3600) {
        count(
            (secs / 3600) as usize,
            "admin.every_hour",
            "admin.every_hours",
        )
    } else {
        count(
            (secs / 60).max(1) as usize,
            "admin.every_minute",
            "admin.every_minutes",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_read_naturally() {
        assert_eq!(schedule_line(&[]), "Only when started by hand");
        assert_eq!(
            schedule_line(&[
                TaskTrigger::Interval {
                    every: 43_200,
                    limit: None
                },
                TaskTrigger::Daily {
                    at: 7_200,
                    limit: Some(14_400)
                },
                TaskTrigger::Weekly {
                    day: "Sunday".into(),
                    at: 0,
                    limit: None
                },
                TaskTrigger::Startup,
            ]),
            "Every 12 hours · Daily at 02:00 (stops after 4 h) · Every Sunday at 00:00 · When the server starts"
        );
        assert_eq!(interval(86_400), "Every day");
        assert_eq!(interval(604_800), "Every 7 days");
        assert_eq!(interval(1_800), "Every 30 minutes");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0.01), "under 1 s");
        assert_eq!(duration(2.6), "3 s");
        assert_eq!(duration(61.0), "1 min");
        assert_eq!(duration(3_900.0), "1 h 5 min");
        assert_eq!(duration(7_200.0), "2 h");
    }
}
