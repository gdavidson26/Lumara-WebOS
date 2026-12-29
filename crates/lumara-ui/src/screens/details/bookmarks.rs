//! The "Bookmarks" strip on a film or episode page: moments the viewer saved
//! in the player (B key or the bookmark button). Choosing one plays from that
//! moment; the cross next to it removes it. Shown only when the server has the
//! Companion plugin (that's where bookmarks are kept) and there are some.

use dioxus::prelude::*;
use lumara_core::model::MediaItem;

use crate::app::Route;
use crate::companion::use_companion;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::screens::player::session::format_time;

/// Bookmarks saved in this item, in time order.
#[component]
pub fn Bookmarks(item: MediaItem) -> Element {
    let companion = use_companion();
    let nav = navigator();
    if !*companion.available.read() {
        return rsx! {};
    }
    let list = companion.bookmarks.read().for_item(&item.id);
    if list.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "lm-detail-section", "aria-label": "{t(\"details.bookmarks\")}",
            h2 { class: "lm-row-title", "{t(\"details.bookmarks\")}" }
            div { class: "lm-chips", role: "list",
                for b in list {
                    {
                        let at = format_time(b.t);
                        // Hundredths of a second: unique per bookmark and stable across renders.
                        let key = format!("{}", (b.t * 100.0).round() as u64);
                        let (play_id, remove_id, t_play, t_remove) = (item.id.clone(), item.id.clone(), b.t, b.t);
                        let play_label = t("details.bookmark_play").replace("{t}", &at);
                        let remove_label = t("details.bookmark_remove").replace("{t}", &at);
                        rsx! {
                            div { key: "{key}", class: "lm-chip-pair", role: "listitem",
                                Focusable { id: format!("bm-{key}"), group: "bookmarks".to_string(), class: "lm-chip",
                                    label: if b.label.is_empty() { play_label.clone() } else { format!("{play_label}, {}", b.label) },
                                    onactivate: move |_| { nav.push(Route::Player { id: play_id.clone(), start: t_play.floor() as u64 }); },
                                    IconView { icon: Icon::Bookmark }
                                    span { class: "lm-chip-time", "{at}" }
                                    if !b.label.is_empty() { span { class: "lm-chip-label", "{b.label}" } }
                                }
                                Focusable { id: format!("bm-x-{key}"), group: "bookmarks".to_string(), class: "lm-chip-remove",
                                    label: remove_label,
                                    onactivate: move |_| companion.remove_bookmark(&remove_id, t_remove),
                                    IconView { icon: Icon::Close }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
