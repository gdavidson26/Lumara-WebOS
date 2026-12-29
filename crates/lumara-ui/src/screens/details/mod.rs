//! Item details: banner with logo, one line of facts, overview and the
//! buttons; below them the episodes, cast and related titles, and at the end
//! everything else that's known (`about`).
//!
//! Films and episodes get Play (or Resume plus "From the beginning" when
//! there's a saved position); shows get the episode to watch next. Everything
//! gets a watched toggle.
//!
//! With the Companion plugin on the server, films and shows can also be
//! hidden from Home and libraries, and the page shows the viewer's bookmarks
//! and the household's reviews. With Seerr and the *arr apps behind the
//! plugin, it also offers the watchlist, "Request more", problem reports and
//! (for admins) the *arr tools; see `requests`.

mod about;
mod bookmarks;
pub(crate) mod facts;
mod lists;
mod music;
mod person;
mod ratings;
mod related;
mod requests;
mod reviews;
mod versions;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::health::Reach;
use lumara_core::model::{ItemKind, MediaItem};

pub use facts::{file_size, format_badges, highlights, long_date};

use crate::app::{Route, use_initial_focus};
use crate::companion::use_companion;
use crate::components::{Button, CardStyle, EmptyState, IconButton, Row};
use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::icons::Icon;
use crate::item_actions::use_item_actions;
use crate::media::{
    Artwork, MediaCard, backdrop_url, guarded_url, hero_images, sized_url, spoiler_guarded,
    use_backdrop,
};
use crate::screens::home::meta_line;
use crate::session::use_connection;

/// Overviews longer than this (about four lines) start clamped, with "More".
const OVERVIEW_CLAMP_CHARS: usize = 320;

/// The details screen. Going from a show to one of its episodes reuses this
/// route with a new id; rendering the screen as a one-item keyed list makes
/// Dioxus replace it (a `key` on a lone child is ignored), so the episode is
/// fetched fresh instead of keeping the show's state.
#[component]
pub fn Details(id: String) -> Element {
    rsx! {
        for key in [id] {
            DetailsScreen { key: "{key}", id: key.clone() }
        }
    }
}

