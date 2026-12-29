//! The spotlight: the large banner at the top of Home, taking turns between
//! your newest films and shows.
//!
//! - **What it shows:** films and shows, alternating between the two (so a
//!   batch of new films doesn't crowd out the shows), skipping any without
//!   backdrop art. Which titles is the `home.hero_mix` setting: by default a
//!   shuffled pool of recent additions and random picks from the library,
//!   drawn again every time Home opens (a refresh, coming back from a
//!   video), so it isn't the same five each time; "newest" keeps the latest
//!   additions; "random" draws from the whole library. How many is
//!   `home.hero_count` (2 to 10, default 5); when there are none it falls
//!   back to what you're watching.
//! - **Changing slides:** every `home.hero_interval` seconds the next title
//!   fades in over the current one, but only once its picture is ready. Pointing at the banner pauses it, and so does
//!   scrolling it out of sight. Under the banner a pill
//!   marks the current title and fills up as its time runs out; a dot stands
//!   for each of the others and can be clicked to jump to it.
//! - **Cost on TVs:** only the current, previous (while it's covered) and next
//!   (so its picture and logo are ready) slides are in the page. The one after
//!   that is added when the fades have ended, because decoding a full-screen
//!   picture during the fade makes a 2020 TV drop most of it. The timer redraws
//!   nothing until the slide changes; the pill's fill is a CSS animation.

use std::collections::VecDeque;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};

use crate::app::Route;
use crate::companion::use_companion;
use crate::components::Button;
use crate::i18n::t;
use crate::icons::Icon;
use crate::media::{Artwork, TitleLogo, backdrop_url, hero_images, use_backdrop};
use crate::screens::home::meta_line;
use crate::session::use_connection;

/// How long the crossfade takes, in ms. Keep in step with
/// `.lm-hero-layer` in the CSS.
const FADE_MS: u64 = 900;

/// How long the page background takes to follow, in ms. It waits for the
/// banner's own fade, and the slide after next waits for both: a 2020 TV draws
/// one full-screen fade smoothly, not two.
const BACKDROP_MS: u64 = 1000;

/// How often the auto-advance timer checks the clock.
const TICK_MS: u64 = 100;

/// The longest step the timer counts, in ms. A page that was asleep (another
/// app in front) comes back to the title it left, not straight to the next.
const MAX_STEP_MS: f64 = 1000.0;

/// How far down, in screen heights, the page is when most of the banner is out
/// of sight. It waits from there: a running pill makes a TV draw the whole
/// screen again for every frame (measured on a 2020 LG), and changing titles
/// would change the page background under the rows.
const OUT_OF_SIGHT: f64 = 0.4;

/// How long to wait for the next title's picture before changing without it.
const PICTURE_WAIT_MS: u64 = 4000;

/// Picks up to `n` slides from items sorted newest first: films and shows
/// alternately (falling back to whichever is left), only ones with a backdrop.
pub fn pick_slides(items: Vec<MediaItem>, n: usize) -> Vec<MediaItem> {
    let (mut films, mut shows): (VecDeque<MediaItem>, VecDeque<MediaItem>) = items
        .into_iter()
        .filter(|i| i.backdrop.is_some())
        .filter(|i| matches!(i.kind, ItemKind::Movie | ItemKind::Series))
        .partition(|i| i.kind == ItemKind::Movie);
    let mut out = Vec::with_capacity(n);
    let mut film_turn = true;
    while out.len() < n && !(films.is_empty() && shows.is_empty()) {
        let next = if film_turn {
            films.pop_front().or_else(|| shows.pop_front())
        } else {
            shows.pop_front().or_else(|| films.pop_front())
        };
        out.extend(next);
        film_turn = !film_turn;
    }
    out
}

/// Combines the recent and random lists into one pool, without repeats.
/// With `shuffle` the pool is shuffled (by `seed`), so each visit to Home
/// starts the spotlight on a different set; without it the recent list
/// keeps its newest-first order.
pub fn slide_pool(
    recent: Vec<MediaItem>,
    random: Vec<MediaItem>,
    shuffle: bool,
    seed: u64,
) -> Vec<MediaItem> {
    let mut pool: Vec<MediaItem> = Vec::with_capacity(recent.len() + random.len());
    for item in recent.into_iter().chain(random) {
        if !pool.iter().any(|p| p.id == item.id) {
            pool.push(item);
        }
    }
    if shuffle {
        crate::queue::shuffle_in_place(&mut pool, seed);
    }
    pool
}

