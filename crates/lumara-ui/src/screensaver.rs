//! The screen saver: artwork from the person's own libraries when a TV is left
//! alone, so nothing burns in and the room has something to look at.
//!
//! It never starts while a film plays or while the app is out of sight. A film
//! that's paused counts as left alone: the player's own pause screen comes
//! first, but it stands still, so after the chosen time this one covers it. Any
//! button or a real movement of the pointer ends it, and that press does
//! nothing else, so the film is still paused underneath. TVs have a screen
//! saver too and may start theirs first; Lumara can't tell and doesn't need to.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, SortOrder};

use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::media::hero_images;
use crate::session::use_connection;
use crate::state::use_app;

/// How often it's checked whether the TV has been left alone long enough.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// How long each picture stays.
const PICTURE_FOR: Duration = Duration::from_secs(14);
/// How long the change to the next one gets. The fades of `.lm-saver-picture`
/// and `.lm-saver-title` take 1.6 seconds, but a 2020 TV can start them half a
/// second late, and the old picture has to stay until it's covered.
const CHANGE_FOR: Duration = Duration::from_millis(2600);
/// How often a picture that isn't there yet is asked about again.
const WAIT_STEP: Duration = Duration::from_millis(500);
/// How many titles it takes turns between.
const PICTURES: u32 = 24;
/// The focus scope and id of the screen saver.
const SCOPE: &str = "screensaver";

/// When someone last pressed a button or moved the pointer. Not a signal:
/// every key press writes it and nothing has to be drawn again for that.
#[derive(Clone)]
pub struct Idle(Rc<Cell<f64>>);

impl Default for Idle {
    fn default() -> Self {
        Self(Rc::new(Cell::new(crate::time::now_ms())))
    }
}

impl Idle {
    /// Someone is there.
    pub fn touch(&self) {
        self.0.set(crate::time::now_ms());
    }

    fn since_ms(&self) -> f64 {
        crate::time::now_ms() - self.0.get()
    }
}

/// Whether `idle_ms` without a touch is long enough for the setting `after`
/// (minutes, or "off").
fn is_due(after: &str, idle_ms: f64) -> bool {
    after
        .parse::<f64>()
        .is_ok_and(|minutes| idle_ms >= minutes * 60_000.0)
}

/// Waits for the TV to be left alone and shows the pictures. The app's shell has
/// one and so has the player, which isn't inside the shell. `busy`: a film is
/// opening or playing, which keeps them away.
#[component]
pub fn ScreenSaver(#[props(default)] busy: bool) -> Element {
    let state = use_app();
    let idle = use_context::<Idle>();
    let mut on = use_signal(|| false);
    let mut running = use_signal(|| busy);
    if *running.peek() != busy {
        running.set(busy);
    }
    let waiting = idle.clone();
    use_future(move || {
        let idle = waiting.clone();
        async move {
            loop {
                crate::time::sleep(CHECK_EVERY).await;
                // The time a film played, or the app was away, doesn't count.
                if *running.peek() || !lumara_platform::lifecycle::on_screen() {
                    idle.touch();
                } else if !*on.peek()
                    && is_due(&state.choice("tv.screensaver", "5"), idle.since_ms())
                {
                    on.set(true);
                }
            }
        }
    });
    // The film goes on by itself (the server's remote control, a connection
    // that's back): the next pause starts counting from zero.
    use_effect(move || {
        if running() && *on.peek() {
            on.set(false);
        }
    });
    if !on() || busy {
        return rsx! {};
    }
    rsx! {
        Pictures {
            onend: move |_| {
                // A click isn't noted anywhere else, and the pictures would be
                // back within seconds.
                idle.touch();
                on.set(false);
            },
        }
    }
}

/// One title's picture and name.
#[derive(Clone, PartialEq)]
struct Picture {
    image: String,
    logo: Option<String>,
    title: String,
}

/// Whose turn it is. The numbers keep counting up; the titles start over at the
/// end.
///
/// The next picture is loaded while the current one is on, not when it's due:
/// a TV takes a moment to draw one, and a fade that starts before that is a
/// jump. Then it fades in on top of the old one, which stays solid until it's
/// covered. Two pictures fading at the same time add up to a flash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Turns {
    /// On its way out, underneath the current one.
    out: Option<usize>,
    now: Option<usize>,
    /// Loading out of sight. `None` during a change, so nothing else is going
    /// on while the pictures fade.
    next: Option<usize>,
    /// The next picture has loaded.
    ready: bool,
}

