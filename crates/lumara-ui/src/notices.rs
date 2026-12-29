//! In-app notifications for the signed-in account: a quiet toast when
//! something happens, and a list behind the bell in the top bar
//! (`screens::notices`). No operating-system push, nothing sent anywhere: it
//! all comes from the person's own server and is kept on this device.
//!
//! Sources, each with its own switch in Settings > Notifications:
//! - **New in your libraries**, **server messages** and **failed tasks**
//!   (admins) arrive over Jellyfin's websocket (`lumara_core::notify`
//!   reads the messages). The socket keeps itself alive as the server asks
//!   and reconnects with a growing pause (5 s up to a minute) after a drop.
//! - **Your requests** and **requests waiting for approval** (admins) are
//!   checked through the Companion plugin every five minutes while Lumara is
//!   open; only changes since the last check are told, so the first check is
//!   quiet.
//! - **Lumara was updated** needs no request: the app compares its version
//!   with the one this person last used (`crate::whats_new`). **A newer
//!   version is out** is asked of the person's own server once a day, and only
//!   with "Check for updates automatically" on (CLAUDE.md §10a). Both open the
//!   patch notes.
//! - **Maintenance notices** come from the plugin's status, which Lumara
//!   already refreshes.
//!
//! Everything runs in detached tasks tied to the account by a generation
//! number: switching accounts or signing out stops the old ones.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::http::Method;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem};
use lumara_core::notify::{
    self, Notice, NoticeKind, NoticeTarget, RequestChange, SeenRequest, SocketEvent,
};
use lumara_core::updates::{Channel, PluginUpdate, Release};
use lumara_platform::socket::Socket;

use crate::i18n::t;
use crate::item_actions::ItemActions;
use crate::session::Connection;
use crate::state::AppState;

/// How often requests are checked.
const REQUEST_CHECK: Duration = Duration::from_secs(5 * 60);
/// Pause before the first request check after signing in.
const FIRST_CHECK: Duration = Duration::from_secs(20);
/// How often to ask whether a newer version is out, where that's turned on.
const UPDATE_CHECK: Duration = Duration::from_secs(24 * 3600);
/// Longest pause between reconnect attempts.
const MAX_BACKOFF: u64 = 60;

fn list_key(account: &str) -> String {
    format!("lumara.notices.v1.{account}")
}

fn seen_key(account: &str) -> String {
    format!("lumara.notices.seen.v1.{account}")
}

/// Which Lumara this person last used here.
fn version_key(account: &str) -> String {
    format!("lumara.version.seen.v1.{account}")
}

/// What the request checks remember between runs (per account, on this device).
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Seen {
    /// The person's own requests and their state.
    #[serde(default)]
    mine: Vec<(u64, SeenRequest)>,
    /// Requests already counted as waiting for approval (admins).
    #[serde(default)]
    pending: Vec<u64>,
    /// A first check has run (so later ones may speak).
    #[serde(default)]
    primed: bool,
}

/// The notifications context (see [`use_notices`]).
#[derive(Clone, Copy)]
pub struct Notices {
    /// Newest first.
    pub list: Signal<Vec<Notice>>,
    account: Signal<Option<String>>,
    generation: Signal<u64>,
    app: AppState,
    conn: Connection,
    actions: ItemActions,
    /// Held, not looked up: the checks run in detached tasks, where context
    /// lookups can miss the app's providers.
    requests: crate::requests::Requests,
    /// Who was signed in when the app started: they had Lumara before.
    returning: Signal<Vec<String>>,
}

impl Notices {
    /// Empty; [`Notices::start`] begins listening for an account.
    pub fn init(
        app: AppState,
        conn: Connection,
        actions: ItemActions,
        requests: crate::requests::Requests,
    ) -> Self {
        let returning = conn.accounts.peek().iter().map(|a| a.key()).collect();
        Self {
            returning: Signal::new(returning),
            list: Signal::new(Vec::new()),
            account: Signal::new(None),
            generation: Signal::new(0),
            app,
            conn,
            actions,
            requests,
        }
    }

