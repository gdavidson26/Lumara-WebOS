//! "About": everything worth knowing about a title that doesn't help decide
//! what to press. It sits below the rows, so the top of the page keeps to the
//! name, one line of facts, the story and the buttons.
//!
//! Scores, awards and where a title is streaming come from the Companion
//! plugin, which asks MDBList, TMDB and OMDb on the viewer's behalf with keys
//! only the server holds; the device never contacts those services. Text only:
//! logos would have to come from TMDB's image servers.

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};

use super::facts::{external_links, file_size, format_badges, long_date};
use super::ratings::use_ratings;
use super::related::TagLinks;
use crate::focus::Focusable;
use crate::i18n::t;

/// The About section. Nothing is drawn for a title nothing is known about.
#[component]
pub fn About(item: MediaItem) -> Element {
    let extra = use_ratings(&item.id).unwrap_or_default();
    let has_links = !item.genres.is_empty() || !item.studios.is_empty();
    let mut facts = facts(&item);
    let scores: Vec<(String, String)> = extra
        .ratings
        .iter()
        .map(|r| (r.label.clone(), r.value.clone()))
        .collect();
    // The server's own critics' score is Rotten Tomatoes' under another name.
    if !scores.is_empty() {
        facts.retain(|(key, _)| *key != "about.critics");
    }
    let awards = extra.awards.clone();
    let tagline = item.tagline.clone().filter(|l| !l.trim().is_empty());
    if !has_links && facts.is_empty() && scores.is_empty() && tagline.is_none() {
        return rsx! {};
    }
    // Links open another site, which only makes sense with a browser at hand.
    let pointer = crate::state::use_app().form() != crate::form::FormFactor::Tv;
    let links = if pointer {
        external_links(&item)
    } else {
        Vec::new()
    };
    let list = rsx! {
        dl { class: "lm-about-list",
            if !scores.is_empty() {
                div { class: "lm-about-fact",
                    dt { "{t(\"ratings.title\")}" }
                    dd { class: "lm-ratings",
                        for (label, value) in scores {
                            span { key: "{label}", class: "lm-rating",
                                span { class: "lm-rating-source", "{label}" }
                                span { class: "lm-rating-value", "{value}" }
                            }
                        }
                    }
                }
            }
            for (label, value) in facts {
                div { key: "{label}", class: "lm-about-fact", dt { "{t(label)}" } dd { "{value}" } }
            }
            if let Some(a) = awards { div { class: "lm-about-fact", dt { "{t(\"about.awards\")}" } dd { "{a}" } } }
        }
    };
    rsx! {
        section { class: "lm-about-title", "aria-label": "{t(\"about.title\")}",
            h2 { class: "lm-row-title", "{t(\"about.title\")}" }
            if let Some(l) = tagline { p { class: "lm-tagline", "{l}" } }
            if has_links {
                TagLinks { item: item.clone() }
                {list}
            } else {
                // Something a remote can stop at, or this part of the page
                // could never be scrolled to.
                Focusable { id: "details-about", class: "lm-about-stop", role: "group", label: t("about.title").to_string(), {list} }
            }
            if !links.is_empty() {
                div { class: "lm-links",
                    for (name, url) in links.iter() {
                        a { key: "{name}", class: "lm-link", href: "{url}", target: "_blank", rel: "noopener noreferrer", "{name}" }
                    }
                }
            }
        }
    }
}

/// Label key and text of each plain fact, in reading order.
fn facts(item: &MediaItem) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(d) = item.premiere.as_deref().and_then(long_date) {
        let key = if item.kind == ItemKind::Episode {
            "about.aired"
        } else {
            "about.released"
        };
        out.push((key, d));
    }
    if let Some(c) = item.critic_rating.filter(|c| *c > 0.0) {
        out.push(("about.critics", format!("{c:.0}%")));
    }
    let formats = format_badges(&item.streams);
    if !formats.is_empty() {
        out.push(("about.formats", formats.join(", ")));
    }
    if let Some(b) = item.file_size {
        out.push(("about.size", file_size(b)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_say_what_they_are() {
        let mut item = crate::media::test_item("a", ItemKind::Movie);
        assert!(facts(&item).is_empty());
        item.premiere = Some("2022-05-04".into());
        item.critic_rating = Some(0.0);
        item.file_size = Some(12_400_000_000);
        assert_eq!(
            facts(&item),
            vec![
                ("about.released", "4 May 2022".to_string()),
                ("about.size", "12.4 GB".to_string())
            ]
        );
        item.kind = ItemKind::Episode;
        item.critic_rating = Some(91.4);
        let f = facts(&item);
        assert_eq!(f[0].0, "about.aired");
        assert_eq!(f[1], ("about.critics", "91%".to_string()));
    }
}
