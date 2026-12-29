//! Scheduled tasks for the admin Tasks tab: what each task does, when it
//! runs, how its last run went, and live progress while it runs.
//!
//! Shapes follow Jellyfin 12.2's `TaskInfo`, `TaskResult` and
//! `TaskTriggerInfo` (MediaBrowser.Model.Tasks, checked against the server's
//! own API docs). Jellyfin counts time in 100 ns ticks; the adapter converts
//! to seconds so nothing above it needs to know.

/// One scheduled task.
#[derive(Debug, Clone, PartialEq)]
pub struct ScheduledTask {
    /// Task id, used to start or stop it.
    pub id: String,
    /// Display name, e.g. "Scan media library".
    pub name: String,
    /// One-line description from the server.
    pub description: String,
    /// Group, e.g. "Library" or "Maintenance" (plugins add their own).
    pub category: String,
    /// Idle, running or stopping.
    pub state: TaskState,
    /// Percent done while running (0-100), when the task reports it.
    pub progress: Option<f64>,
    /// How the last run went, if it has run since the server was set up.
    pub last: Option<TaskRun>,
    /// When it runs on its own. Empty means "only when started by hand".
    pub triggers: Vec<TaskTrigger>,
}

/// Whether a task is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    /// Not running.
    Idle,
    /// Running now.
    Running,
    /// Asked to stop, still winding down.
    Cancelling,
}

impl TaskState {
    /// From the server's `State` string; unknown values read as idle.
    pub fn parse(s: &str) -> Self {
        match s {
            "Running" => Self::Running,
            "Cancelling" => Self::Cancelling,
            _ => Self::Idle,
        }
    }
}

/// The result of a task's last run.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRun {
    /// How it ended.
    pub status: TaskStatus,
    /// Started, ISO 8601 UTC.
    pub start: String,
    /// Ended, ISO 8601 UTC.
    pub end: String,
    /// The server's error text when it failed (may be empty).
    pub error: String,
}

impl TaskRun {
    /// How long the run took, in seconds (`None` if a time didn't parse or
    /// the clock went backwards).
    pub fn duration_secs(&self) -> Option<f64> {
        let d = iso_seconds(&self.end)? - iso_seconds(&self.start)?;
        (d >= 0.0).then_some(d)
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskStatus {
    /// Finished normally.
    Completed,
    /// Threw an error.
    Failed,
    /// Stopped by someone.
    Cancelled,
    /// Cut short by the server (shutdown, or over its time limit).
    Aborted,
    /// A value this version doesn't know.
    Unknown,
}

impl TaskStatus {
    /// From the server's `Status` string.
    pub fn parse(s: &str) -> Self {
        match s {
            "Completed" => Self::Completed,
            "Failed" => Self::Failed,
            "Cancelled" => Self::Cancelled,
            "Aborted" => Self::Aborted,
            _ => Self::Unknown,
        }
    }
}

/// When a task starts on its own.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskTrigger {
    /// Every day at a time (seconds after local midnight, server time).
    Daily {
        /// Seconds after midnight.
        at: u32,
        /// Stop after this long, if set.
        limit: Option<u32>,
    },
    /// Once a week.
    Weekly {
        /// English day name from the server ("Sunday"...).
        day: String,
        /// Seconds after midnight.
        at: u32,
        /// Stop after this long, if set.
        limit: Option<u32>,
    },
    /// Every so often (seconds).
    Interval {
        /// Seconds between runs.
        every: u32,
        /// Stop after this long, if set.
        limit: Option<u32>,
    },
    /// When the server starts.
    Startup,
}

/// Seconds since the Unix epoch for an ISO 8601 UTC time such as
/// "2026-11-12T06:23:16.9087081Z" (Jellyfin's 7-digit fractions included).
/// Only the `Z` / `+00:00` forms the server sends are handled; anything else
/// returns `None` rather than a wrong number.
pub fn iso_seconds(s: &str) -> Option<f64> {
    let s = s.trim();
    let body = s.strip_suffix('Z').or_else(|| s.strip_suffix("+00:00"))?;
    let (date, time) = body.split_once('T')?;
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let m: i64 = d.next()?.parse().ok()?;
    let day: i64 = d.next()?.parse().ok()?;
    let mut t = time.split(':');
    let h: f64 = t.next()?.parse().ok()?;
    let min: f64 = t.next()?.parse().ok()?;
    let sec: f64 = t.next().unwrap_or("0").parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil date (Howard Hinnant's algorithm).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + h * 3600.0 + min * 60.0 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_server_times() {
        assert_eq!(iso_seconds("1970-01-02T00:00:00Z"), Some(86_400.0));
        let run = TaskRun {
            status: TaskStatus::Completed,
            start: "2026-11-12T06:23:16.9091695Z".into(),
            end: "2026-11-12T06:24:17.9091695Z".into(),
            error: String::new(),
        };
        let d = run.duration_secs().unwrap();
        assert!((d - 61.0).abs() < 1e-3, "{d}");
        assert_eq!(iso_seconds("2026-11-12 06:23"), None);
        assert_eq!(iso_seconds("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn parses_states() {
        assert_eq!(TaskState::parse("Running"), TaskState::Running);
        assert_eq!(TaskState::parse("?"), TaskState::Idle);
        assert_eq!(TaskStatus::parse("Aborted"), TaskStatus::Aborted);
    }
}
