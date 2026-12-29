//! The bar above a grid: Sort, Filters, and the A–Z letter jump.
//!
//! Sort and Filters open dialogs (the same glass dialog as the actions
//! menu, so they work with a remote, a mouse or touch). Filter changes
//! apply as they're made, so the grid behind the dialog shows the result
//! straight away; Done or Back just closes it.

use dioxus::prelude::*;
use lumara_core::model::{ItemQuery, SortOrder};

use super::{BrowseOptions, Show, decade_of};
use crate::components::{Button, Dialog, DialogAction};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::use_connection;

const SORT_SCOPE: &str = "browse-sort";
const FILTER_SCOPE: &str = "browse-filter";

/// The letters of the jump bar. `#` = titles starting with a digit or symbol.
const LETTERS: &str = "#ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Which dialog is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    None,
    Sort,
    Filters,
}

#[component]
pub(super) fn Toolbar(
    options: BrowseOptions,
    base: ItemQuery,
    default_sort: SortOrder,
    alphabet: bool,
    onchange: EventHandler<BrowseOptions>,
) -> Element {
    let mut open = use_signal(|| Open::None);
    let mut picking = use_signal(|| false);
    // The picker uses exactly what the grid shows now.
    let pick_query = options.apply(&base, default_sort);
    let sort = options.sort.unwrap_or(default_sort);
    let sort_label = t("browse.sort_button")
        .replace("{order}", sort_name(sort))
        .replace("{direction}", direction(sort, options.reverse));
    let sort_label = if sort == SortOrder::Random {
        sort_name(sort).to_string()
    } else {
        sort_label
    };
    let n = options.filter_count();
    let filter_label = if n == 0 {
        t("browse.filters").to_string()
    } else {
        t("browse.filters_count").replace("{n}", &n.to_string())
    };
    let (o_sort, o_filter, o_letter) = (options.clone(), options.clone(), options.clone());
    rsx! {
        div { class: "lm-toolbar", role: "toolbar", "aria-label": "{t(\"browse.toolbar\")}",
            Button { id: "browse-sort", group: Some("browse-tools".to_string()), icon: Some(Icon::Sort), label: sort_label,
                onactivate: move |_| open.set(Open::Sort) }
            Button { id: "browse-filters", group: Some("browse-tools".to_string()), icon: Some(Icon::Filter), label: filter_label,
                onactivate: move |_| open.set(Open::Filters) }
            Button { id: "browse-pick", group: Some("browse-tools".to_string()), icon: Some(Icon::Shuffle), label: t("pick.button").to_string(),
                onactivate: move |_| picking.set(true) }
        }
        if picking() {
            crate::screens::pick::PickDialog { query: pick_query.clone(), onclose: move |_| picking.set(false) }
        }
        if alphabet {
            div { class: "lm-alpha", role: "toolbar", "aria-label": "{t(\"browse.jump\")}",
                for c in LETTERS.chars() {
                    {
                        let on = o_letter.letter == Some(c);
                        let next = o_letter.clone();
                        let label = if c == '#' { t("browse.jump_symbols").to_string() } else { c.to_string() };
                        rsx! {
                            Focusable { key: "{c}", id: format!("alpha-{}", if c == '#' { '0' } else { c }), group: "alpha".to_string(),
                                class: "lm-alpha-letter", label, pressed: Some(on), current: on,
                                onactivate: move |_| {
                                    let mut o = next.clone();
                                    // Choosing the highlighted letter again clears it.
                                    o.letter = if on { None } else { Some(c) };
                                    onchange.call(o);
                                },
                                "{c}"
                            }
                        }
                    }
                }
            }
        }
        match open() {
            Open::None => rsx! {},
            Open::Sort => rsx! {
                SortDialog { options: o_sort, default_sort, onchange, onclose: move |_| open.set(Open::None) }
            },
            Open::Filters => rsx! {
                FilterDialog { options: o_filter, base, onchange, onclose: move |_| open.set(Open::None) }
            },
        }
    }
}

