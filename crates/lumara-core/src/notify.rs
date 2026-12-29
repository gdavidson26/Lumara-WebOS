//! In-app notifications: what's worth telling someone while Lumara is open.
//!
//! Pure rules only (the UI does the listening and showing):
//! - [`parse_socket`] reads the messages Jellyfin pushes over its websocket
//!   (`/socket`): titles added to the person's libraries, a message an admin
//!   sent, a scheduled task that failed (admins), and the keep-alive request.
//! - [`request_changes`] compares a person's Seerr requests with what was
//!   seen last time, so "approved", "declined" and "ready to watch" are each
//!   said once.
//! - [`Notice`] is one entry in the notifications list; [`trim`] keeps the
//!   list short.
//!
//! Nothing here leaves the device: notifications come from the person's own
//! server and are kept only on this device. There is no operating-system push.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::requests::{MediaStatus, RequestInfo, RequestStatus};

/// What a notification is about; each has its own on/off setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NoticeKind {
    /// Titles added to the person's libraries.
    NewMedia,
    /// One of their requests changed.
    Request,
    /// A message from an admin, or a maintenance notice.
    Message,
    /// Admins: requests waiting for approval, failed scheduled tasks.
    Admin,
    /// Lumara was updated, or a newer version is out.
    Update,
}

impl NoticeKind {
    /// The setting that turns this kind on or off.
    pub fn setting_id(self) -> &'static str {
        match self {
            Self::NewMedia => "notifications.new_media",
            Self::Request => "notifications.requests",
            Self::Message => "notifications.messages",
            Self::Admin => "notifications.admin",
            Self::Update => "notifications.updates",
        }
    }
}

/// Where choosing a notification goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeTarget {
    /// A library item's page.
    Item(String),
    /// A requestable title's page ("movie" or "tv", TMDB id).
    Title(String, u64),
    /// The requests list.
    Requests,
    /// The Server screen.
    Server,
    /// The patch notes of the Lumara that's running.
    WhatsNew,
    /// The patch notes of a version that isn't installed yet.
    Update,
}

/// One notification in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// Stable id, so the same event isn't listed twice.
    pub id: String,
    /// What it's about.
    pub kind: NoticeKind,
    /// The line shown first ("New: Dune").
    pub text: String,
    /// Where choosing it goes.
    #[serde(default)]
    pub target: Option<NoticeTarget>,
    /// When it arrived (Unix seconds).
    pub at: i64,
    /// Seen on the notifications screen.
    #[serde(default)]
    pub read: bool,
}

/// Most notifications kept.
pub const KEEP: usize = 50;
/// How long they're kept (seconds): two weeks.
pub const KEEP_SECONDS: i64 = 14 * 24 * 3600;

/// Newest first, without repeats, at most [`KEEP`], none older than
/// [`KEEP_SECONDS`].
pub fn trim(list: &mut Vec<Notice>, now: i64) {
    list.sort_by_key(|n| std::cmp::Reverse(n.at));
    let mut seen = std::collections::HashSet::new();
    list.retain(|n| now - n.at <= KEEP_SECONDS && seen.insert(n.id.clone()));
    list.truncate(KEEP);
}

/// A message from Jellyfin's websocket that Lumara acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketEvent {
    /// The server wants a keep-alive at least every this many seconds.
    KeepAlive(u64),
    /// Items were added to libraries this person can see (Jellyfin filters
    /// `LibraryChanged` per user).
    Added(Vec<String>),
    /// An admin's message ("DisplayMessage").
    Message {
        /// Heading, may be empty.
        header: String,
        /// The message.
        text: String,
    },
    /// A scheduled task failed (sent to admins only).
    TaskFailed {
        /// Task name.
        name: String,
    },
}

/// Reads one websocket message; `None` for everything Lumara ignores.
pub fn parse_socket(text: &str) -> Option<SocketEvent> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let data = v.get("Data");
    match v.get("MessageType")?.as_str()? {
        "ForceKeepAlive" => Some(SocketEvent::KeepAlive(data?.as_u64()?.clamp(10, 600))),
        "LibraryChanged" => {
            let ids: Vec<String> = data?
                .get("ItemsAdded")?
                .as_array()?
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .take(200)
                .collect();
            (!ids.is_empty()).then_some(SocketEvent::Added(ids))
        }
        "GeneralCommand" => {
            let data = data?;
            if data.get("Name")?.as_str()? != "DisplayMessage" {
                return None;
            }
            let args = data.get("Arguments")?;
            let field = |k: &str| {
                args.get(k)
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .trim()
                    .chars()
                    .take(500)
                    .collect::<String>()
            };
            let text = field("Text");
            (!text.is_empty()).then(|| SocketEvent::Message {
                header: field("Header"),
                text,
            })
        }
        "ScheduledTaskEnded" => {
            let data = data?;
            (data.get("Status")?.as_str()? == "Failed").then(|| SocketEvent::TaskFailed {
                name: data
                    .get("Name")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect(),
            })
        }
        _ => None,
    }
}

/// What happened to a request since it was last seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestChange {
    /// An admin approved it.
    Approved,
    /// An admin declined it.
    Declined,
    /// It's in the library now.
    Available,
    /// Sending it to Radarr/Sonarr failed.
    Failed,
}

