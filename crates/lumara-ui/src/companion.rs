//! The signed-in person's Companion plugin data, shared by every screen:
//! whether the plugin is there at all, and their Hidden, Spoiler Guard and
//! bookmark lists.
//!
//! Lists are loaded once per account when the connection becomes ready and
//! kept in signals, so Home can filter hidden titles and the player can draw
//! bookmark marks without asking the server again. A change updates the
//! signal at once (the UI never waits on the network) and then saves the whole
//! list to the plugin. If the save fails, the list is reloaded from the server
//! so the screen never shows something that wasn't saved.
//!
//! Without the plugin, `available` stays false and screens hide these
//! features; nothing here ever shows an error for a missing plugin.
//!
//! It also keeps the plugin's public status (`info`): the admin's maintenance
//! notice and branding. That's refreshed every couple of minutes so a notice
//! appears (and a lockout lifts) without reloading the app.
//!
//! Network work runs in detached tasks (`spawn_forever`), not tasks owned by
//! the calling component: Hide, Spoiler Guard and bookmark changes are often
//! made from a card's actions menu, which closes at once, and a task tied to
//! it was cancelled before the save went out (the title came back on reload).
//! Detached tasks run outside the app's context tree, so nothing here looks up
//! context from inside one; `AppState` is held directly instead.

use dioxus::prelude::*;
use lumara_core::companion::{Bookmark, CompanionInfo, ListDoc, ListedTitle, UserList};
use lumara_core::model::MediaItem;

use crate::session::{Connection, Server};
use crate::state::AppState;

/// Companion state shared through context.
#[derive(Clone, Copy)]
pub struct Companion {
    /// The server has the Companion plugin and the lists have loaded.
    pub available: Signal<bool>,
    /// Titles hidden from Home, rows and libraries.
    pub hidden: Signal<ListDoc<ListedTitle>>,
    /// Shows under Spoiler Guard.
    pub spoiler: Signal<ListDoc<ListedTitle>>,
    /// Timeline bookmarks.
    pub bookmarks: Signal<ListDoc<Bookmark>>,
    /// The plugin's public status (maintenance notice, branding), if known.
    pub info: Signal<Option<CompanionInfo>>,
    /// App state, held so the branding accent can be set from a detached task
    /// (context lookups there would miss the app's providers).
    app: AppState,
    /// Bumped on every account switch so a slow load for the previous
    /// account can't overwrite the new one's lists.
    generation: Signal<u64>,
}

impl Companion {
    /// Empty state (no plugin known yet).
    pub fn init(app: AppState) -> Self {
        Self {
            available: Signal::new(false),
            hidden: Signal::new(ListDoc::default()),
            spoiler: Signal::new(ListDoc::default()),
            bookmarks: Signal::new(ListDoc::default()),
            info: Signal::new(None),
            app,
            generation: Signal::new(0),
        }
    }

    /// Forgets everything and, if signed in, loads the new account's lists.
    /// Called by the app whenever the active server changes.
    pub fn reload(mut self, server: Option<Server>) {
        let generation = *self.generation.peek() + 1;
        self.generation.set(generation);
        self.available.set(false);
        self.hidden.set(ListDoc::default());
        self.spoiler.set(ListDoc::default());
        self.bookmarks.set(ListDoc::default());
        self.set_info(None);
        let Some(server) = server else { return };
        dioxus::core::spawn_forever(async move {
            let Ok(Some(info)) = server.companion_info().await else {
                return;
            };
            if *self.generation.peek() != generation {
                return;
            }
            self.set_info(Some(info));
            // Three small requests; failures leave that list empty.
            let hidden = server.user_list(UserList::Hidden).await;
            let spoiler = server.user_list(UserList::Spoiler).await;
            let bookmarks = server.user_list(UserList::Bookmarks).await;
            if *self.generation.peek() != generation {
                return;
            }
            // The lists were just reset to empty; only touch a signal when
            // there's something in it, so screens that filter on it (the
            // spotlight refetches) don't reload for nothing.
            let hidden = ListDoc::parse(hidden.as_deref().unwrap_or("{}"));
            if !hidden.items.is_empty() {
                self.hidden.set(hidden);
            }
            let spoiler = ListDoc::parse(spoiler.as_deref().unwrap_or("{}"));
            if !spoiler.items.is_empty() {
                self.spoiler.set(spoiler);
            }
            let bookmarks = ListDoc::parse(bookmarks.as_deref().unwrap_or("{}"));
            if !bookmarks.items.is_empty() {
                self.bookmarks.set(bookmarks);
            }
            self.available.set(true);
        });
    }

    /// Fetches the plugin's status again (called every couple of minutes).
    /// When a lockout has just ended, the lists are loaded again too, since
    /// the server refused them while it lasted.
    pub fn refresh_info(mut self) {
        let Some(server) = consume_context::<Connection>().server() else {
            return;
        };
        let generation = *self.generation.peek();
        dioxus::core::spawn_forever(async move {
            let Ok(Some(info)) = server.companion_info().await else {
                return;
            };
            if *self.generation.peek() != generation {
                return;
            }
            let was_locked = self
                .info
                .peek()
                .as_ref()
                .is_some_and(|i| i.maintenance.is_active() && i.maintenance.lock_out);
            let locked = info.maintenance.is_active() && info.maintenance.lock_out;
            let changed = self.info.peek().as_ref() != Some(&info);
            if changed {
                self.set_info(Some(info));
            }
            if was_locked && !locked {
                self.reload(Some(server));
            }
        });
    }