/// The banner. `count` and `interval` (seconds) come from Settings; Home
/// remounts this when `count` changes so the slides are fetched again.
#[component]
pub fn Spotlight(count: usize, interval: u64, mix: String) -> Element {
    let conn = use_connection();
    let nav = navigator();
    let queue = consume_context::<crate::queue::PlayQueue>();
    let mut backdrop = use_backdrop();
    let companion = use_companion();
    let slides = use_resource(move || {
        // Read outside the future so hiding a title picks new slides.
        let hidden = companion.hidden.read().clone();
        let mix = mix.clone();
        async move {
            let server = conn.server()?;
            // Extra in each list, since some won't have backdrop art.
            let query = |sort, limit: usize| ItemQuery {
                kinds: vec![ItemKind::Movie, ItemKind::Series],
                sort,
                limit: limit as u32,
                ..Default::default()
            };
            let recent = if mix == "random" {
                Vec::new()
            } else {
                // "newest" needs just enough; the mix draws from a wider
                // recent pool so it varies between visits.
                let n = if mix == "newest" {
                    count * 4
                } else {
                    count * 6
                };
                server
                    .items(&query(SortOrder::DateAdded, n))
                    .await
                    .map(|p| p.items)
                    .unwrap_or_default()
            };
            let random = if mix == "newest" {
                Vec::new()
            } else {
                server
                    .items(&query(SortOrder::Random, count * 4))
                    .await
                    .map(|p| p.items)
                    .unwrap_or_default()
            };
            let pool: Vec<MediaItem> =
                slide_pool(recent, random, mix != "newest", crate::queue::seed())
                    .into_iter()
                    .filter(|i| !hidden.contains(&i.id))
                    .collect();
            let mut picked = pick_slides(pool, count);
            if picked.is_empty() {
                picked = server.continue_watching(1).await.unwrap_or_default();
            }
            Some(picked)
        }
    });

    let mut index = use_signal(|| 0usize);
    // The slide being covered, kept in the page until the new one is opaque.
    let mut leaving = use_signal(|| None::<usize>);
    // The slide being made ready, invisible, for the next change.
    let mut upcoming = use_signal(|| 1usize);
    // Titles whose picture has arrived.
    let mut ready = use_signal(Vec::<String>::new);
    // Counts changes, so one that was overtaken by a click on a dot stops.
    let mut change = use_hook(|| CopyValue::new(0u32));
    let mut hovering = use_signal(|| false);
    let mut out_of_sight = use_signal(|| false);

    let slide = move |i: usize| {
        slides
            .peek()
            .as_ref()
            .and_then(|s| s.as_ref())
            .and_then(|s| s.get(i).map(|m| (m.id.clone(), s.len())))
    };
    let mut go_to = move |next: usize| {
        if next == *index.peek() {
            return;
        }
        let Some((id, n)) = slide(next) else { return };
        let turn = change.peek().wrapping_add(1);
        change.set(turn);
        spawn(async move {
            if *upcoming.peek() != next {
                upcoming.set(next);
            }
            let mut waited = 0;
            while !ready.peek().contains(&id) && waited < PICTURE_WAIT_MS {
                crate::time::sleep(Duration::from_millis(50)).await;
                waited += 50;
            }
            // Drawn once while it's invisible, or there is nothing to fade from.
            crate::time::sleep(Duration::from_millis(50)).await;
            if *change.peek() != turn {
                return;
            }
            let cur = *index.peek();
            leaving.set(Some(cur));
            index.set(next);
            crate::time::sleep(Duration::from_millis(FADE_MS)).await;
            if *change.peek() == turn {
                leaving.set(None);
            }
            crate::time::sleep(Duration::from_millis(BACKDROP_MS)).await;
            if *change.peek() == turn {
                upcoming.set((next + 1) % n);
            }
        });
    };

    // Auto-advance. Time only counts while the banner is in sight and the
    // pointer isn't on it,
    // and starts over whenever the slide changes (a click on a dot too). It
    // goes by the clock, not by counting ticks: a busy TV's ticks run late, and
    // the pill then sat full while the banner seemed to hang.
    use_future(move || async move {
        let mut seen = *index.peek();
        let mut elapsed = 0.0;
        let mut last = crate::time::now_ms();
        loop {
            crate::time::sleep(Duration::from_millis(TICK_MS)).await;
            let now = crate::time::now_ms();
            let step = (now - last).clamp(0.0, MAX_STEP_MS);
            last = now;
            let n = slides
                .peek()
                .as_ref()
                .and_then(|s| s.as_ref())
                .map_or(0, Vec::len);
            let cur = *index.peek();
            if cur != seen {
                seen = cur;
                elapsed = 0.0;
            }
            let hidden = lumara_platform::reveal::scrolled() > OUT_OF_SIGHT;
            if hidden != *out_of_sight.peek() {
                out_of_sight.set(hidden);
            }
            if n < 2 || hidden || *hovering.peek() {
                continue;
            }
            elapsed += step;
            if elapsed >= interval as f64 * 1000.0 {
                elapsed = 0.0;
                go_to((cur + 1) % n);
            }
        }
    });

    let list = match slides.read().clone() {
        Some(Some(list)) if !list.is_empty() => list,
        // Nothing with a wide picture: the rows start at the top of the page.
        Some(_) => return rsx! {},
        None => return rsx! { div { class: "lm-spotlight lm-spotlight-empty" } },
    };
    let n = list.len();
    let cur = index().min(n - 1);
    let out = leaving().filter(|i| *i < n && *i != cur);
    let state = move |i: usize| {
        if i == cur {
            Some("active")
        } else if Some(i) == out {
            Some("out")
        } else {
            (i == upcoming()).then_some("next")
        }
    };
    let item = list[cur].clone();
    // The spotlight also tints the whole screen, with the blurred version of
    // its picture: a sharp one shows up as a second copy around the banner.
    // It follows once the banner has changed.
    if out.is_none()
        && let Some(b) = backdrop_url(&item)
        && backdrop.url.peek().as_ref() != Some(&b)
    {
        backdrop.url.set(Some(b));
    }
    let open_list = list.clone();
    let play_list = list.clone();
    let play = Callback::new(move |()| {
        let title = play_list[(*index.peek()).min(play_list.len() - 1)].clone();
        spawn(async move {
            let id = title.id.clone();
            let played = match conn.server() {
                Some(server) => queue.play_title(&*server, title).await,
                None => false,
            };
            if !played {
                nav.push(Route::Details { id });
            }
        });
    });

    rsx! {
        section {
            class: "lm-spotlight",
            "aria-label": "{item.title}",
            "aria-roledescription": "carousel",
            onmouseenter: move |_| hovering.set(true),
            onmouseleave: move |_| hovering.set(false),
            // One soft edge around all the pictures, so two of them on top of
            // each other look the same as one.
            div { class: "lm-hero-stage", "aria-hidden": "true",
                for (i, slide) in list.iter().enumerate() {
                    if let Some(state) = state(i) {
                        {
                            let (art, hash, _) = hero_images(slide);
                            let id = slide.id.clone();
                            rsx! {
                                div { key: "{slide.id}", class: "lm-hero-layer", "data-state": state,
                                    "data-scene": if state == "active" { "{slide.id}" },
                                    Artwork {
                                        src: art,
                                        blurhash: hash,
                                        aspect: 16.0 / 9.0,
                                        class: "lm-spotlight-art".to_string(),
                                        onready: move |()| {
                                            if !ready.peek().contains(&id) {
                                                ready.write().push(id.clone());
                                            }
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "lm-spotlight-shade" }
            div { class: "lm-spotlight-body",
                // The next title's text waits here too, unseen, so its logo is
                // loaded and measured before it's needed. The button below is
                // shared, so focus on it survives a slide change.
                div { class: "lm-hero-texts",
                    for (i, slide) in list.iter().enumerate() {
                        if let Some(state) = state(i) {
                            div { key: "{slide.id}", class: "lm-hero-text", "data-state": state,
                                "aria-hidden": if i == cur { "false" } else { "true" },
                                TitleLogo { src: hero_images(slide).2, class: "lm-logo", title: slide.title.clone(),
                                    h1 { class: "lm-spotlight-title lm-clamp-2", "{slide.title}" }
                                }
                                p { class: "lm-meta", "{meta_line(slide)}" }
                                if let Some(o) = slide.overview.clone() { p { class: "lm-overview lm-clamp-3", "{o}" } }
                            }
                        }
                    }
                }
                div { class: "lm-hero-actions",
                    Button { id: "hero-play", group: "hero".to_string(), icon: Some(Icon::Play), primary: true,
                        label: t(if resumes(&item) { "home.resume" } else { "details.play" }).to_string(),
                        onactivate: move |_| play.call(()) }
                    Button { id: "hero-details", group: "hero".to_string(), label: t("home.more_info").to_string(),
                        onactivate: move |_| {
                            let i = (*index.peek()).min(open_list.len() - 1);
                            crate::scene::open_from_button();
                            nav.push(Route::Details { id: open_list[i].id.clone() });
                        } }
                }
            }
            if n > 1 {
                div { class: "lm-hero-dots", "data-paused": if hovering() || out_of_sight() { "true" } else { "false" },
                    for i in 0..n {
                        if i == cur {
                            // Keyed by slide, so the fill starts over each time.
                            span { key: "pill-{cur}", class: "lm-hero-pill", role: "img",
                                "aria-label": t("home.spotlight_show").replace("{n}", &(i + 1).to_string()).replace("{total}", &n.to_string()),
                                span { class: "lm-hero-fill", style: "animation-duration: {interval}s" }
                            }
                        } else {
                            button { key: "dot-{i}", class: "lm-hero-dot", r#type: "button", tabindex: "-1",
                                "aria-label": t("home.spotlight_show").replace("{n}", &(i + 1).to_string()).replace("{total}", &n.to_string()),
                                onclick: move |_| go_to(i),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A film stopped halfway: Play goes on from there, and says so. (What a show
/// goes on with is only known once it's asked for.)
fn resumes(item: &MediaItem) -> bool {
    !item.user.played && item.user.resume_seconds.is_some_and(|s| s > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::model::{ImageKind, ImageRef};

    fn item(id: &str, kind: ItemKind, art: bool) -> MediaItem {
        let mut i = crate::media::test_item(id, kind);
        if art {
            i.backdrop = Some(ImageRef {
                item_id: id.into(),
                kind: ImageKind::Backdrop,
                tag: "t".into(),
                blurhash: None,
            });
        }
        i
    }

    fn ids(v: &[MediaItem]) -> Vec<&str> {
        v.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn pool_has_no_repeats_and_shuffles_by_seed() {
        let recent = vec![
            item("a", ItemKind::Movie, true),
            item("b", ItemKind::Series, true),
        ];
        let random = vec![
            item("b", ItemKind::Series, true),
            item("c", ItemKind::Movie, true),
        ];
        let plain = slide_pool(recent.clone(), random.clone(), false, 1);
        assert_eq!(ids(&plain), vec!["a", "b", "c"]);
        // Different visits (seeds) give different orders of the same titles.
        let orders: std::collections::HashSet<Vec<String>> = (1..20u64)
            .map(|s| {
                slide_pool(recent.clone(), random.clone(), true, s * 7919)
                    .iter()
                    .map(|i| i.id.clone())
                    .collect()
            })
            .collect();
        assert!(orders.len() > 1);
        assert!(orders.iter().all(|o| o.len() == 3));
    }

    #[test]
    fn alternates_films_and_shows_and_skips_missing_art() {
        let items = vec![
            item("f1", ItemKind::Movie, true),
            item("f2", ItemKind::Movie, false),
            item("f3", ItemKind::Movie, true),
            item("f4", ItemKind::Movie, true),
            item("s1", ItemKind::Series, true),
            item("e1", ItemKind::Episode, true),
        ];
        assert_eq!(ids(&pick_slides(items, 5)), vec!["f1", "s1", "f3", "f4"]);
    }

    #[test]
    fn stops_at_the_count() {
        let items = (0..20)
            .map(|i| item(&format!("f{i}"), ItemKind::Movie, true))
            .collect();
        assert_eq!(pick_slides(items, 2).len(), 2);
    }
}
