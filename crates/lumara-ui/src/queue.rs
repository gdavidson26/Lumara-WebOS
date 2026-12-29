//! The play queue: "Play all" and "Shuffle" on a collection or playlist put
//! its titles here, and the player's "Up next" takes the next one from the
//! queue instead of the next episode.
//!
//! The queue follows the player rather than driving it: when the player
//! opens a title, [`PlayQueue::arrive`] moves the queue on if that title is
//! the queue's next one, and drops the queue if the viewer started something
//! else (so an old queue never hijacks "Up next" later).
//!
//! It also remembers which version (file) the viewer picked for titles that
//! come in several, for this visit, so Play uses it without the player's
//! route having to carry it.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};
use lumara_core::server::MediaServer;

use crate::app::Route;
use crate::music::MusicPlayer;
use crate::state::AppState;

/// Titles to play in order, and which one is playing.
#[derive(Debug, Clone, PartialEq)]
pub struct Queue {
    /// Playable titles, in play order.
    pub items: Vec<MediaItem>,
    /// The one playing (or about to).
    pub index: usize,
}

/// App-wide play queue (a context; see [`use_play_queue`]).
#[derive(Clone, Copy, PartialEq)]
pub struct PlayQueue {
    queue: Signal<Option<Queue>>,
    /// Item id -> chosen media source id.
    versions: Signal<std::collections::HashMap<String, String>>,
}

impl PlayQueue {
    /// Creates the empty queue. Called once by the root component.
    pub fn init() -> Self {
        Self {
            queue: Signal::new(None),
            versions: Signal::new(Default::default()),
        }
    }

    /// Replaces the queue with `items` (shuffled first if `shuffle`) and
    /// opens the player on the first one. Titles that can't be played on
    /// their own (a show inside a collection) are skipped.
    pub fn play(self, items: Vec<MediaItem>, shuffle: bool) {
        let mut items: Vec<MediaItem> =
            items.into_iter().filter(|i| i.kind.is_playable()).collect();
        if shuffle {
            shuffle_in_place(&mut items, seed());
        }
        self.start(items, 0);
    }

    /// Queues `items` (an album's tracks) and starts at the one with id
    /// `from`, so choosing a track plays the rest of the album after it.
    pub fn play_from(self, items: Vec<MediaItem>, from: &str) {
        let items: Vec<MediaItem> = items.into_iter().filter(|i| i.kind.is_playable()).collect();
        let index = items.iter().position(|i| i.id == from).unwrap_or(0);
        self.start(items, index);
    }

    /// Plays one title: a song goes to the music player (and keeps playing
    /// while you browse), anything else opens the full-screen player at the
    /// saved place `start` (seconds; 0 = the beginning).
    pub fn play_item(self, item: MediaItem, start: u64) {
        if item.kind == ItemKind::Track {
            if let Some(music) = try_consume_context::<MusicPlayer>() {
                music.play(vec![item], 0);
            }
            return;
        }
        let start = crate::viewing::resume_from(&consume_context::<AppState>(), start);
        let (nav, id) = (navigator(), item.id.clone());
        crate::scene::lights_down(&item, move || {
            nav.push(Route::Player { id, start });
        });
    }

    /// Plays a film or episode from its saved place, or a show's next episode.
    /// Returns `false` when there's nothing to play (everything watched, or
    /// the server didn't answer), so the caller can open the page instead.
    pub async fn play_title(self, server: &dyn MediaServer, item: MediaItem) -> bool {
        let item = if item.kind == ItemKind::Series {
            match server.next_in_show(&item.id).await {
                Ok(Some(next)) => next,
                _ => return false,
            }
        } else {
            item
        };
        if !item.kind.is_playable() {
            return false;
        }
        let at = item.user.resume_seconds.filter(|_| !item.user.played);
        self.play_item(item, at.unwrap_or(0));
        true
    }

    fn start(mut self, items: Vec<MediaItem>, index: usize) {
        let Some(id) = items.get(index).map(|i| i.id.clone()) else {
            return;
        };
        // Songs play in the background music player, which keeps its own
        // queue; this queue is for films and episodes.
        if items[index].kind == ItemKind::Track {
            if let Some(music) = try_consume_context::<MusicPlayer>() {
                music.play(items, index);
            }
            return;
        }
        let (nav, first) = (navigator(), items[index].clone());
        self.queue.set(Some(Queue { items, index }));
        crate::scene::lights_down(&first, move || {
            nav.push(Route::Player { id, start: 0 });
        });
    }

    /// Remembers the version (media source) to play for `item_id`.
    pub fn choose_version(mut self, item_id: &str, source_id: &str) {
        self.versions
            .write()
            .insert(item_id.to_string(), source_id.to_string());
    }

    /// The version chosen for `item_id`, if the viewer picked one.
    pub fn version_for(&self, item_id: &str) -> Option<String> {
        self.versions.peek().get(item_id).cloned()
    }

    /// The player opened `id`: step the queue forward if it's the queue's
    /// next title, keep it if it's the current one, otherwise drop it.
    pub fn arrive(mut self, id: &str) {
        let mut q = self.queue.write();
        let Some(queue) = q.as_mut() else {
            return;
        };
        if queue.items.get(queue.index).is_some_and(|i| i.id == id) {
            return;
        }
        if queue.items.get(queue.index + 1).is_some_and(|i| i.id == id) {
            queue.index += 1;
            return;
        }
        *q = None;
    }

    /// What comes after `id`: `Some(next)` when the queue is playing `id`
    /// (`Some(None)` at its end, so the player doesn't fall back to the next
    /// episode), or `None` when there's no queue for it.
    pub fn next_after(&self, id: &str) -> Option<Option<MediaItem>> {
        let q = self.queue.peek();
        let queue = q.as_ref()?;
        if queue.items.get(queue.index)?.id != id {
            return None;
        }
        Some(queue.items.get(queue.index + 1).cloned())
    }
}

/// The app's play queue.
pub fn use_play_queue() -> PlayQueue {
    use_context::<PlayQueue>()
}

/// A seed that differs between shuffles: the clock's milliseconds on the
/// web. Not for anything security-related; it only needs to look random.
pub(crate) fn seed() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1)
    }
}

/// Fisher–Yates shuffle driven by xorshift64, so it needs no random-number
/// crate (one less dependency in the WASM bundle).
pub(crate) fn shuffle_in_place<T>(items: &mut [T], seed: u64) {
    let mut state = seed | 1;
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::shuffle_in_place;

    #[test]
    fn shuffle_keeps_every_item_and_changes_order() {
        let mut v: Vec<u32> = (0..20).collect();
        shuffle_in_place(&mut v, 12345);
        let mut sorted = v.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(v, (0..20).collect::<Vec<_>>());
    }
}
