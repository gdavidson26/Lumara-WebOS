//! # Settings sync with the Companion plugin
//!
//! Keeps the active person's settings in step with their server, so every
//! device they use Lumara on looks and behaves the same, and applies the
//! defaults the server's admin chose. The rules (what syncs, what wins) live
//! in `lumara_core::settings::sync`; this module only moves documents:
//!
//! 1. When the account changes (or sync is switched on), the last copy saved
//!    on this device is applied at once, so start-up never waits on the
//!    network, then `GET /Lumara/Settings` replaces it.
//! 2. If the person has nothing saved on the server yet, this device's own
//!    choices become their saved settings (otherwise the admin's defaults
//!    would silently replace what they had set up).
//! 3. Changes made in Settings bump [`AppState::sync_rev`]; [`SettingsSync::save_soon`]
//!    waits a moment (a slider drag sends one request, not twenty) and saves
//!    the whole document with `PUT /Lumara/Settings`. A change still waiting
//!    when the account changes is saved at once, to the account it was made on.
//!
//! Everything goes only to the person's own server, through the normal
//! session, like the rest of the plugin's data (CLAUDE.md §10). Without the
//! plugin nothing happens and the switch in Settings > Privacy stays hidden.
//! Network work runs in detached tasks so a screen closing can't cancel a
//! save; `AppState` is held directly for that reason (see `companion.rs`).

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::http::Method;
use lumara_core::settings::Capability;
use lumara_core::settings::sync::SyncLayers;

use crate::session::{Account, Server};
use crate::state::AppState;

/// Prefix of this device's copy of each account's synced settings, so a
/// cold start (or a server that's briefly unreachable) still shows the
/// person's settings. Removed on sign-out with the account.
const CACHE_PREFIX: &str = "lumara.sync.v1.";

/// How long to wait after the last change before saving.
const SAVE_DELAY: Duration = Duration::from_millis(800);

/// Settings sync state shared through context.
#[derive(Clone, Copy)]
pub struct SettingsSync {
    app: AppState,
    /// The account and server being synced (`None`: sync off or signed out).
    target: Signal<Option<(String, Server)>>,
    /// Bumped on every reload so a slow answer for a previous account or a
    /// switched-off sync is dropped.
    generation: Signal<u64>,
    /// The [`AppState::sync_rev`] last saved (or handed to a save), so a reload
    /// can tell whether a change is still waiting.
    saved_rev: Signal<u64>,
}

impl SettingsSync {
    /// Idle state (nothing synced yet).
    pub fn init(app: AppState) -> Self {
        Self {
            app,
            target: Signal::new(None),
            generation: Signal::new(0),
            saved_rev: Signal::new(0),
        }
    }

    /// Starts syncing `account` on `server`, or stops when either is `None`
    /// or `enabled` is false. Called by the app root when any of them change.
    pub fn reload(mut self, server: Option<Server>, account: Option<Account>, enabled: bool) {
        // A change still waiting for its save belongs to the account being
        // left: save it now, with that account's document, before anything is
        // replaced. Waiting for the timer would send it to the next account
        // (or drop it, and the old cached copy would undo it on return).
        self.flush_pending();
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        let (Some(server), Some(account)) = (server, account) else {
            self.target.set(None);
            self.app.apply_synced(None);
            return;
        };
        let key = cache_key(&account);
        if enabled {
            self.target.set(Some((key.clone(), server.clone())));
            // Nothing of the previous account may stay in play while this
            // one's answer is on its way (its admin defaults, or a change
            // landing in its document).
            let cached = lumara_platform::storage::default_store().get(&key);
            self.app
                .apply_synced(cached.as_deref().map(SyncLayers::parse));
        } else {
            // The device already holds a copy of everything synced, so
            // stopping changes nothing on screen. The admin's defaults still
            // apply below this device's own choices once the answer is in.
            self.target.set(None);
            let defaults = self.app.synced.peek().clone().map(|mut l| {
                l.defaults_only = true;
                l
            });
            self.app.apply_synced(defaults);
        }
        // Asked even with sync off: the answer decides whether the switch
        // (and the admin's Defaults tab) is offered at all, so it can be
        // turned back on.
        dioxus::core::spawn_forever(async move {
            let answer = server.companion_call(Method::Get, "Settings", None).await;
            if *self.generation.peek() != generation {
                return;
            }
            let layers = match answer.as_deref().map(SyncLayers::parse_answer) {
                Ok(Some(layers)) => layers,
                // No plugin (or an answer that isn't the plugin's): no sync,
                // and no switch in Settings.
                Ok(None) | Err(CoreError::NoCompanion) => {
                    self.set_available(false);
                    self.target.set(None);
                    self.app.apply_synced(None);
                    lumara_platform::storage::default_store().remove(&key);
                    return;
                }
                // Offline or the server is having a moment: keep the copy.
                Err(_) => return,
            };
            self.set_available(true);
            let mut layers = layers;
            if !enabled {
                layers.defaults_only = true;
                self.app.apply_synced(Some(layers));
                return;
            }
            let seeded = layers.user.is_empty() && {
                layers.user = self.app.settings.peek().seed_doc();
                !layers.user.is_empty()
            };
            self.app.apply_synced(Some(layers.clone()));
            store_cache(&key, &layers);
            if seeded {
                self.save_now().await;
            }
        });
    }