    /// How many haven't been seen on the notifications screen.
    pub fn unread(&self) -> usize {
        self.list.read().iter().filter(|n| !n.read).count()
    }

    /// Marks everything as seen (the notifications screen opened).
    pub fn mark_all_read(mut self) {
        if self.list.peek().iter().all(|n| n.read) {
            return;
        }
        self.list
            .with_mut(|l| l.iter_mut().for_each(|n| n.read = true));
        self.save();
    }

    /// Empties the list.
    pub fn clear(mut self) {
        self.list.set(Vec::new());
        self.save();
    }

    fn save(&self) {
        let Some(account) = self.account.peek().clone() else {
            return;
        };
        if let Ok(json) = serde_json::to_string(&*self.list.peek()) {
            let _ = lumara_platform::storage::default_store().set(&list_key(&account), &json);
        }
    }

    /// Adds a notification (if its kind is switched on) and shows a toast.
    fn add(mut self, kind: NoticeKind, id: String, text: String, target: Option<NoticeTarget>) {
        if !self.app.flag(kind.setting_id(), true) {
            return;
        }
        if self.list.peek().iter().any(|n| n.id == id) {
            return;
        }
        let now = crate::time::now_unix();
        self.list.with_mut(|l| {
            l.push(Notice {
                id,
                kind,
                text: text.clone(),
                target,
                at: now,
                read: false,
            });
            notify::trim(l, now);
        });
        self.save();
        self.actions.flash(text);
    }

    /// Starts listening for the active account (or stops, when signed out).
    /// Call whenever the active account changes.
    pub fn start(mut self) {
        let next = *self.generation.peek() + 1;
        self.generation.set(next);
        let account = self.conn.active.peek().as_ref().map(|a| a.key());
        let list = account
            .as_deref()
            .and_then(|a| lumara_platform::storage::default_store().get(&list_key(a)))
            .and_then(|s| serde_json::from_str::<Vec<Notice>>(&s).ok())
            .unwrap_or_default();
        self.list.set(list);
        self.account.set(account.clone());
        let Some(account) = account else { return };
        self.tell_updated(&account);
        dioxus::core::spawn_forever(self.socket_loop(next));
        dioxus::core::spawn_forever(self.request_loop(next));
        dioxus::core::spawn_forever(self.update_loop(next));
    }

    /// Says once, to each person, that Lumara changed since they last used it.
    fn tell_updated(mut self, account: &str) {
        let now = crate::whats_new::installed();
        let store = lumara_platform::storage::default_store();
        let before = store.get(&version_key(account));
        if before.as_deref() == Some(now.stamp.as_str()) {
            return;
        }
        let _ = store.set(&version_key(account), &now.stamp);
        let returning = self.returning.peek().iter().any(|a| a == account);
        if crate::whats_new::changed(before.as_deref(), &now.stamp, returning) {
            self.add(
                NoticeKind::Update,
                crate::whats_new::notice_id(&now.stamp),
                crate::whats_new::named(&now.stamp).updated,
                Some(NoticeTarget::WhatsNew),
            );
        }
        // A test build made twice from the same notes was told twice.
        let before = self.list.peek().len();
        let once = one_per_version(self.list.peek().clone());
        if once.len() < before {
            self.list.set(once);
            self.save();
        }
    }

    /// Asks once a day whether a newer version is out, while the person has
    /// automatic checks on.
    async fn update_loop(self, generation: u64) {
        crate::time::sleep(FIRST_CHECK).await;
        while self.current(generation) {
            if self.app.flag("about.check_updates", false) {
                self.check_updates().await;
            }
            crate::time::sleep(UPDATE_CHECK).await;
        }
    }

    async fn check_updates(self) {
        // Apps from a store have nothing to ask (`updates::channel`).
        let platform = self.app.platform();
        match crate::screens::about_updates::update_channel(platform) {
            Channel::PluginCatalogue => {}
            Channel::GitHub(repo) => {
                if let Ok(release) = crate::release_check::newest(repo).await {
                    self.release_found(&release);
                }
                return;
            }
            Channel::Store | Channel::NotYet => return,
        }
        let Some(server) = self.conn.server() else {
            return;
        };
        // No plugin, or one that can't say: nothing to tell.
        let Ok(body) = server.companion_call(Method::Get, "Updates", None).await else {
            return;
        };
        if let Ok(update) = PluginUpdate::parse(&body) {
            self.update_found(&update);
        }
    }