impl Turns {
    fn start() -> Self {
        Self {
            next: Some(0),
            ..Self::default()
        }
    }

    /// Picture `n` has loaded.
    fn loaded(&mut self, n: usize) {
        self.ready |= self.next == Some(n);
    }

    /// Picture `n` can't be loaded, so the one after it is tried.
    fn failed(&mut self, n: usize) {
        if self.next == Some(n) {
            self.next = Some(n.wrapping_add(1));
            self.ready = false;
        }
    }

    /// Starts the change, if the next picture is ready.
    fn change(&mut self) -> bool {
        if !self.ready || self.next.is_none() {
            return false;
        }
        *self = Self {
            out: self.now,
            now: self.next,
            next: None,
            ready: false,
        };
        true
    }

    /// The change is over: the old picture goes and the following one loads.
    fn settle(&mut self) {
        self.out = None;
        self.next = self.now.map(|n| n.wrapping_add(1));
    }

    /// Every picture on the page, with its state for the style sheet.
    fn on_page(self) -> impl Iterator<Item = (usize, &'static str)> {
        [(self.out, "out"), (self.now, "active"), (self.next, "next")]
            .into_iter()
            .filter_map(|(n, state)| n.map(|n| (n, state)))
    }
}

/// The pictures, one after the other.
#[component]
fn Pictures(onend: EventHandler<()>) -> Element {
    let conn = use_connection();
    let focus = use_focus();
    let mut pictures = use_signal(Vec::<Picture>::new);
    let mut turns = use_signal(Turns::start);
    // A picture that failed: the one after it is tried at the next step, so a
    // server that's gone isn't asked again and again without a pause.
    let mut broken = use_signal(|| None::<usize>);
    let (open, close) = (focus.clone(), focus);
    use_hook(move || open.push_modal(SCOPE));
    use_drop(move || close.pop_modal(SCOPE));
    use_future(move || async move {
        let find = || async move {
            let query = ItemQuery {
                kinds: vec![ItemKind::Movie, ItemKind::Series],
                sort: SortOrder::Random,
                limit: PICTURES,
                ..Default::default()
            };
            let found = conn.server()?.items(&query).await.ok()?.items;
            let list = found.into_iter().filter_map(|item| {
                let (image, _, logo) = hero_images(&item);
                Some(Picture {
                    image: image?,
                    logo,
                    title: item.title,
                })
            });
            Some(list.collect::<Vec<_>>())
        };
        // `None` until the server has answered: it's asked again before every
        // turn, or one lost request would leave the screen black all night.
        let mut answer = None;
        loop {
            if answer.is_none() {
                answer = find().await;
                if let Some(list) = answer.as_ref().filter(|l| !l.is_empty()) {
                    // From the first picture on, whatever the clock was at.
                    turns.set(Turns::start());
                    pictures.set(list.clone());
                }
            }
            // Worked out on a copy, so waiting doesn't draw anything again.
            let mut turn = *turns.peek();
            // Without pictures (an empty library, no server) the time alone
            // changes sides on black, and there's nothing to wait for.
            turn.ready |= pictures.peek().is_empty();
            if turn.change() {
                turns.set(turn);
                crate::time::sleep(CHANGE_FOR).await;
                turns.write().settle();
                crate::time::sleep(PICTURE_FOR - CHANGE_FOR).await;
                continue;
            }
            let failed = broken.take();
            if let Some(n) = failed {
                turns.write().failed(n);
            }
            crate::time::sleep(WAIT_STEP).await;
        }
    });
    let list = pictures.read();
    let picture = |n: usize| (!list.is_empty()).then(|| list[n % list.len()].clone());
    let layers: Vec<(usize, &str, Option<Picture>)> = turns()
        .on_page()
        .map(|(n, state)| (n, state, picture(n)))
        .collect();
    let clock = crate::time::clock_in(0).unwrap_or_default();
    rsx! {
        Focusable { id: SCOPE, group: SCOPE.to_string(), class: "lm-saver", label: t("screensaver.label").to_string(),
            onactivate: move |_| onend.call(()),
            // Every button ends it and does nothing else.
            onkey: move |_: String| {
                onend.call(());
                true
            },
            for (n, state, image) in layers.iter().filter_map(|(n, s, p)| p.as_ref().map(|p| (*n, *s, &p.image))) {
                img { key: "{n}", class: "lm-saver-picture", src: "{image}", alt: "", draggable: "false",
                    "data-state": state,
                    onload: move |_| turns.write().loaded(n),
                    onerror: move |_| broken.set(Some(n)),
                }
            }
            div { class: "lm-saver-shade" }
            // The name changes sides with every picture, so it doesn't burn in.
            for (n, state, picture) in layers.iter() {
                div { key: "{n}", class: "lm-saver-title", "data-state": *state,
                    "data-side": if n % 2 == 0 { "left" } else { "right" },
                    if let Some(p) = picture {
                        if let Some(logo) = &p.logo {
                            img { src: "{logo}", alt: "{p.title}" }
                        } else {
                            span { "{p.title}" }
                        }
                    } else {
                        // Nobody is signed in, or the library is empty: black
                        // with a clock alone looks like a TV that crashed.
                        span { class: "lm-saver-brand",
                            img { src: crate::brand::entry_mark(), alt: "" }
                            span { "{t(\"app.name\")}" }
                        }
                    }
                    // As old as the picture, which is recent enough.
                    span { class: "lm-saver-clock", "{clock}" }
                }
            }
        }
        FocusSaver {}
        PointerWatch { onmove: move |_| onend.call(()) }
    }
}