#[component]
fn DetailsScreen(id: String) -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let focus = use_focus();
    let mut backdrop = use_backdrop();
    let actions = use_item_actions();
    let item_id = id.clone();
    let loader = use_resource(move || {
        let item_id = item_id.clone();
        // Reload after a change from the actions menu or the buttons here.
        let _ = actions.revision.read();
        async move {
            let server = conn.server()?;
            Some(server.item(&item_id).await)
        }
    });
    // A show's button plays the next episode; which one that is comes from
    // the server, after the page.
    let next = use_resource(move || {
        let show = match &*loader.read() {
            Some(Some(Ok(item))) if item.kind == ItemKind::Series => Some(item.id.clone()),
            _ => None,
        };
        async move { conn.server()?.next_in_show(&show?).await.ok().flatten() }
    });
    let entrance = crate::scene::use_entrance(move || loader.read().is_some());
    use_initial_focus("details-primary");
    let health = crate::fault::use_health();
    let mut saving = use_signal(|| false);
    let mut revealed = use_signal(|| false);
    // A long overview is clamped to a few lines until "More" is chosen, so the
    // actions stay on screen (on a TV they'd otherwise be pushed below it).
    let mut overview_open = use_signal(|| false);
    // Staying on a film's or show's page for a while (without playing it,
    // which leaves this screen and cancels the wait) is a small sign of
    // interest for the on-device taste profile.
    let taste = crate::taste::use_taste();
    use_future(move || async move {
        crate::time::sleep(std::time::Duration::from_secs(crate::taste::DWELL_SECONDS)).await;
        if let Some(Some(Ok(item))) = loader.peek().clone()
            && matches!(item.kind, ItemKind::Movie | ItemKind::Series)
            && !item.user.played
        {
            taste.record(item, lumara_taste::EventKind::Dwelled);
        }
    });

    let Some(loaded) = loader.read().clone() else {
        // Behind the poster on its way in, a line that is only there for a
        // moment would just flash.
        return rsx! {
            div { class: if entrance.is_some() { "lm-step-wait" }, crate::fault::screens::Loading { } }
        };
    };
    let item = match loaded {
        Some(Ok(item)) => item,
        // While the server is out of reach the banner says so; the page
        // loads again by itself when it's back (crate::fault).
        Some(Err(_)) if *health.reach.read() != Reach::Ok => return rsx! {},
        // Only a real "not found" says the title may be gone.
        None | Some(Err(CoreError::Http { status: 404 })) => {
            return rsx! { NotFound {} };
        }
        Some(Err(e)) => {
            return rsx! {
                EmptyState { icon: Icon::Info, problem: true, title: t("details.load_failed").to_string(), text: crate::fault::error_text(&e),
                    Button { id: "details-primary", primary: true, label: t("fault.try_again").to_string(), onactivate: move |_| health.reload_screen() }
                    Button { id: "details-back", label: t("common.back").to_string(), onactivate: move |_| crate::app::go_back() }
                }
            };
        }
    };
    // Collections and playlists are lists of titles, with their own pages.
    match item.kind {
        ItemKind::Collection => return rsx! { lists::CollectionPage { collection: item } },
        ItemKind::Playlist => return rsx! { lists::PlaylistPage { playlist: item } },
        ItemKind::Person => return rsx! { person::PersonPage { person: item } },
        ItemKind::Album => return rsx! { music::AlbumPage { album: item } },
        ItemKind::Artist => return rsx! { music::ArtistPage { artist: item } },
        _ => {}
    }
    // This title's backdrop, or none: a title without art shows the plain
    // background rather than keeping the previous title's picture.
    let own_backdrop = backdrop_url(&item);
    if *backdrop.url.peek() != own_backdrop {
        backdrop.url.set(own_backdrop);
    }
    let (mut back, back_hash, logo) = hero_images(&item);
    // Episodes and seasons borrow their show's logo, which says nothing about
    // which one this is: their own title goes under it.
    let own_logo = item.logo.as_ref().is_none_or(|l| l.item_id == item.id);
    let series_name = item
        .episode
        .as_ref()
        .map(|e| e.series_name.clone())
        .unwrap_or_default();
    // Spoiler Guard: an unwatched episode's own art is blurred and its
    // summary hidden until the viewer asks for it (see `media::spoiler_guarded`).
    let guarded = spoiler_guarded(&item) && !revealed();
    if guarded && let Some(own) = item.backdrop.as_ref().filter(|i| i.item_id == item.id) {
        back = guarded_url(own);
    }
    let meta = meta_line(&item);
    let is_series = item.kind == ItemKind::Series;
    let playable = item.kind.is_playable();
    let resume = item
        .user
        .resume_seconds
        .filter(|s| *s > 0 && !item.user.played);
    // Songs go to the background music player; see `PlayQueue::play_item`.
    let queue = consume_context::<crate::queue::PlayQueue>();
    let (play_item, start_item) = (item.clone(), item.clone());
    let badges = highlights(&item.streams);
    let touch = crate::state::use_app().form() == crate::form::FormFactor::Touch;
    let next_episode = next.read().clone().flatten();
    let next_label = next_episode.as_ref().map(next_label);
    let played = item.user.played;
    let watched_id = item.id.clone();
    // Marks watched or unwatched; the page (and Home's rows) then reload so
    // the buttons and resume point reflect what the server now says.
    let toggle_watched = Callback::new(move |_: ()| {
        if *saving.peek() {
            return;
        }
        let id = watched_id.clone();
        saving.set(true);
        spawn(async move {
            if let Some(server) = conn.server() {
                let _ = server.set_played(&id, !played).await;
            }
            saving.set(false);
            actions.changed();
        });
    });
    let favorite = item.user.favorite;
    let fav_id = item.id.clone();
    let fav_item = item.clone();
    let toggle_favorite = Callback::new(move |_: ()| {
        if *saving.peek() {
            return;
        }
        let id = fav_id.clone();
        let fav_item = fav_item.clone();
        saving.set(true);
        spawn(async move {
            let ok = match conn.server() {
                Some(server) => server.set_favorite(&id, !favorite).await.is_ok(),
                None => false,
            };
            saving.set(false);
            if ok {
                taste.favorite_changed(fav_item, !favorite);
                actions.flash(
                    t(if favorite {
                        "actions.done_unfavorite"
                    } else {
                        "actions.done_favorite"
                    })
                    .to_string(),
                );
                actions.changed();
            }
        });
    });
    let fav_label = t(if favorite {
        "actions.unfavorite"
    } else {
        "actions.favorite"
    })
    .to_string();
    let menu_item = item.clone();
    let open_menu = Callback::new(move |_: ()| actions.open(menu_item.clone()));
    let watched_label = t(if played {
        "details.mark_unwatched"
    } else {
        "details.mark_watched"
    })
    .to_string();
    // Hide, Spoiler Guard and Continue-watching removal live in the actions
    // menu; the page only says when one of them is on.
    let plugin = *companion.available.read();
    let hidden = plugin && companion.is_hidden(&item.id);
    let guarding = plugin && is_series && companion.is_guarded(&item.id);
    let removed_resume = plugin && companion.is_removed_from_resume(&item.id);

    rsx! {
        section { class: "lm-details", "data-step": entrance.map(crate::scene::Entrance::attr),
            div { class: "lm-details-banner", "data-scene": "{item.id}",
                Artwork { src: back, blurhash: back_hash, aspect: 16.0 / 9.0, alt: String::new(), class: "lm-spotlight-art".to_string() }
                div { class: "lm-spotlight-shade" }
            }
            div { class: "lm-details-body",
                if logo.is_some() && !own_logo {
                    crate::media::TitleLogo { src: logo, class: "lm-logo", title: series_name.clone() }
                    h1 { class: "lm-details-name lm-clamp-2", title: "{item.title}", "{item.title}" }
                } else {
                    crate::media::TitleLogo { src: logo, class: "lm-logo", title: item.title.clone(), heading: true,
                        // Very long titles are clamped (the full title stays in the tooltip).
                        h1 { class: "lm-spotlight-title lm-clamp-3", title: "{item.title}", "{item.title}" }
                    }
                }
                div { class: "lm-meta lm-meta-line",
                    span { "{meta}" }
                    for b in badges.iter() { span { key: "{b}", class: "lm-badge", "{b}" } }
                }
                if let Some(o) = item.overview.clone() {
                    if guarded {
                        // A quiet link, not a button: Play stays the one primary action.
                        div { class: "lm-spoiler-note",
                            span { class: "lm-hint", "{t(\"spoiler.summary_hidden\")}" }
                            Focusable { id: "details-reveal", class: "lm-link", label: t("spoiler.show_summary").to_string(),
                                onactivate: move |_| revealed.set(true),
                                "{t(\"spoiler.show_summary\")}"
                            }
                        }
                    } else {
                        // Past about four lines of text on a TV.
                        if o.chars().count() > OVERVIEW_CLAMP_CHARS && !overview_open() {
                            p { class: "lm-overview lm-clamp-4", "{o}" }
                            Focusable { id: "details-overview-more", class: "lm-link lm-overview-more", label: t("details.more_overview").to_string(),
                                onactivate: move |_| overview_open.set(true),
                                "{t(\"details.more_overview\")}"
                            }
                        } else {
                            p { class: "lm-overview", "{o}" }
                        }
                    }
                }
                if playable {
                    div { class: "lm-form-actions",
                        match resume {
                            Some(at) => rsx! {
                                Button { id: "details-primary", group: crate::focus::ACTIONS.to_string(), primary: true, icon: Some(Icon::Play),
                                    label: t("details.resume").replace("{t}", &crate::screens::player::session::format_time(at as f64)),
                                    onactivate: move |_| queue.play_item(play_item.clone(), at) }
                                Button { id: "details-from-start", group: crate::focus::ACTIONS.to_string(), label: t("details.from_start").to_string(),
                                    onactivate: move |_| queue.play_item(start_item.clone(), 0) }
                            },
                            None => rsx! {
                                Button { id: "details-primary", group: crate::focus::ACTIONS.to_string(), primary: true, icon: Some(Icon::Play), label: t("details.play").to_string(),
                                    onactivate: move |_| queue.play_item(play_item.clone(), 0) }
                            },
                        }
                        if touch {
                            // A check, so the row fits a phone's width.
                            IconButton { id: "details-watched", group: crate::focus::ACTIONS.to_string(), icon: Icon::Check, label: watched_label.clone(), pressed: played, onactivate: move |_| toggle_watched.call(()) }
                        } else {
                            Button { id: "details-watched", group: crate::focus::ACTIONS.to_string(), label: watched_label.clone(), onactivate: move |_| toggle_watched.call(()) }
                        }
                        IconButton { id: "details-favorite", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart }, label: fav_label.clone(),
                            pressed: favorite, onactivate: move |_| toggle_favorite.call(()) }
                        requests::WatchButton { item: item.clone() }
                        IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(), onactivate: move |_| open_menu.call(()) }
                    }
                } else if is_series {
                    div { class: "lm-form-actions",
                        // Once everything is watched there's no next one, and the
                        // button leads to the list instead.
                        Button { id: "details-primary", group: crate::focus::ACTIONS.to_string(), primary: true,
                            icon: next_label.is_some().then_some(Icon::Play),
                            label: next_label.clone().unwrap_or_else(|| t("details.episodes").to_string()),
                            onactivate: move |_| match &next_episode {
                                Some(e) => queue.play_item(e.clone(), e.user.resume_seconds.unwrap_or(0)),
                                None => {
                                    if !focus.focus_first_in_group("seasons") {
                                        focus.focus_first_in_group("episodes");
                                    }
                                }
                            } }
                        if touch {
                            // A check, so the row fits a phone's width.
                            IconButton { id: "details-watched", group: crate::focus::ACTIONS.to_string(), icon: Icon::Check, label: watched_label.clone(), pressed: played, onactivate: move |_| toggle_watched.call(()) }
                        } else {
                            Button { id: "details-watched", group: crate::focus::ACTIONS.to_string(), label: watched_label.clone(), onactivate: move |_| toggle_watched.call(()) }
                        }
                        IconButton { id: "details-favorite", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart }, label: fav_label.clone(),
                            pressed: favorite, onactivate: move |_| toggle_favorite.call(()) }
                        requests::WatchButton { item: item.clone() }
                        IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(), onactivate: move |_| open_menu.call(()) }
                    }
                } else {
                    div { class: "lm-form-actions",
                        IconButton { id: "details-primary", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart }, label: fav_label.clone(),
                            pressed: favorite, onactivate: move |_| toggle_favorite.call(()) }
                        IconButton { id: "details-more", group: crate::focus::ACTIONS.to_string(), icon: Icon::More, label: t("details.more").to_string(), onactivate: move |_| open_menu.call(()) }
                    }
                }
                if playable { versions::VersionPicker { item: item.clone() } }
                requests::RequestTools { item: item.clone() }
                if removed_resume { p { class: "lm-hint", "{t(\"details.resume_removed_note\")}" } }
                if guarding { p { class: "lm-hint", "{t(\"spoiler.on_note\")}" } }
                if hidden { p { class: "lm-hint", "{t(\"details.hidden_note\")}" } }
            }
        }
        if playable { bookmarks::Bookmarks { item: item.clone() } }
        // Drawn once the next episode is known (or known not to exist): it
        // decides which season opens.
        if is_series && next.read().is_some() { SeasonsAndEpisodes { series: item.clone(), next: next.read().clone().flatten() } }
        if !item.people.is_empty() { Cast { item: item.clone(), hide_guests: guarded } }
        if playable { related::Scenes { item: item.clone() } }
        if matches!(item.kind, ItemKind::Movie | ItemKind::Series | ItemKind::Episode) { related::Extras { item: item.clone() } }
        related::MoreLikeThis { item: item.clone() }
        about::About { item: item.clone() }
        if item.kind != ItemKind::Season { reviews::Reviews { item: item.clone() } }
        // For admins, after everything meant for viewers.
        requests::ArrPanel { item: item.clone() }
    }
}

