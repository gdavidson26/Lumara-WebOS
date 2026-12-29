//! Chapters while watching: a Chapters menu (stills, names, start times,
//! the playing one marked) that jumps to a chapter, and small notches on the
//! scrub bar where each chapter starts.
//!
//! Chapter stills come from the server when the library has chapter image
//! extraction on; without any, the list shows names and times only (and
//! the panel is narrower).

use dioxus::prelude::*;
use lumara_core::model::Chapter;

use super::Ctl;
use super::session::{Prepared, format_time};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::media::sized_url;

/// The chapter playing at `t` seconds: the last one starting at or before it.
pub fn current_chapter(chapters: &[Chapter], t: f64) -> Option<usize> {
    chapters.iter().rposition(|c| c.start <= t + 0.25)
}

/// Whether a title has chapters worth a menu (one chapter is just the film).
pub fn has_chapters(prepared: &Prepared) -> bool {
    prepared.item.chapters.len() > 1
}

/// Notches on the scrub track at each chapter start (except the first, at 0).
#[component]
pub fn ChapterMarks(chapters: Vec<Chapter>, duration: f64) -> Element {
    if duration <= 0.0 || chapters.len() < 2 {
        return rsx! {};
    }
    rsx! {
        for (i, c) in chapters.iter().enumerate().filter(|(_, c)| c.start > 0.5 && c.start < duration) {
            div {
                key: "{i}",
                class: "lm-scrub-chapter",
                style: "left: {(c.start / duration * 100.0).clamp(0.0, 100.0)}%",
                title: "{c.name}",
            }
        }
    }
}

/// The Chapters panel: choosing one jumps there and closes the panel.
#[component]
pub fn ChaptersPanel(prepared: Prepared) -> Element {
    let ctl = use_context::<Ctl>();
    let chapters = prepared.item.chapters.clone();
    // Servers without chapter images (the common case) get a plain list of
    // names and times; empty still boxes looked broken.
    let any_still = chapters.iter().any(|c| c.image.is_some());
    let playing = current_chapter(&chapters, (ctl.position)());
    let title = t("player.chapters");
    // Start on the playing chapter. The menu button focuses the first item
    // after ~32 ms; this runs just after it.
    let focus = crate::focus::use_focus();
    use_hook(move || {
        let Some(i) = playing else { return };
        dioxus::core::spawn_forever(async move {
            crate::time::sleep(std::time::Duration::from_millis(60)).await;
            focus.focus(&format!("player-chapter-{i}"));
        });
    });
    rsx! {
        div { class: if any_still { "lm-player-menu lm-player-chapters lm-glass" } else { "lm-player-menu lm-glass" },
            role: "dialog", "aria-label": "{title}",
            h2 { "{title}" }
            for (i, c) in chapters.into_iter().enumerate() {
                {
                    let start = c.start;
                    let src = c.image.as_ref().and_then(|img| sized_url(img, 7.0));
                    let time = format_time(start);
                    rsx! {
                        Focusable { key: "{i}", id: format!("player-chapter-{i}"), group: "player-menu".to_string(),
                            class: "lm-chapter-item", role: "menuitemradio", current: playing == Some(i),
                            label: format!("{} {time}", c.name),
                            onactivate: move |_| {
                                ctl.seek_to(start);
                                let mut m = ctl.menu;
                                m.set(None);
                                ctl.poke();
                            },
                            if any_still {
                                div { class: "lm-chapter-still",
                                    if let Some(s) = src { img { src: "{s}", alt: "", loading: "lazy" } }
                                }
                            }
                            span { class: "lm-chapter-text",
                                span { class: "lm-chapter-name", "{c.name}" }
                                span { class: "lm-menu-detail", "{time}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(start: f64) -> Chapter {
        Chapter {
            start,
            name: String::new(),
            image: None,
        }
    }

    #[test]
    fn finds_the_playing_chapter() {
        let c = [ch(0.0), ch(25.0), ch(50.0)];
        assert_eq!(current_chapter(&c, 0.0), Some(0));
        assert_eq!(current_chapter(&c, 24.5), Some(0));
        // A jump to 25.0 can report 24.98 straight after the seek.
        assert_eq!(current_chapter(&c, 24.9), Some(1));
        assert_eq!(current_chapter(&c, 25.0), Some(1));
        assert_eq!(current_chapter(&c, 80.0), Some(2));
        assert_eq!(current_chapter(&[], 3.0), None);
    }
}