    /// The server's catalogue has this version of the plugin.
    pub fn update_found(self, update: &PluginUpdate) {
        if let Some(latest) = update.latest.as_deref().filter(|_| update.update_available) {
            self.list_update(
                &crate::screens::about::plugin_version(latest).0,
                "notices.update_available",
            );
        }
    }

    /// GitHub has this version of the app itself.
    pub fn release_found(self, release: &Release) {
        if crate::screens::about_updates::newer(release) {
            self.list_update(&release.version, "notices.app_update");
        }
    }

    /// Lists a newer version, once per version (also when a check by hand
    /// found it). It replaces the one before: only the newest can be
    /// installed, and only its notes can be read.
    fn list_update(mut self, version: &str, text: &'static str) {
        let id = format!("update-{version}");
        let older = |n: &Notice| n.target == Some(NoticeTarget::Update) && n.id != id;
        if self.list.peek().iter().any(older) {
            self.list.with_mut(|l| l.retain(|n| !older(n)));
            self.save();
        }
        self.add(
            NoticeKind::Update,
            id,
            t(text).replace("{v}", version),
            Some(NoticeTarget::Update),
        );
    }

    fn current(&self, generation: u64) -> bool {
        *self.generation.peek() == generation
    }

    /// Keeps Jellyfin's socket open for this account and acts on what it sends.
    async fn socket_loop(self, generation: u64) {
        let mut backoff = 5u64;
        while self.current(generation) {
            let Some(server) = self.conn.server() else {
                return;
            };
            let opened = crate::time::now_unix();
            if let Some(mut socket) = server.socket_url().and_then(|u| Socket::open(&u)) {
                let interval = Rc::new(Cell::new(30u64));
                let sender = socket.sender();
                // Keep-alive: as often as the server asked (half its timeout).
                let (keep, iv) = (self, interval.clone());
                dioxus::core::spawn_forever(async move {
                    loop {
                        crate::time::sleep(Duration::from_secs(iv.get())).await;
                        if !keep.current(generation)
                            || !sender.send(r#"{"MessageType":"KeepAlive"}"#)
                        {
                            return;
                        }
                    }
                });
                while let Some(text) = socket.recv().await {
                    if !self.current(generation) {
                        return;
                    }
                    match notify::parse_socket(&text) {
                        Some(SocketEvent::KeepAlive(secs)) => interval.set((secs / 2).max(5)),
                        Some(event) => self.handle(event).await,
                        None => {}
                    }
                }
                // A connection that lasted a while was fine; start the pauses over.
                if crate::time::now_unix() - opened > 60 {
                    backoff = 5;
                }
            }
            crate::time::sleep(Duration::from_secs(backoff)).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    async fn handle(self, event: SocketEvent) {
        match event {
            SocketEvent::Added(ids) => self.added(ids).await,
            SocketEvent::Message { header, text } => {
                let line = if header.is_empty() {
                    text.clone()
                } else {
                    format!("{header}: {text}")
                };
                let id = format!("msg-{}-{}", crate::time::now_unix(), short_hash(&line));
                self.add(NoticeKind::Message, id, line, None);
            }
            SocketEvent::TaskFailed { name } => {
                if !*self.conn.admin.peek() {
                    return;
                }
                let id = format!(
                    "task-{}-{}",
                    crate::time::now_unix() / 60,
                    short_hash(&name)
                );
                self.add(
                    NoticeKind::Admin,
                    id,
                    t("notices.task_failed").replace("{name}", &name),
                    Some(NoticeTarget::Server),
                );
            }
            SocketEvent::KeepAlive(_) => {}
        }
    }

    /// New items: films and new shows by name, episodes grouped per show.
    async fn added(self, ids: Vec<String>) {
        if !self.app.flag(NoticeKind::NewMedia.setting_id(), true) {
            return;
        }
        let Some(server) = self.conn.server() else {
            return;
        };
        let q = ItemQuery {
            limit: ids.len() as u32,
            ids,
            ..Default::default()
        };
        let Ok(page) = server.items(&q).await else {
            return;
        };
        for (id, text, target) in added_lines(&page.items) {
            self.add(NoticeKind::NewMedia, id, text, Some(target));
        }
    }

    /// Checks requests every few minutes while this account is active.
    async fn request_loop(self, generation: u64) {
        crate::time::sleep(FIRST_CHECK).await;
        while self.current(generation) {
            self.check_requests().await;
            crate::time::sleep(REQUEST_CHECK).await;
        }
    }

    async fn check_requests(self) {
        let features = self.requests.features.peek().clone();
        if !features.seerr {
            return;
        }
        let (Some(server), Some(account)) = (self.conn.server(), self.account.peek().clone())
        else {
            return;
        };
        let store = lumara_platform::storage::default_store();
        let mut seen: Seen = store
            .get(&seen_key(&account))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let gateway = crate::requests::gateway(&server);
        if let Ok(page) = gateway.requests(false, "all", 1).await {
            let before: HashMap<u64, SeenRequest> = seen.mine.iter().copied().collect();
            if seen.primed {
                for (id, change) in notify::request_changes(&before, &page.results) {
                    if let Some(r) = page.results.iter().find(|r| r.id == id) {
                        let (key, target) = match change {
                            RequestChange::Approved => {
                                ("notices.request_approved", NoticeTarget::Requests)
                            }
                            RequestChange::Declined => {
                                ("notices.request_declined", NoticeTarget::Requests)
                            }
                            RequestChange::Failed => {
                                ("notices.request_failed", NoticeTarget::Requests)
                            }
                            RequestChange::Available => (
                                "notices.request_available",
                                NoticeTarget::Title(r.media_type.clone(), r.tmdb_id),
                            ),
                        };
                        self.add(
                            NoticeKind::Request,
                            format!("req-{id}-{change:?}"),
                            t(key).replace("{title}", &r.title),
                            Some(target),
                        );
                    }
                }
            }
            // Keep what was known about requests beyond the first page.
            let mut all = before;
            all.extend(notify::remember(&page.results));
            seen.mine = all.into_iter().collect();
        }
        if *self.conn.admin.peek()
            && features.manage_requests
            && let Ok(page) = gateway.requests(true, "pending", 1).await
        {
            let known: HashSet<u64> = seen.pending.iter().copied().collect();
            let fresh: Vec<u64> = page
                .results
                .iter()
                .map(|r| r.id)
                .filter(|id| !known.contains(id))
                .collect();
            if seen.primed && !fresh.is_empty() {
                let text =
                    crate::i18n::count(fresh.len(), "notices.pending_one", "notices.pending_many");
                let id = format!(
                    "pending-{}",
                    fresh.iter().max().copied().unwrap_or_default()
                );
                self.add(NoticeKind::Admin, id, text, Some(NoticeTarget::Requests));
            }
            seen.pending = page.results.iter().map(|r| r.id).collect();
        }
        seen.primed = true;
        if let Ok(json) = serde_json::to_string(&seen) {
            let _ = store.set(&seen_key(&account), &json);
        }
    }

    /// A maintenance notice the plugin reports (state + start time), told once.
    pub fn maintenance(self, notice: &lumara_core::companion::MaintenanceNotice, text: String) {
        let id = format!(
            "maint-{}-{}",
            notice.state,
            notice.starts_utc.as_deref().unwrap_or_default()
        );
        self.add(NoticeKind::Message, id, text, None);
    }
}

/// Leaves one notification for each version, the newest. The list has the
/// newest first (`notify::trim`).
fn one_per_version(mut list: Vec<Notice>) -> Vec<Notice> {
    let mut seen = std::collections::HashSet::new();
    list.retain(|n| crate::whats_new::from_notice(&n.id).is_none_or(|v| seen.insert(v.id)));
    list
}

/// Lines for newly added items: "New: Dune", "New episode of Severance",
/// "3 new episodes of Severance". Other kinds (seasons, songs, extras) are
/// left out; they'd be noise.
fn added_lines(items: &[MediaItem]) -> Vec<(String, String, NoticeTarget)> {
    let mut out = Vec::new();
    let mut shows: Vec<(String, String, usize)> = Vec::new();
    for i in items {
        match i.kind {
            ItemKind::Movie | ItemKind::Series => out.push((
                format!("new-{}", i.id),
                t("notices.new_title").replace("{title}", &i.title),
                NoticeTarget::Item(i.id.clone()),
            )),
            ItemKind::Episode => {
                let Some(e) = &i.episode else { continue };
                match shows.iter_mut().find(|s| s.0 == e.series_id) {
                    Some(s) => s.2 += 1,
                    None => shows.push((e.series_id.clone(), e.series_name.clone(), 1)),
                }
            }
            _ => {}
        }
    }
    for (series_id, name, n) in shows {
        let text = if n == 1 {
            t("notices.new_episode").replace("{show}", &name)
        } else {
            t("notices.new_episodes")
                .replace("{n}", &n.to_string())
                .replace("{show}", &name)
        };
        out.push((
            format!("eps-{series_id}-{}-{n}", crate::time::now_unix() / 60),
            text,
            NoticeTarget::Item(series_id),
        ));
    }
    out
}

/// A short, stable tag for ids (FNV-1a; not security-relevant).
fn short_hash(text: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in text.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// The notifications context.
pub fn use_notices() -> Notices {
    use_context::<Notices>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::model::EpisodeInfo;

    fn item(id: &str, kind: ItemKind, title: &str, show: Option<(&str, &str)>) -> MediaItem {
        let mut i: MediaItem = serde_json::from_value(serde_json::json!({
            "id": id, "kind": "Movie", "title": title, "year": null, "overview": null,
            "tagline": null, "official_rating": null, "community_rating": null,
            "critic_rating": null, "runtime_minutes": null, "genres": [],
            "primary": null, "backdrop": null, "logo": null, "thumb": null,
            "series_primary": null, "episode": null,
            "user": {"played": false, "favorite": false, "progress_percent": null,
                     "resume_seconds": null, "unplayed_count": null},
            "people": [], "child_count": null
        }))
        .unwrap();
        i.kind = kind;
        i.episode = show.map(|(sid, name)| EpisodeInfo {
            series_id: sid.into(),
            series_name: name.into(),
            season: None,
            episode: None,
            season_id: None,
        });
        i
    }

    #[test]
    fn each_version_is_told_once() {
        let notice = |id: &str, at: i64| Notice {
            id: id.into(),
            kind: NoticeKind::Update,
            text: String::new(),
            target: None,
            at,
            read: true,
        };
        let list = vec![
            notice("new-43", 5),
            notice("updated-1.0.1", 4),
            notice("updated-1.0.1", 3),
            notice("new-42", 2),
            notice("updated-1.0.0", 1),
        ];
        let at: Vec<i64> = one_per_version(list).iter().map(|n| n.at).collect();
        assert_eq!(at, [5, 4, 2, 1], "the newest stays, and the order");
    }

    #[test]
    fn new_items_read_naturally_and_group_episodes() {
        let lines = added_lines(&[
            item("m", ItemKind::Movie, "Dune", None),
            item("e1", ItemKind::Episode, "Pilot", Some(("s", "Severance"))),
            item("e2", ItemKind::Episode, "Two", Some(("s", "Severance"))),
            item("e3", ItemKind::Episode, "One", Some(("b", "Bluey"))),
            item("a", ItemKind::Track, "Song", None),
        ]);
        let texts: Vec<&str> = lines.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(
            texts,
            [
                "New: Dune",
                "2 new episodes of Severance",
                "New episode of Bluey"
            ]
        );
        assert_eq!(lines[1].2, NoticeTarget::Item("s".into()));
    }
}
