//! A person's page (actor, director, writer...): photo, birth and death,
//! biography, and everything they worked on in the viewer's libraries.
//! Reached by choosing someone in a title's cast.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, ItemQuery, MediaItem, SortOrder};

use super::facts::long_date;
use crate::app::use_initial_focus;
use crate::browse::BrowseGrid;
use crate::components::IconButton;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::item_actions::use_item_actions;
use crate::media::{Artwork, sized_url};
use crate::session::use_connection;

/// Biographies longer than this many characters start folded to a few
/// lines, with a link to show the rest.
const LONG_BIO: usize = 420;

#[component]
pub fn PersonPage(person: MediaItem) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let mut expanded = use_signal(|| false);
    use_initial_focus("details-primary");

    let photo = person.primary.as_ref();
    let src = photo.and_then(|i| sized_url(i, 10.0));
    let hash = photo.and_then(|i| i.blurhash.clone());
    let life = life_line(&person);
    let bio = person.overview.clone().unwrap_or_default();
    let long = bio.chars().count() > LONG_BIO;
    let bio_class = if long && !expanded() {
        "lm-overview lm-clamp-5"
    } else {
        "lm-overview"
    };

    let favorite = person.user.favorite;
    let fav_id = person.id.clone();
    let toggle_favorite = move |_| {
        let id = fav_id.clone();
        let server = conn.server();
        spawn(async move {
            if let Some(s) = server
                && s.set_favorite(&id, !favorite).await.is_ok()
            {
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
    };
    let fav_label = t(if favorite {
        "actions.unfavorite"
    } else {
        "actions.favorite"
    })
    .to_string();
    let more_label = t(if expanded() {
        "person.less"
    } else {
        "person.more"
    });

    let base = ItemQuery {
        person_id: Some(person.id.clone()),
        kinds: vec![ItemKind::Movie, ItemKind::Series],
        ..Default::default()
    };
    rsx! {
        section { class: "lm-side-head",
            div { class: "lm-side-art",
                Artwork { src, blurhash: hash, aspect: 2.0 / 3.0, alt: person.title.clone(), fallback: crate::media::initials(&person.title), class: "lm-card-art".to_string() }
            }
            div { class: "lm-side-body",
                p { class: "lm-form-kicker", "{t(\"person.kicker\")}" }
                h1 { class: "lm-spotlight-title", "{person.title}" }
                for line in life { p { class: "lm-meta", "{line}" } }
                if !bio.is_empty() {
                    p { class: "{bio_class}", "{bio}" }
                    if long {
                        Focusable { id: "person-more", class: "lm-link", label: more_label.to_string(),
                            onactivate: move |_| expanded.toggle(),
                            "{more_label}"
                        }
                    }
                }
                div { class: "lm-form-actions",
                    IconButton { id: "details-primary", group: crate::focus::ACTIONS.to_string(), icon: if favorite { Icon::HeartFilled } else { Icon::Heart },
                        label: fav_label, pressed: favorite, onactivate: toggle_favorite }
                }
            }
        }
        BrowseGrid { title: t("person.filmography").to_string(), base, subheading: true,
            default_sort: SortOrder::ReleaseDate, group: "filmography".to_string() }
    }
}

/// "Born 12 March 1970 in London" and "Died 3 June 2020", as far as the
/// server knows them.
fn life_line(p: &MediaItem) -> Vec<String> {
    let mut out = Vec::new();
    let born = p.premiere.as_deref().and_then(long_date);
    let place = p.places.first();
    match (born, place) {
        (Some(d), Some(pl)) => out.push(
            t("person.born_in")
                .replace("{date}", &d)
                .replace("{place}", pl),
        ),
        (Some(d), None) => out.push(t("person.born").replace("{date}", &d)),
        (None, Some(pl)) => out.push(t("person.from").replace("{place}", pl)),
        (None, None) => {}
    }
    if let Some(d) = p.end_date.as_deref().and_then(long_date) {
        out.push(t("person.died").replace("{date}", &d));
    }
    out
}