    /// Saves the person's document shortly, unless another change comes in
    /// first (then that one saves). Called by the app root on every
    /// [`AppState::sync_rev`] bump.
    pub fn save_soon(self, rev: u64) {
        if self.target.peek().is_none() {
            return;
        }
        let generation = *self.generation.peek();
        dioxus::core::spawn_forever(async move {
            crate::time::sleep(SAVE_DELAY).await;
            if *self.generation.peek() != generation {
                return; // the reload in between saved it already
            }
            if *self.app.sync_rev.peek() != rev {
                return; // a later change will save
            }
            self.save_now().await;
        });
    }

    /// Saves the active account's document now.
    async fn save_now(mut self) {
        let rev = *self.app.sync_rev.peek();
        self.saved_rev.set(rev);
        let (Some(target), Some(layers)) =
            (self.target.peek().clone(), self.app.synced.peek().clone())
        else {
            return;
        };
        save(target, layers).await;
    }

    /// Starts saving a change that's still waiting, if there is one.
    fn flush_pending(mut self) {
        let rev = *self.app.sync_rev.peek();
        if rev == *self.saved_rev.peek() {
            return;
        }
        self.saved_rev.set(rev);
        let (Some(target), Some(layers)) =
            (self.target.peek().clone(), self.app.synced.peek().clone())
        else {
            return;
        };
        dioxus::core::spawn_forever(save(target, layers));
    }

    /// Shows or hides the sync switch in Settings > Privacy.
    fn set_available(mut self, on: bool) {
        let mut caps = self.app.caps.peek().clone();
        let before = caps.clone();
        if on {
            caps.insert(Capability::ServerSettingsSync);
        } else {
            caps.remove(Capability::ServerSettingsSync);
        }
        if caps != before {
            self.app.caps.set(caps);
        }
    }
}

/// Saves `layers` as the person's document on `target` (and on this device).
async fn save((key, server): (String, Server), layers: SyncLayers) {
    store_cache(&key, &layers);
    let body = layers.user.to_json();
    // On failure the document stays in the device's copy and the next change
    // or start-up sends it again. Nothing on screen is wrong, so no error is
    // shown.
    let _ = server
        .companion_call(Method::Put, "Settings", Some(body))
        .await;
}

/// Deletes this device's copy of `account`'s synced settings (sign-out).
pub fn forget(account: &Account) {
    lumara_platform::storage::default_store().remove(&cache_key(account));
}

fn cache_key(account: &Account) -> String {
    format!("{CACHE_PREFIX}{}:{}", account.server_id, account.user_id)
}

fn store_cache(key: &str, layers: &SyncLayers) {
    let _ = lumara_platform::storage::default_store().set(key, &layers.to_json());
}

/// Returns the settings sync state from context.
pub fn use_settings_sync() -> SettingsSync {
    use_context::<SettingsSync>()
}