/// Moves the selection onto the screen saver once it's on the page.
#[component]
fn FocusSaver() -> Element {
    let focus = use_focus();
    use_hook(move || {
        spawn(async move {
            for _ in 0..12 {
                crate::time::sleep(Duration::from_millis(25)).await;
                if focus.focus(SCOPE) {
                    return;
                }
            }
        })
    });
    rsx! {}
}

/// Ends the screen saver when the pointer has really moved. The first position
/// it reports is only where it was lying.
#[component]
fn PointerWatch(onmove: EventHandler<()>) -> Element {
    let mut start = use_signal(|| None::<(f64, f64)>);
    rsx! {
        div { class: "lm-saver-catch", "aria-hidden": "true",
            onmousemove: move |evt: MouseEvent| {
                let p = evt.screen_coordinates();
                let from = *start.peek();
                match from {
                    None => start.set(Some((p.x, p.y))),
                    Some((x, y)) if (p.x - x).abs() + (p.y - y).abs() > 6.0 => onmove.call(()),
                    Some(_) => {}
                }
            },
            onclick: move |_| onmove.call(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_after_the_chosen_minutes() {
        assert!(!is_due("5", 4.9 * 60_000.0));
        assert!(is_due("5", 5.0 * 60_000.0));
        assert!(!is_due("off", 1.0e12));
    }

    fn states(t: Turns) -> Vec<(usize, &'static str)> {
        t.on_page().collect()
    }

    #[test]
    fn the_next_picture_is_loaded_before_its_turn() {
        let mut t = Turns::start();
        assert!(!t.change(), "nothing has loaded yet");
        t.loaded(0);
        assert!(t.change());
        assert_eq!(states(t), [(0, "active")]);
        t.settle();
        assert_eq!(states(t), [(0, "active"), (1, "next")]);
        // Not ready: the current one stays.
        assert!(!t.change());
        t.loaded(1);
        assert!(t.change());
        // Only the two that change are on the page.
        assert_eq!(states(t), [(0, "out"), (1, "active")]);
        t.settle();
        assert_eq!(states(t), [(1, "active"), (2, "next")]);
    }

    #[test]
    fn a_picture_that_fails_is_skipped() {
        let mut t = Turns::start();
        t.loaded(0);
        t.change();
        t.settle();
        t.failed(1);
        assert_eq!(states(t), [(0, "active"), (2, "next")]);
        // Late news about another picture changes nothing.
        t.loaded(1);
        t.failed(1);
        assert!(!t.change());
        t.loaded(2);
        assert!(t.change());
    }
}