/// Cast and crew. `hide_guests`: Spoiler Guard is covering this unwatched
/// episode, so guest stars are left out (a surprise appearance is a spoiler).
#[component]
fn Cast(item: MediaItem, #[props(default)] hide_guests: bool) -> Element {
    let nav = navigator();
    if item.people.iter().all(|p| hide_guests && p.guest) {
        return rsx! {};
    }
    rsx! {
        Row { id: "cast".to_string(), title: t("details.cast").to_string(),
            for p in item.people.iter().filter(|p| !(hide_guests && p.guest)).take(30) {
                {
                    let src = p.image.as_ref().and_then(|i| sized_url(i, 6.0));
                    let hash = p.image.as_ref().and_then(|i| i.blurhash.clone());
                    let role = p.role.clone().unwrap_or_default();
                    let person_id = p.id.clone();
                    rsx! {
                        // Opens the person's page: biography and their other work.
                        Focusable { key: "{p.id}", id: format!("cast-{}", p.id), group: "cast".to_string(), class: "lm-person", role: "listitem",
                            label: format!("{} {}", p.name, role),
                            onactivate: move |_| { nav.push(Route::Details { id: person_id.clone() }); },
                            Artwork { src, blurhash: hash, aspect: 1.0, alt: p.name.clone(), fallback: crate::media::initials(&p.name), class: "lm-person-photo".to_string() }
                            div { class: "lm-card-title", "{p.name}" }
                            if !role.is_empty() { div { class: "lm-card-sub", "{role}" } }
                        }
                    }
                }
            }
        }
    }
}

