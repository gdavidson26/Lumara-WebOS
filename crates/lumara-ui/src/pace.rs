//! Lets rows of cards arrive one card at a time instead of a row at a time.
//!
//! Building a card takes a 2020 LG about 60 ms the first time. A row of
//! fourteen in one go held everything up for most of a second, several times
//! over while Home was being opened (measured on a 65UN6950, webOS 5).
//!
//! Resting for a few milliseconds between cards isn't enough. Dioxus carries on
//! for as long as anything is ready, within one task of the browser, so rests
//! that run out meanwhile are caught up on without a picture in between. A
//! picture has to be drawn before the next card is built, and all rows share
//! one line, or six rows loading at once would each build one for every picture.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::poll_fn;
use std::task::{Poll, Waker};
use std::time::Duration;

use dioxus::prelude::*;

use crate::components::{CardStyle, PlaceholderCard};

/// Someone in the line.
struct Waiting {
    id: u64,
    /// Goes ahead of everyone who isn't.
    soon: bool,
    waker: Option<Waker>,
}

thread_local! {
    static LINE: RefCell<VecDeque<Waiting>> = const { RefCell::new(VecDeque::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

/// A place in the line, given up when dropped, so a card whose row goes away
/// while it waits holds nobody up.
struct Place(u64);

impl Place {
    fn new(soon: bool) -> Self {
        let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
        LINE.with(|line| {
            let mut line = line.borrow_mut();
            // Behind the others who can't wait. Whoever is at the front
            // already has a turn coming and keeps it.
            let at = if soon {
                line.iter()
                    .skip(1)
                    .position(|w| !w.soon)
                    .map_or(line.len(), |i| i + 1)
            } else {
                line.len()
            };
            let waker = None;
            line.insert(at, Waiting { id, soon, waker });
        });
        Self(id)
    }

    fn is_first(&self) -> bool {
        LINE.with(|line| line.borrow().front().is_some_and(|w| w.id == self.0))
    }

    /// Waits until everyone ahead has gone.
    async fn first(&self) {
        poll_fn(|cx| {
            if self.is_first() {
                return Poll::Ready(());
            }
            LINE.with(|line| {
                if let Some(w) = line.borrow_mut().iter_mut().find(|w| w.id == self.0) {
                    w.waker = Some(cx.waker().clone());
                }
            });
            Poll::Pending
        })
        .await;
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // Woken outside the borrow: a waker may come straight back here.
        let next = LINE.with(|line| {
            let mut line = line.borrow_mut();
            line.retain(|w| w.id != self.0);
            line.front_mut().and_then(|w| w.waker.take())
        });
        if let Some(waker) = next {
            waker.wake();
        }
    }
}

/// Waits for a turn to build something small: one for every picture drawn.
/// `soon` is for what's in view; the rest comes after it.
pub async fn turn(soon: bool) {
    let place = Place::new(soon);
    place.first().await;
    lumara_platform::perf::next_frame().await;
}

/// Between two looks at whether the line is empty.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// Looks in a row that have to find it empty: rows still waiting for the
/// server's answer join the line late.
const QUIET_LOOKS: u32 = 3;
/// Looks before going ahead regardless, about 15 seconds.
const MOST_LOOKS: u32 = 60;

/// Waits until nothing has been in line for a while: for work nobody is
/// looking at, which would only get in the way of what's still arriving.
pub async fn quiet() {
    let mut empty = 0;
    for _ in 0..MOST_LOOKS {
        crate::time::sleep(LOOK_EVERY).await;
        empty = if LINE.with(|line| line.borrow().is_empty()) {
            empty + 1
        } else {
            0
        };
        if empty == QUIET_LOOKS {
            return;
        }
    }
}

/// A card that waits for its turn, with a picture of a card (`held`) or
/// nothing in its place. Only the card itself is drawn when it comes: counting
/// up how many the row shows would go over the whole row for every card.
#[component]
pub fn Arriving(
    /// No waiting: the card is there from the start.
    now: bool,
    /// Its place shows before it does, so it's in view.
    held: Option<CardStyle>,
    children: Element,
) -> Element {
    let mut here = use_signal(|| now);
    use_future(move || async move {
        if !*here.peek() {
            turn(held.is_some()).await;
            here.set(true);
        }
    });
    if here() {
        return children;
    }
    match held {
        Some(style) => rsx! { PlaceholderCard { id: "", group: "", style, plain: true } },
        None => rsx! {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_came_first_goes_first() {
        let a = Place::new(false);
        let b = Place::new(false);
        assert!(a.is_first() && !b.is_first());
        drop(a);
        assert!(b.is_first());
    }

    #[test]
    fn leaving_the_line_holds_nobody_up() {
        let a = Place::new(false);
        let b = Place::new(false);
        let c = Place::new(false);
        drop(b);
        drop(a);
        assert!(c.is_first());
    }

    #[test]
    fn what_is_in_view_goes_ahead() {
        let first = Place::new(false);
        let later = Place::new(false);
        let soon = Place::new(true);
        let soon_too = Place::new(true);
        assert!(first.is_first(), "a turn that's coming isn't taken away");
        drop(first);
        assert!(soon.is_first());
        drop(soon);
        assert!(soon_too.is_first(), "in the order they came");
        drop(soon_too);
        assert!(later.is_first());
    }
}