/// Picking an order applies it and closes; picking the current one again
/// flips its direction (like a column header).
#[component]
fn SortDialog(
    options: BrowseOptions,
    default_sort: SortOrder,
    onchange: EventHandler<BrowseOptions>,
    onclose: EventHandler<()>,
) -> Element {
    let current = options.sort.unwrap_or(default_sort);
    let g = SORT_SCOPE.to_string();
    let initial = Some(format!("sort-{}", sort_key(current)));
    let reverse_options = options.clone();
    rsx! {
        Dialog { scope: g.clone(), title: t("browse.sort_title").to_string(), initial, onclose: move |_| onclose.call(()),
            for order in SortOrder::ALL {
                {
                    let next = options.clone();
                    let picked = order == current;
                    let detail = (order != SortOrder::Random).then(|| direction(order, picked && options.reverse).to_string());
                    rsx! {
                        DialogAction { key: "{sort_key(order)}", id: format!("sort-{}", sort_key(order)), group: g.clone(),
                            label: sort_name(order).to_string(), detail, checked: picked, inline: true,
                            onactivate: move |_| {
                                let mut o = next.clone();
                                if picked {
                                    o.reverse = !o.reverse;
                                } else {
                                    o.sort = Some(order);
                                    o.reverse = false;
                                }
                                onchange.call(o);
                                onclose.call(());
                            } }
                    }
                }
            }
            if current != SortOrder::Random {
                div { class: "lm-dialog-divider" }
                DialogAction { id: "sort-reverse", group: g.clone(), inline: true,
                    label: t("browse.reverse").to_string(), detail: Some(direction(current, !options.reverse).to_string()),
                    onactivate: move |_| {
                        let mut o = reverse_options.clone();
                        o.reverse = !o.reverse;
                        onchange.call(o);
                        onclose.call(());
                    } }
            }
        }
    }
}