/// The title was deleted, or the link is from another server.
#[component]
fn NotFound() -> Element {
    let nav = navigator();
    rsx! {
        EmptyState { icon: Icon::Film, problem: true, title: t("details.not_found").to_string(), text: t("details.not_found_text").to_string(),
            Button { id: "details-primary", primary: true, label: t("common.back").to_string(), onactivate: move |_| crate::app::go_back() }
            Button { id: "details-home", label: t("common.go_home").to_string(), onactivate: move |_| { nav.push(Route::Home {}); } }
        }
    }
}

/// "Play S1 E3", or "Resume S1 E3" for one stopped halfway.
fn next_label(e: &MediaItem) -> String {
    let started = e.user.resume_seconds.is_some_and(|s| s > 0) && !e.user.played;
    let number = e.episode.as_ref().and_then(|x| x.season.zip(x.episode));
    match number {
        Some((s, n)) => t(if started {
            "details.resume_episode"
        } else {
            "details.play_episode"
        })
        .replace("{e}", &format!("S{s} E{n}")),
        None => t(if started {
            "home.resume"
        } else {
            "details.play"
        })
        .to_string(),
    }
}

/// What a card says under an episode's name in its own show's list: the
/// number and how long it is, not the show's name again.
fn episode_line(e: &MediaItem) -> String {
    let number = e
        .episode
        .as_ref()
        .and_then(|x| x.episode)
        .map(|n| t("details.episode_n").replace("{n}", &n.to_string()));
    let length = e.runtime_minutes.map(crate::time::runtime);
    number
        .into_iter()
        .chain(length)
        .collect::<Vec<_>>()
        .join(" \u{00b7} ")
}

