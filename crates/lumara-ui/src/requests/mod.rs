//! Requests, discovery, the watchlist, the calendar and downloads: the
//! client side of the Companion plugin's Seerr and *arr gateway.
//!
//! [`Requests`] is shared through context like [`crate::companion::Companion`]:
//! it loads what the signed-in person can use ([`RequestFeatures`]) and their
//! watchlist once per account, so the top bar, Home rows, title pages and
//! details pages read the same state without asking the server again.
//!
//! Everything here goes through the plugin (`lumara_integrations::Gateway`):
//! the device never talks to Seerr, TMDB or the *arr apps. A server without
//! the plugin, or without Seerr, gives empty features and the screens hide
//! these features instead of showing errors.

pub mod cards;
pub mod end_request;
pub mod report;
pub mod request_dialog;

use dioxus::prelude::*;
use lumara_core::requests::{
    ReleaseDate, ReleaseKind, RequestFeatures, WatchlistItem, WriteResult,
};
use lumara_core::settings::{Capability, SettingValue};
use lumara_integrations::Gateway;

use crate::session::{Connection, Server};
use crate::state::AppState;

/// Typed plugin calls for a signed-in server.
pub fn gateway(server: &Server) -> Gateway<'_> {
    Gateway::new(server.as_ref())
}

/// A plugin image address (`Lumara/Img/...`) made loadable, or `None`.
pub fn asset(server: &Server, relative: Option<&str>) -> Option<String> {
    relative.and_then(|r| server.companion_asset_url(r))
}

/// What to put on the watchlist.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchTarget {
    /// A library film or show (the plugin finds its TMDB id).
    Item(String),
    /// A title that may not be in the library.
    Title {
        /// "movie" or "tv".
        media_type: String,
        /// TMDB id.
        tmdb_id: u64,
        /// Title.
        title: String,
    },
}

/// Requests state shared through context.
#[derive(Clone, Copy)]
pub struct Requests {
    /// What the signed-in person can use (all `false` without the plugin).
    pub features: Signal<RequestFeatures>,
    /// Whether [`Requests::features`] has loaded for this account.
    pub loaded: Signal<bool>,
    /// The watchlist, newest first.
    pub watchlist: Signal<Vec<WatchlistItem>>,
    /// Goes up after a request, report or watchlist change, so screens showing
    /// statuses reload.
    pub revision: Signal<u64>,
    generation: Signal<u64>,
}

impl Requests {
    /// Empty state.
    pub fn init() -> Self {
        Self {
            features: Signal::new(RequestFeatures::default()),
            loaded: Signal::new(false),
            watchlist: Signal::new(Vec::new()),
            revision: Signal::new(0),
            generation: Signal::new(0),
        }
    }

    /// Forgets everything and loads the new account's features and watchlist.
    /// Called by the app whenever the active server changes.
    pub fn reload(mut self, server: Option<Server>) {
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        self.features.set(RequestFeatures::default());
        self.loaded.set(false);
        self.watchlist.set(Vec::new());
        set_caps(&RequestFeatures::default());
        let Some(server) = server else { return };
        spawn(async move {
            let features = gateway(&server).features().await.unwrap_or_default();
            if *self.generation.peek() != generation {
                return;
            }
            // The person's auto-request choice lives on the server (the plugin
            // acts on it); mirror it into the local setting before the sync
            // effect in `App` looks, so one device can't overwrite another's.
            if features.auto_request_seasons || features.auto_request_movies {
                let mut app = consume_context::<AppState>();
                let wanted = !features.auto_request_opt_out;
                if app.flag("requests.auto_request", true) != wanted {
                    app.set("requests.auto_request", SettingValue::Bool(wanted));
                }
            }
            set_caps(&features);
            self.features.set(features);
            self.loaded.set(true);
            self.refresh_watchlist_with(server, generation).await;
        });
    }

    /// Fetches the watchlist again (after a change, or when Home asks).
    pub fn refresh_watchlist(self) {
        let Some(server) = consume_context::<Connection>().server() else {
            return;
        };
        let generation = *self.generation.peek();
        spawn(async move { self.refresh_watchlist_with(server, generation).await });
    }

    async fn refresh_watchlist_with(mut self, server: Server, generation: u64) {
        // Older plugins (and servers without one) have no watchlist: stay empty.
        if let Ok(list) = gateway(&server).watchlist().await
            && *self.generation.peek() == generation
            && *self.watchlist.peek() != list
        {
            self.watchlist.set(list);
        }
    }

    /// Marks that a request, report or watchlist change happened.
    pub fn changed(mut self) {
        let next = *self.revision.peek() + 1;
        self.revision.set(next);
    }

