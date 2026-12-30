//! Which picture downloads next.
//!
//! A browser opens at most six connections to a server over plain http, and
//! everything shares them. A title page with sixteen cast photos the server
//! hadn't prepared yet used all six for many seconds; after Back, Home couldn't
//! even ask for its rows until they were done. So over http only a few
//! pictures download at a time, the ones on screen first, and a picture whose
//! page is left stops downloading ([`crate::media::Artwork`]).
//!
//! Over https a server normally speaks HTTP/2, which has no such limit, and
//! pictures there go straight to the browser.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use dioxus::prelude::*;

/// Pictures downloading at once: leaves two of the browser's six connections
/// for the app's own questions.
const AT_ONCE: usize = 4;

/// `true` when `src` has to share the browser's few connections.
pub fn takes_turns(src: &str) -> bool {
    src.starts_with("http:")
}

/// The order pictures download in. Pure; [`Place`] connects it to the screen.
#[derive(Debug, Default)]
struct Queue {
    loading: BTreeSet<u32>,
    on_screen: VecDeque<u32>,
    later: VecDeque<u32>,
}

impl Queue {
    /// `id` wants to download. Asking again with `on_screen` moves it ahead of
    /// those that aren't.
    fn ask(&mut self, id: u32, on_screen: bool) {
        if self.loading.contains(&id) || self.on_screen.contains(&id) {
            return;
        }
        if on_screen {
            self.later.retain(|other| *other != id);
            self.on_screen.push_back(id);
        } else if !self.later.contains(&id) {
            self.later.push_back(id);
        }
    }

    /// `id` was scrolled off the screen before its turn came: those on screen
    /// go first now, but it stays ahead of ones nobody has looked at.
    fn off_screen(&mut self, id: u32) {
        if self.on_screen.contains(&id) {
            self.on_screen.retain(|other| *other != id);
            self.later.push_front(id);
        }
    }

    /// `id` is in, failed, or isn't wanted any more.
    fn done(&mut self, id: u32) {
        self.loading.remove(&id);
        self.on_screen.retain(|other| *other != id);
        self.later.retain(|other| *other != id);
    }

    fn has_room(&self) -> bool {
        self.on_screen.is_empty() && self.later.is_empty() && self.loading.len() < AT_ONCE
    }

    /// The next one that may start, if there's room.
    fn next(&mut self) -> Option<u32> {
        if self.loading.len() >= AT_ONCE {
            return None;
        }
        let id = self
            .on_screen
            .pop_front()
            .or_else(|| self.later.pop_front())?;
        self.loading.insert(id);
        Some(id)
    }
}

/// The queue, and how to tell each picture in it that it may start.
#[derive(Default)]
struct Waiting {
    queue: Queue,
    may_start: BTreeMap<u32, Signal<bool>>,
    last_id: u32,
}

thread_local! {
    static WAITING: RefCell<Waiting> = RefCell::default();
}

/// Whether a picture nobody is looking at yet may download without holding up
/// one in the queue.
pub fn has_room() -> bool {
    WAITING.with_borrow(|w| w.queue.has_room())
}

/// Changes the queue, then starts whatever may start now.
fn with_queue(change: impl FnOnce(&mut Queue)) {
    // Collected first: setting a signal must not happen while the queue is
    // borrowed.
    let start: Vec<Signal<bool>> = WAITING.with_borrow_mut(|w| {
        change(&mut w.queue);
        std::iter::from_fn(|| w.queue.next())
            .filter_map(|id| w.may_start.get(&id).copied())
            .collect()
    });
    for mut signal in start {
        // Refused when that picture's page is being taken down right now; its
        // own `use_drop` then frees the place again.
        if let Ok(mut may) = signal.try_write() {
            *may = true;
        }
    }
}

/// One picture's place in the queue.
#[derive(Clone, Copy)]
pub struct Place {
    id: u32,
    may_start: Signal<bool>,
}

