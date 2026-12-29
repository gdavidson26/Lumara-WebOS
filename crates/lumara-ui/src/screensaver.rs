//! The screen saver: artwork from the person's own libraries when a TV is left
//! alone, so nothing burns in and the room has something to look at.
//!
//! It never starts over a film (the player has a pause screen of its own) or
//! while the app is out of sight. Any button or a real movement of the pointer
//! ends it, and that press does nothing else. TVs have a screen saver too and
//! may start theirs first; Lumara can't tell and doesn't need to.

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

/// Waits for the TV to be left alone and shows the pictures. `playing` keeps
/// it away while the player is open.
#[component]
pub fn ScreenSaver(playing: bool) -> Element {
    let state = use_app();
    let idle = use_context::<Idle>();
    let mut on = use_signal(|| false);
    let mut busy = use_signal(|| playing);
    if *busy.peek() != playing {
        busy.set(playing);
    }
    use_future(move || {
        let idle = idle.clone();
        async move {
            loop {
                crate::time::sleep(CHECK_EVERY).await;
                // The time spent in the player, or away, doesn't count.
                if *busy.peek() || !lumara_platform::lifecycle::on_screen() {
                    idle.touch();
                } else if !*on.peek()
                    && is_due(&state.choice("tv.screensaver", "5"), idle.since_ms())
                {
                    on.set(true);
                }
            }
        }
    });
    if !on() || playing {
        return rsx! {};
    }
    rsx! { Pictures { onend: move |_| on.set(false) } }
}

/// One title's picture and name.
#[derive(Clone, PartialEq)]
struct Picture {
    image: String,
    logo: Option<String>,
    title: String,
}

/// The pictures, one after the other.
#[component]
fn Pictures(onend: EventHandler<()>) -> Element {
    let conn = use_connection();
    let focus = use_focus();
    let mut pictures = use_signal(Vec::<Picture>::new);
    // A running number of the picture that's wanted (they start over at the
    // end), and of the last two that have loaded: a new one fades in while the
    // old one, still there, fades out.
    let mut wanted = use_signal(|| 0usize);
    let mut shown = use_signal(|| (None::<usize>, None::<usize>));
    let (open, close) = (focus.clone(), focus);
    use_hook(move || open.push_modal(SCOPE));
    use_drop(move || close.pop_modal(SCOPE));
    use_future(move || async move {
        if let Some(server) = conn.server() {
            let query = ItemQuery {
                kinds: vec![ItemKind::Movie, ItemKind::Series],
                sort: SortOrder::Random,
                limit: PICTURES,
                ..Default::default()
            };
            let found = server.items(&query).await.map(|p| p.items);
            let list = found.unwrap_or_default().into_iter().filter_map(|item| {
                let (image, _, logo) = hero_images(&item);
                Some(Picture {
                    image: image?,
                    logo,
                    title: item.title,
                })
            });
            pictures.set(list.collect());
        }
        loop {
            crate::time::sleep(PICTURE_FOR).await;
            let next = wanted.peek().wrapping_add(1);
            wanted.set(next);
        }
    });
    let (before, now) = shown();
    let mut numbers: Vec<usize> = Vec::new();
    for n in [before, now, Some(wanted())].into_iter().flatten() {
        if !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    let list = pictures.read();
    let picture = |n: usize| (!list.is_empty()).then(|| list[n % list.len()].clone());
    let layers: Vec<(usize, Picture)> = numbers
        .into_iter()
        .filter_map(|n| picture(n).map(|p| (n, p)))
        .collect();
    // Without pictures (an empty library, no server) the time alone changes
    // sides on black.
    let caption = now.unwrap_or(wanted());
    let named = now.and_then(picture);
    let clock = crate::time::clock_in(0).unwrap_or_default();
    rsx! {
        Focusable { id: SCOPE, group: SCOPE.to_string(), class: "lm-saver", label: t("screensaver.label").to_string(),
            onactivate: move |_| onend.call(()),
            // Every button ends it and does nothing else.
            onkey: move |_: String| {
                onend.call(());
                true
            },
            for (i, p) in layers {
                img { key: "{i}", class: "lm-saver-picture", src: "{p.image}", alt: "", draggable: "false",
                    "data-shown": if Some(i) == now { "true" } else { "false" },
                    onload: move |_| {
                        let last = shown.peek().1;
                        if last != Some(i) {
                            shown.set((last, Some(i)));
                        }
                    },
                }
            }
            // The name changes sides with every picture, so it doesn't burn in.
            for n in [caption] {
                div { key: "{n}", class: "lm-saver-title", "data-side": if n % 2 == 0 { "left" } else { "right" },
                    if let Some(p) = &named {
                        if let Some(logo) = &p.logo {
                            img { src: "{logo}", alt: "{p.title}" }
                        } else {
                            span { "{p.title}" }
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
}