    /// Whether a TMDB title is on the watchlist. Reads the signal.
    pub fn watching(&self, media_type: &str, tmdb_id: u64) -> bool {
        self.watchlist
            .read()
            .iter()
            .any(|w| w.media_type == media_type && w.tmdb_id == tmdb_id)
    }

    /// Whether a library item is on the watchlist. Reads the signal.
    pub fn watching_item(&self, item_id: &str) -> bool {
        self.watchlist
            .read()
            .iter()
            .any(|w| w.item_id.as_deref() == Some(item_id))
    }

    /// Adds to or removes from the watchlist, then reloads it. `on` is the
    /// state wanted. Returns the plugin's answer (its message explains a refusal).
    pub async fn set_watching(self, target: WatchTarget, on: bool) -> WriteResult {
        let failed = || WriteResult {
            ok: false,
            message: crate::i18n::t("requests.failed").to_string(),
        };
        let Some(server) = consume_context::<Connection>().server() else {
            return failed();
        };
        let g = gateway(&server);
        let result = match (&target, on) {
            (WatchTarget::Item(id), true) => g.watch_item(id).await,
            (
                WatchTarget::Title {
                    media_type,
                    tmdb_id,
                    title,
                },
                true,
            ) => g.watch_title(media_type, *tmdb_id, title).await,
            (
                WatchTarget::Title {
                    media_type,
                    tmdb_id,
                    ..
                },
                false,
            ) => g.unwatch(media_type, *tmdb_id).await,
            (WatchTarget::Item(id), false) => {
                // Removal is by TMDB id; the list knows it for library items.
                let entry = self
                    .watchlist
                    .peek()
                    .iter()
                    .find(|w| w.item_id.as_deref() == Some(id.as_str()))
                    .map(|w| (w.media_type.clone(), w.tmdb_id));
                match entry {
                    Some((m, t)) => g.unwatch(&m, t).await,
                    None => Ok(WriteResult {
                        ok: true,
                        message: String::new(),
                    }),
                }
            }
        };
        let generation = *self.generation.peek();
        self.refresh_watchlist_with(server.clone(), generation)
            .await;
        result.unwrap_or_else(|_| failed())
    }
}

/// Shows or hides the Requests settings section (and the auto-request
/// switch) by what this server offers.
fn set_caps(features: &RequestFeatures) {
    let mut app = consume_context::<AppState>();
    let mut caps = app.caps.peek().clone();
    let before = caps.clone();
    caps.remove(Capability::ServerRequests);
    caps.remove(Capability::ServerAutoRequest);
    if features.has_requests_screen() {
        caps.insert(Capability::ServerRequests);
    }
    if features.auto_request_seasons || features.auto_request_movies {
        caps.insert(Capability::ServerAutoRequest);
    }
    if caps != before {
        app.caps.set(caps);
    }
}

/// Returns the requests state from context.
pub fn use_requests() -> Requests {
    use_context::<Requests>()
}

/// A line under a request that says when the title comes out.
pub fn release_text(release: &ReleaseDate) -> Option<String> {
    // An episode has an air time, so its day depends on where the viewer is; a
    // film's release is a date everywhere (see `screens::requests::calendar`).
    let day = if release.date.contains('T') {
        crate::time::local_moment(&release.date)?.day
    } else {
        crate::time::days_of_ymd(&release.date)?
    };
    let key = release_key(release.kind, day < crate::time::today_days());
    let date = crate::time::date_text(day, crate::time::DateStyle::DayMonthYear);
    Some(crate::i18n::t(key).replace("{date}", &date))
}

fn release_key(kind: ReleaseKind, out: bool) -> &'static str {
    match (kind, out) {
        // These read the same before and after the day.
        (ReleaseKind::Cinema, _) => "requests.release.cinema",
        (ReleaseKind::Digital, _) => "requests.release.digital",
        (ReleaseKind::Disc, _) => "requests.release.disc",
        (_, true) => "requests.release.out",
        (ReleaseKind::Episode, false) => "requests.release.episode",
        (ReleaseKind::Release, false) => "requests.release.any",
    }
}

/// A request or report status in plain words, for cards and title pages.
pub fn status_label(status: lumara_core::requests::MediaStatus) -> Option<&'static str> {
    use lumara_core::requests::MediaStatus as S;
    match status {
        S::Available => Some(crate::i18n::t("requests.status.available")),
        S::Partial => Some(crate::i18n::t("requests.status.partial")),
        S::Pending => Some(crate::i18n::t("requests.status.pending")),
        S::Processing => Some(crate::i18n::t("requests.status.processing")),
        S::Blocked => Some(crate::i18n::t("requests.status.blocked")),
        S::Unknown | S::Deleted => None,
    }
}