/// The state of a request worth remembering between checks.
pub type SeenRequest = (RequestStatus, MediaStatus);

/// Changes between the last check (`seen`) and now. Requests seen for the
/// first time say nothing (they were made on this or another device, which
/// already knows), so the first check after installing is quiet.
pub fn request_changes(
    seen: &HashMap<u64, SeenRequest>,
    now: &[RequestInfo],
) -> Vec<(u64, RequestChange)> {
    let mut out = Vec::new();
    for r in now {
        let Some((status, media)) = seen.get(&r.id) else {
            continue;
        };
        let available = |m: MediaStatus| matches!(m, MediaStatus::Available);
        if available(r.media_status) && !available(*media) {
            out.push((r.id, RequestChange::Available));
        } else if r.status != *status {
            match r.status {
                RequestStatus::Approved => out.push((r.id, RequestChange::Approved)),
                RequestStatus::Declined => out.push((r.id, RequestChange::Declined)),
                RequestStatus::Failed => out.push((r.id, RequestChange::Failed)),
                RequestStatus::Pending | RequestStatus::Completed => {}
            }
        }
    }
    out
}

/// What to remember after a check.
pub fn remember(now: &[RequestInfo]) -> HashMap<u64, SeenRequest> {
    now.iter()
        .map(|r| (r.id, (r.status, r.media_status)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_messages_parse() {
        assert_eq!(
            parse_socket(r#"{"MessageType":"ForceKeepAlive","Data":60,"MessageId":"x"}"#),
            Some(SocketEvent::KeepAlive(60))
        );
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"LibraryChanged","Data":{"ItemsAdded":["a","b"],"ItemsUpdated":["c"],"ItemsRemoved":[],"FoldersAddedTo":[],"FoldersRemovedFrom":[],"CollectionFolders":[]}}"#
            ),
            Some(SocketEvent::Added(vec!["a".into(), "b".into()]))
        );
        // Only updates: nothing new to tell.
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"LibraryChanged","Data":{"ItemsAdded":[],"ItemsUpdated":["c"]}}"#
            ),
            None
        );
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"GeneralCommand","Data":{"Name":"DisplayMessage","ControllingUserId":"u","Arguments":{"Header":"Heads up","Text":" Restarting at 10 ","TimeoutMs":"5000"}}}"#
            ),
            Some(SocketEvent::Message {
                header: "Heads up".into(),
                text: "Restarting at 10".into()
            })
        );
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"GeneralCommand","Data":{"Name":"GoHome","Arguments":{}}}"#
            ),
            None
        );
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"ScheduledTaskEnded","Data":{"Name":"Scan media library","Status":"Failed"}}"#
            ),
            Some(SocketEvent::TaskFailed {
                name: "Scan media library".into()
            })
        );
        assert_eq!(
            parse_socket(
                r#"{"MessageType":"ScheduledTaskEnded","Data":{"Name":"x","Status":"Completed"}}"#
            ),
            None
        );
        assert_eq!(parse_socket("not json"), None);
        assert_eq!(
            parse_socket(r#"{"MessageType":"Sessions","Data":[]}"#),
            None
        );
    }

    fn req(id: u64, status: RequestStatus, media: MediaStatus) -> RequestInfo {
        serde_json::from_value(serde_json::json!({ "Id": id, "Title": "Dune" }))
            .map(|mut r: RequestInfo| {
                r.status = status;
                r.media_status = media;
                r
            })
            .unwrap()
    }

    #[test]
    fn request_changes_are_said_once() {
        use MediaStatus as M;
        use RequestStatus as S;
        let before = vec![
            req(1, S::Pending, M::Pending),
            req(2, S::Pending, M::Pending),
            req(3, S::Approved, M::Processing),
            req(4, S::Approved, M::Processing),
        ];
        let seen = remember(&before);
        let after = vec![
            req(1, S::Approved, M::Processing),
            req(2, S::Declined, M::Pending),
            req(3, S::Completed, M::Available),
            req(4, S::Approved, M::Processing),
            req(5, S::Pending, M::Pending), // new: quiet
        ];
        assert_eq!(
            request_changes(&seen, &after),
            vec![
                (1, RequestChange::Approved),
                (2, RequestChange::Declined),
                (3, RequestChange::Available),
            ]
        );
        assert!(request_changes(&remember(&after), &after).is_empty());
        assert!(request_changes(&HashMap::new(), &after).is_empty());
    }

    #[test]
    fn the_list_stays_short_and_fresh() {
        let n = |id: &str, at| Notice {
            id: id.into(),
            kind: NoticeKind::NewMedia,
            text: id.into(),
            target: None,
            at,
            read: false,
        };
        let now = 1_000_000_000;
        let mut list = vec![
            n("old", now - KEEP_SECONDS - 1),
            n("a", now - 5),
            n("b", now),
            n("a", now - 9),
        ];
        trim(&mut list, now);
        assert_eq!(
            list.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        let mut many: Vec<Notice> = (0..80).map(|i| n(&i.to_string(), now - i)).collect();
        trim(&mut many, now);
        assert_eq!(many.len(), KEEP);
        assert_eq!(many[0].id, "0");
    }
}