impl Place {
    /// Asks to download, ahead of others when it's `on_screen`.
    pub fn ask(self, on_screen: bool) {
        with_queue(|q| q.ask(self.id, on_screen));
    }

    /// Lets the ones on screen go first: this one was scrolled away.
    pub fn off_screen(self) {
        with_queue(|q| q.off_screen(self.id));
    }

    /// Lets the next one go: this one is in, or failed.
    pub fn done(self) {
        with_queue(|q| q.done(self.id));
    }

    /// Whether the download may start. Subscribes the caller.
    pub fn may_start(self) -> bool {
        (self.may_start)()
    }
}

/// A place for the calling component's picture, given up when it goes. Doesn't
/// ask for anything yet.
pub fn use_place() -> Place {
    let may_start = use_signal(|| false);
    let place = use_hook(move || {
        let id = WAITING.with_borrow_mut(|w| {
            w.last_id += 1;
            w.may_start.insert(w.last_id, may_start);
            w.last_id
        });
        Place { id, may_start }
    });
    use_drop(move || {
        WAITING.with_borrow_mut(|w| w.may_start.remove(&place.id));
        place.done();
    });
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(q: &mut Queue) -> Vec<u32> {
        std::iter::from_fn(|| q.next()).collect()
    }

    #[test]
    fn a_few_at_a_time_and_the_ones_on_screen_first() {
        let mut q = Queue::default();
        for id in 1..=8 {
            q.ask(id, id > 5);
        }
        assert_eq!(started(&mut q), [6, 7, 8, 1]);
        assert!(started(&mut q).is_empty());
        q.done(7);
        assert_eq!(started(&mut q), [2]);
    }

    #[test]
    fn has_room_once_nothing_waits() {
        let mut q = Queue::default();
        assert!(q.has_room());
        for id in 1..=4 {
            q.ask(id, false);
        }
        assert!(!q.has_room());
        assert_eq!(started(&mut q).len(), 4);
        assert!(!q.has_room());
        q.done(2);
        assert!(q.has_room());
    }

    #[test]
    fn coming_on_screen_moves_a_picture_ahead() {
        let mut q = Queue::default();
        for id in 1..=9 {
            q.ask(id, false);
        }
        assert_eq!(started(&mut q), [1, 2, 3, 4]);
        q.ask(9, true);
        q.ask(9, true);
        // Asking again while downloading changes nothing.
        q.ask(1, true);
        q.done(1);
        q.done(2);
        assert_eq!(started(&mut q), [9, 5]);
    }

    #[test]
    fn scrolling_past_a_picture_lets_the_ones_on_screen_go_first() {
        let mut q = Queue::default();
        for id in 1..=8 {
            q.ask(id, true);
        }
        q.ask(30, false);
        assert_eq!(started(&mut q), [1, 2, 3, 4]);
        // Everything so far scrolls away; the ones downloading carry on.
        for id in 1..=8 {
            q.off_screen(id);
        }
        q.ask(20, true);
        // One comes back into view.
        q.ask(7, true);
        for id in 1..=4 {
            q.done(id);
        }
        assert_eq!(started(&mut q), [20, 7, 8, 6]);
        q.done(20);
        q.done(7);
        assert_eq!(started(&mut q), [5, 30]);
    }

    #[test]
    fn leaving_a_page_makes_room() {
        let mut q = Queue::default();
        for id in 1..=16 {
            q.ask(id, true);
        }
        assert_eq!(started(&mut q).len(), AT_ONCE);
        for id in 1..=16 {
            q.done(id);
        }
        q.ask(20, true);
        assert_eq!(started(&mut q), [20]);
        assert!(q.on_screen.is_empty() && q.later.is_empty());
    }

    #[test]
    fn only_plain_http_takes_turns() {
        assert!(takes_turns("http://192.0.2.4:8096/Items/1/Images/Primary"));
        assert!(!takes_turns("https://example.org/Items/1/Images/Primary"));
        assert!(!takes_turns("data:image/png;base64,AA"));
    }
}
