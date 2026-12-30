//! The age rating at the start: once the controls have gone for the first time,
//! a line in the accent color grows in the corner where the title was and the
//! rating slides out from behind it. A few seconds later it leaves the same way.
//!
//! The stylesheet has the movement (`.lm-age-rating`); this decides when. It shows
//! once per film or episode, and never beside the controls.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::age_rating::{self, AgeRating};
use lumara_core::model::{ItemKind, MediaItem};

use super::ctl::Ctl;
use crate::i18n::t;
use crate::session::use_connection;
use crate::state::use_app;

/// From the controls starting to go to the line: they fade first.
const SETTLE: Duration = Duration::from_millis(600);
/// How long it's there, both movements included. In the stylesheet the rating
/// is back behind the line at 4.84 seconds and the line gone at 5.04; the rest
/// is for a TV that starts the movement late, so it's never cut short.
const SHOWN: Duration = Duration::from_millis(5300);
/// The rating's fade when the controls come back early.
const FADE: Duration = Duration::from_millis(160);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Waiting,
    Showing,
    Gone,
}

fn words(raw: Option<&str>) -> Option<String> {
    Some(match age_rating::read(raw?)? {
        AgeRating::Rated(r) => r,
        AgeRating::Unrated => t("player.not_rated").to_string(),
    })
}

/// `item` is `None` until the film is known. `opened`: its picture is there.
#[component]
pub fn Rating(item: Option<MediaItem>, opened: bool) -> Element {
    let ctl = use_context::<Ctl>();
    let conn = use_connection();
    let on = use_app().flag("playback.rating_at_start", true);
    let mut rating = use_signal(|| None::<String>);
    let mut asked = use_signal(|| false);
    let mut phase = use_signal(|| Phase::Waiting);

    use_effect(use_reactive!(|(item, on)| {
        let Some(item) = item.filter(|i| on && i.kind != ItemKind::Track && !*asked.peek()) else {
            return;
        };
        asked.set(true);
        let own = words(item.official_rating.as_deref());
        if own.is_some() {
            rating.set(own);
            return;
        }
        // Servers often have an episode's rating only on its show.
        let Some(show) = item
            .episode
            .map(|e| e.series_id)
            .filter(|id| !id.is_empty())
        else {
            return;
        };
        spawn(async move {
            let Some(server) = conn.server() else { return };
            // Without an answer there's just no rating.
            if let Ok(show) = server.item(&show).await {
                rating.set(words(show.official_rating.as_deref()));
            }
        });
    }));

    use_effect(use_reactive!(|opened| {
        let clear = move || !*ctl.visible.peek() && !*ctl.paused.peek();
        let due = opened && rating.read().is_some() && !(ctl.visible)() && !(ctl.paused)();
        if due && *phase.peek() == Phase::Waiting {
            spawn(async move {
                crate::time::sleep(SETTLE).await;
                if !clear() || *phase.peek() != Phase::Waiting {
                    return;
                }
                phase.set(Phase::Showing);
                crate::time::sleep(SHOWN).await;
                phase.set(Phase::Gone);
            });
        } else if (ctl.visible)() && *phase.peek() == Phase::Showing {
            spawn(async move {
                crate::time::sleep(FADE).await;
                phase.set(Phase::Gone);
            });
        }
    }));

    if phase() != Phase::Showing {
        return rsx! {};
    }
    let Some(text) = rating() else {
        return rsx! {};
    };
    rsx! {
        div { class: "lm-age-rating", role: "img", "aria-label": t("player.rated").replace("{rating}", &text),
            span { class: "lm-age-rating-line" }
            div { class: "lm-age-rating-clip",
                div { class: "lm-age-rating-text", "{text}" }
            }
        }
    }
}