    /// Stores the status and passes the branding accent to the theme.
    fn set_info(&mut self, info: Option<CompanionInfo>) {
        let accent = info
            .as_ref()
            .map(|i| i.branding.accent.clone())
            .filter(|a| !a.is_empty());
        if *self.app.server_accent.peek() != accent {
            self.app.server_accent.set(accent);
        }
        self.info.set(info);
    }

    /// Whether the server is in maintenance with only admins allowed, and the
    /// viewer isn't an admin. Reads the signal.
    pub fn locked_out(&self, admin: bool) -> bool {
        !admin
            && self
                .info
                .read()
                .as_ref()
                .is_some_and(|i| i.maintenance.is_active() && i.maintenance.lock_out)
    }

    /// Whether `id` is hidden. Reads the signal, so callers re-render on change.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.read().contains(id)
    }

    /// Whether `item` should appear in Home rows and libraries: not hidden
    /// itself, and for episodes, not part of a hidden show.
    pub fn visible(&self, item: &MediaItem) -> bool {
        let hidden = self.hidden.read();
        !hidden.contains(&item.id)
            && !item
                .episode
                .as_ref()
                .is_some_and(|e| hidden.contains(&e.series_id))
    }

    /// Whether `item` belongs in Continue watching / Next up: visible, and not
    /// removed from those rows (itself or, for episodes, its show).
    pub fn visible_in_resume(&self, item: &MediaItem) -> bool {
        let hidden = self.hidden.read();
        !hidden.hides_from_resume(&item.id)
            && !item
                .episode
                .as_ref()
                .is_some_and(|e| hidden.hides_from_resume(&e.series_id))
    }

    /// Whether `id` was removed from Continue watching (only).
    pub fn is_removed_from_resume(&self, id: &str) -> bool {
        self.hidden.read().removed_from_resume(id)
    }

    /// Removes a title from Continue watching and Next up, keeping its progress.
    pub fn remove_from_resume(mut self, id: &str, name: &str) {
        if self.hidden.write().remove_from_resume(id, name) {
            self.save(UserList::Hidden);
        }
    }

    /// Puts titles back in Continue watching (called when one starts playing,
    /// so watching it again brings it back, as people expect).
    pub fn restore_to_resume(mut self, ids: &[&str]) {
        if !self
            .hidden
            .peek()
            .items
            .iter()
            .any(|t| ids.contains(&t.id.as_str()))
        {
            return;
        }
        if self.hidden.write().restore_to_resume(ids) {
            self.save(UserList::Hidden);
        }
    }

    /// Whether a show is under Spoiler Guard.
    pub fn is_guarded(&self, series_id: &str) -> bool {
        self.spoiler.read().contains(series_id)
    }

    /// Hides or unhides a title; returns whether it is now hidden.
    pub fn toggle_hidden(mut self, id: &str, name: &str) -> bool {
        let now = self.hidden.write().toggle(id, name);
        self.save(UserList::Hidden);
        now
    }

    /// Turns Spoiler Guard on or off for a show; returns whether it is on.
    pub fn toggle_spoiler(mut self, series_id: &str, name: &str) -> bool {
        let now = self.spoiler.write().toggle(series_id, name);
        self.save(UserList::Spoiler);
        now
    }

    /// Adds a bookmark; `false` if one already sits right there.
    pub fn add_bookmark(mut self, bookmark: Bookmark) -> bool {
        let added = self.bookmarks.write().add(bookmark);
        if added {
            self.save(UserList::Bookmarks);
        }
        added
    }

    /// Removes a bookmark.
    pub fn remove_bookmark(mut self, item: &str, t: f64) {
        self.bookmarks.write().remove(item, t);
        self.save(UserList::Bookmarks);
    }

    /// Saves one list in the background; reloads everything if that fails.
    /// Detached so the save survives the menu or button that asked for it.
    fn save(self, list: UserList) {
        let json = match list {
            UserList::Hidden => self.hidden.peek().to_json(),
            UserList::Spoiler => self.spoiler.peek().to_json(),
            UserList::Bookmarks => self.bookmarks.peek().to_json(),
        };
        let conn = consume_context::<Connection>();
        let Some(server) = conn.server() else { return };
        let generation = *self.generation.peek();
        dioxus::core::spawn_forever(async move {
            // After an account switch the lists on screen are someone else's:
            // reloading from this server would show them this account's.
            if server.save_user_list(list, json).await.is_err()
                && *self.generation.peek() == generation
            {
                self.reload(Some(server));
            }
        });
    }
}

/// Returns the Companion state from context.
pub fn use_companion() -> Companion {
    use_context::<Companion>()
}