/// The seasons and the open season's episodes. `next` is the episode to watch
/// next: its season is the one that opens, and going down to the episodes
/// lands on it.
#[component]
fn SeasonsAndEpisodes(series: MediaItem, next: Option<MediaItem>) -> Element {
    let conn = use_connection();
    let sid = series.id.clone();
    let seasons = use_resource(move || {
        let sid = sid.clone();
        async move { conn.server()?.seasons(&sid).await.ok() }
    });
    let focus = crate::focus::use_focus();
    let next_season = next
        .as_ref()
        .and_then(|e| e.episode.as_ref())
        .and_then(|e| e.season_id.clone());
    // Back from an episode finds its season open again.
    let mut selected = use_signal(|| focus.take_note());
    let list = seasons.read().clone().flatten().unwrap_or_default();
    if selected.peek().is_none()
        && let Some(open) = list
            .iter()
            .find(|s| Some(&s.id) == next_season.as_ref())
            .or(list.first())
    {
        selected.set(Some(open.id.clone()));
    }
    let next_card = next.as_ref().map(|e| format!("episodes-{}", e.id));
    use_hook({
        let focus = focus.clone();
        move || {
            // Not when Back is about to return to another episode.
            if focus.return_target().is_none()
                && let Some(card) = next_card
            {
                focus.remember("episodes", &card);
            }
        }
    });
    let series_id = series.id.clone();
    let episodes = use_resource(move || {
        let series_id = series_id.clone();
        let season = selected();
        async move {
            let season = season?;
            conn.server()?.episodes(&series_id, &season).await.ok()
        }
    });
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "lm-episodes", "aria-label": "{t(\"details.episodes\")}",
            h2 { class: "lm-row-title", "{t(\"details.episodes\")}" }
            // One season is no choice.
            if list.len() > 1 {
                div { class: "lm-seasons", role: "tablist",
                    for s in list.iter() {
                        {
                            let id = s.id.clone();
                            let focus = focus.clone();
                            rsx! {
                                Focusable { key: "{s.id}", id: format!("season-{}", s.id), group: "seasons".to_string(),
                                    class: "lm-nav-item", current: selected() == Some(s.id.clone()), role: "tab",
                                    onactivate: move |_| { focus.keep(&id); selected.set(Some(id.clone())); },
                                    "{s.title}"
                                }
                            }
                        }
                    }
                }
            }
            if let Some(Some(eps)) = episodes.read().clone() {
                Row { id: "episodes".to_string(), title: t("details.episodes").to_string(), untitled: true,
                    for e in eps {
                        MediaCard { key: "{e.id}", item: e.clone(), style: CardStyle::Landscape, group: "episodes".to_string(), sub_text: episode_line(&e) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::model::EpisodeInfo;

    fn episode(season: Option<u32>, number: Option<u32>) -> MediaItem {
        let mut e = crate::media::test_item("e", ItemKind::Episode);
        e.episode = Some(EpisodeInfo {
            series_id: "s".into(),
            series_name: "Caminandes".into(),
            season,
            episode: number,
            season_id: None,
        });
        e
    }

    #[test]
    fn the_button_names_the_episode() {
        let mut e = episode(Some(2), Some(5));
        assert_eq!(next_label(&e), "Play S2 E5");
        e.user.resume_seconds = Some(300);
        assert_eq!(next_label(&e), "Resume S2 E5");
        assert_eq!(next_label(&episode(None, Some(5))), "Play");
    }

    #[test]
    fn an_episode_card_leaves_the_show_out() {
        let mut e = episode(Some(1), Some(3));
        assert_eq!(episode_line(&e), "Episode 3");
        e.runtime_minutes = Some(48);
        assert_eq!(episode_line(&e), "Episode 3 \u{00b7} 48 min");
    }
}