#[component]
fn FilterDialog(
    options: BrowseOptions,
    base: ItemQuery,
    onchange: EventHandler<BrowseOptions>,
    onclose: EventHandler<()>,
) -> Element {
    let conn = use_connection();
    // What this library actually has: genres and years, from the server.
    let (parent, kinds) = (base.parent_id.clone(), base.kinds.clone());
    let choices = use_resource(move || {
        let (parent, kinds) = (parent.clone(), kinds.clone());
        async move {
            conn.server()?
                .filter_options(parent.as_deref(), &kinds)
                .await
                .ok()
        }
    });
    let g = FILTER_SCOPE.to_string();
    // A genre page already fixes the genre; offering more would be confusing
    // (the server would show titles in *any* of them).
    let genre_fixed = !base.genres.is_empty();
    let loaded = choices.read().clone();
    let (genres, decades) = match loaded.clone().flatten() {
        Some(c) => {
            let mut d: Vec<i32> = c.years.iter().map(|y| decade_of(*y)).collect();
            d.dedup();
            (c.genres, d)
        }
        None => (Vec::new(), Vec::new()),
    };
    let clear_options = options.clone();
    rsx! {
        Dialog { scope: g.clone(), title: t("browse.filters_title").to_string(), wide: true,
            initial: Some("filter-show-0".to_string()), onclose: move |_| onclose.call(()),
            h3 { class: "lm-dialog-section", "{t(\"browse.show\")}" }
            div { class: "lm-pill-set", role: "radiogroup",
                for (i, show) in Show::ALL.into_iter().enumerate() {
                    {
                        let next = options.clone();
                        let on = options.show == show;
                        rsx! {
                            Focusable { key: "{i}", id: format!("filter-show-{i}"), group: g.clone(), class: "lm-choice-pill",
                                role: "radio", label: show.label().to_string(), current: on, pressed: Some(on),
                                onactivate: move |_| { let mut o = next.clone(); o.show = show; onchange.call(o); },
                                "{show.label()}"
                            }
                        }
                    }
                }
            }
            match loaded {
                None => rsx! { p { class: "lm-hint", role: "status", "{t(\"common.loading\")}" } },
                Some(None) => rsx! {},
                Some(Some(_)) => rsx! {
                    if !genre_fixed && !genres.is_empty() {
                        h3 { class: "lm-dialog-section", "{t(\"browse.genres\")}" }
                        div { class: "lm-pill-set",
                            for (i, genre) in genres.into_iter().enumerate() {
                                {
                                    let on = options.genres.contains(&genre);
                                    let next = options.clone();
                                    let name = genre.clone();
                                    rsx! {
                                        Focusable { key: "{genre}", id: format!("filter-genre-{i}"), group: g.clone(), class: "lm-choice-pill",
                                            label: genre.clone(), current: on, pressed: Some(on),
                                            onactivate: move |_| {
                                                let mut o = next.clone();
                                                if on { o.genres.retain(|x| *x != name); } else { o.genres.push(name.clone()); }
                                                onchange.call(o);
                                            },
                                            "{genre}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if decades.len() > 1 {
                        h3 { class: "lm-dialog-section", "{t(\"browse.decades\")}" }
                        div { class: "lm-pill-set",
                            for decade in decades {
                                {
                                    let on = options.decades.contains(&decade);
                                    let next = options.clone();
                                    let label = t("browse.decade").replace("{d}", &decade.to_string());
                                    rsx! {
                                        Focusable { key: "{decade}", id: format!("filter-decade-{decade}"), group: g.clone(), class: "lm-choice-pill",
                                            label: label.clone(), current: on, pressed: Some(on),
                                            onactivate: move |_| {
                                                let mut o = next.clone();
                                                if on { o.decades.retain(|x| *x != decade); } else { o.decades.push(decade); }
                                                onchange.call(o);
                                            },
                                            "{label}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
            }
            div { class: "lm-form-actions",
                Button { id: "filter-done", group: Some(g.clone()), primary: true, label: t("browse.done").to_string(),
                    onactivate: move |_| onclose.call(()) }
                if options.filter_count() > 0 {
                    Button { id: "filter-clear", group: Some(g.clone()), label: t("browse.clear").to_string(),
                        onactivate: move |_| {
                            let o = BrowseOptions { sort: clear_options.sort, reverse: clear_options.reverse, letter: clear_options.letter, ..Default::default() };
                            onchange.call(o);
                        } }
                }
            }
        }
    }
}

/// Stable id fragment for an order (focus ids).
fn sort_key(order: SortOrder) -> &'static str {
    match order {
        SortOrder::Title => "title",
        SortOrder::DateAdded => "added",
        SortOrder::ReleaseDate => "released",
        SortOrder::Rating => "rating",
        SortOrder::Runtime => "runtime",
        SortOrder::DatePlayed => "played",
        SortOrder::Random => "random",
    }
}

/// "Title", "Date added"...
fn sort_name(order: SortOrder) -> &'static str {
    t(&format!("browse.sort.{}", sort_key(order)))
}

/// "A to Z" / "Z to A", "Newest first" / "Oldest first"...
fn direction(order: SortOrder, reversed: bool) -> &'static str {
    let which = if reversed { "reversed" } else { "natural" };
    t(&format!("browse.dir.{}.{which}", sort_key(order)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sort names and directions are looked up by building the key, so
    /// the i18n scanner can't see them: check them here instead.
    #[test]
    fn every_order_has_a_name_and_directions() {
        for order in SortOrder::ALL {
            assert_ne!(sort_name(order), "[missing text]", "{order:?}");
            assert_ne!(direction(order, false), "[missing text]", "{order:?}");
            assert_ne!(direction(order, true), "[missing text]", "{order:?}");
        }
    }
}
