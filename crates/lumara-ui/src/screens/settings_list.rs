//! Settings editor for ordered list settings (the Home rows, the top bar).
//!
//! Three ways to change the list, all writing the same `SettingValue::List`:
//! - **Remote / keyboard:** Right shows or hides a row; OK picks a row
//!   up, Up/Down moves it, OK drops it.
//! - **Mouse / touch:** drag a shown row by its handle (≡). The row follows
//!   the pointer and the others slide aside; releasing drops it there. The
//!   list is saved once, on release.
//! - **Mouse:** click "Shown" / "Hidden" on the right to switch it.
//!
//! Moved out of `settings.rs` when dragging was added (that file was past
//! 700 lines).

use dioxus::prelude::*;
use lumara_core::settings::{self, SettingKind, SettingValue};

use crate::drag::{DragCatcher, Point};
use crate::focus::{Focusable, use_focus};
use crate::i18n::{list_label, t};
use crate::screens::settings::Held;
use crate::state::use_app;

/// A drag in progress.
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    /// Index of the dragged row among the shown rows.
    from: usize,
    /// Pointer y where the drag started.
    start_y: f64,
    /// How far the pointer has moved since, in pixels.
    dy: f64,
    /// Vertical centre of each shown row when the drag started.
    centers: Vec<f64>,
}

impl Drag {
    /// Distance from one row to the next (rows are evenly spaced; 0 with a
    /// single row).
    fn spacing(&self) -> f64 {
        match self.centers.len() {
            0 | 1 => 0.0,
            n => (self.centers[n - 1] - self.centers[0]) / (n - 1) as f64,
        }
    }

    /// Where the row would land if dropped now.
    fn target(&self) -> usize {
        let Some(c) = self.centers.get(self.from) else {
            return self.from;
        };
        drop_index(&self.centers, self.from, c + self.dy)
    }

    /// How far row `i` is drawn from its place, in pixels: the dragged row
    /// follows the pointer, rows it has passed move one slot the other way.
    fn offset(&self, i: usize) -> f64 {
        if i == self.from {
            return self.dy;
        }
        let t = self.target();
        let h = self.spacing();
        if t > self.from && i > self.from && i <= t {
            -h
        } else if t < self.from && i >= t && i < self.from {
            h
        } else {
            0.0
        }
    }
}

/// Where a row dragged from `from` lands when its centre is at `y`: the
/// number of other rows whose centre is above it. That's its index after the
/// move (`centers` are the rows' centres, top to bottom).
fn drop_index(centers: &[f64], from: usize, y: f64) -> usize {
    centers
        .iter()
        .enumerate()
        .filter(|(i, c)| *i != from && **c < y)
        .count()
}

/// Moves the item at `from` to `to`, keeping the others in order.
fn moved(mut list: Vec<String>, from: usize, to: usize) -> Vec<String> {
    if from < list.len() {
        let item = list.remove(from);
        list.insert(to.min(list.len()), item);
    }
    list
}

/// The items of the ordered list `id` that show, in order. One that can't be
/// hidden is there even if the saved list lacks it.
pub(crate) fn shown_items(state: &crate::state::AppState, id: &str) -> Vec<String> {
    let mut shown = state
        .resolve(id)
        .and_then(|r| r.value.as_list().map(<[String]>::to_vec))
        .unwrap_or_default();
    for item in settings::always_shown(id) {
        if !shown.iter().any(|s| s == item) {
            shown.push(item.to_string());
        }
    }
    shown
}

/// The editor for an ordered list setting.
#[component]
pub fn ListEditor(id: &'static str) -> Element {
    let mut state = use_app();
    let focus = use_focus();
    // The focus id of the row that's picked up (Back puts it down, see Settings).
    let mut moving = use_context::<Held>().0;
    let mut drag = use_signal(|| None::<Drag>);
    // Each row's element, to measure where rows are when a drag starts.
    let mut slots = use_signal(std::collections::HashMap::<String, std::rc::Rc<MountedData>>::new);
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let SettingKind::OrderedList(allowed) = def.kind else {
        return rsx! {};
    };
    let fixed = settings::always_shown(id);
    let shown = shown_items(&state, id);
    let hidden: Vec<String> = allowed
        .iter()
        .filter(|a| !shown.iter().any(|s| s == *a))
        .map(|a| a.to_string())
        .collect();

    let items: Vec<(String, bool)> = shown
        .iter()
        .map(|s| (s.clone(), true))
        .chain(hidden.into_iter().map(|h| (h, false)))
        .collect();
    let active = drag();
    let dragging_now = active.is_some();

    // Shows or hides a row (Left or Right once it's picked up, or a click on
    // its status).
    let toggle = {
        let shown = shown.clone();
        Callback::new(move |row: String| {
            // Some can only be moved, see `always_shown`.
            if fixed.contains(&row.as_str()) {
                return;
            }
            let mut list = shown.clone();
            match list.iter().position(|r| *r == row) {
                Some(p) => {
                    list.remove(p);
                }
                None => list.push(row),
            }
            state.set(id, SettingValue::List(list));
        })
    };
    // Starts a drag of the shown row at `from`: measures every shown row.
    let start = {
        let shown = shown.clone();
        Callback::new(move |(from, y): (usize, f64)| {
            let els: Vec<_> = shown
                .iter()
                .filter_map(|r| slots.peek().get(r).cloned())
                .collect();
            if els.len() != shown.len() {
                return;
            }
            moving.set(None);
            spawn(async move {
                let mut centers = Vec::with_capacity(els.len());
                for el in els {
                    let Ok(r) = el.get_client_rect().await else {
                        return;
                    };
                    centers.push(r.origin.y + r.size.height / 2.0);
                }
                drag.set(Some(Drag {
                    from,
                    start_y: y,
                    dy: 0.0,
                    centers,
                }));
            });
        })
    };
    let finish = {
        let shown = shown.clone();
        Callback::new(move |released: bool| {
            let Some(d) = drag.peek().clone() else {
                return;
            };
            drag.set(None);
            let to = d.target();
            if released && to != d.from {
                state.set(id, SettingValue::List(moved(shown.clone(), d.from, to)));
            }
        })
    };

    let touch = state.form() == crate::form::FormFactor::Touch;
    let tv = state.form() == crate::form::FormFactor::Tv;
    rsx! {
        div { class: "lm-setting", role: "group", "aria-label": "{t(def.label_key)}",
            div { class: "lm-setting-label", "{t(def.label_key)}" }
            // A TV explains it in the pane at the right.
            if !tv { div { class: "lm-setting-help", "{t(def.help_key)} {t(\"settings.list.move_hint\")}" } }
        }
        div { class: if dragging_now { "lm-list lm-list-dragging" } else { "lm-list" },
            for (index, (row, is_shown)) in items.into_iter().enumerate() {
                {
                    let row_ok = row.clone();
                    let row_key = row.clone();
                    let row_mount = row.clone();
                    let row_toggle = row.clone();
                    let shown_key = shown.clone();
                    let focus = focus.clone();
                    let is_moving = moving().as_deref() == Some(format!("list-{row}").as_str());
                    let movable_only = fixed.contains(&row.as_str());
                    let dragged = active.as_ref().is_some_and(|d| d.from == index && is_shown);
                    let dy = match &active {
                        Some(d) if is_shown => d.offset(index),
                        _ => 0.0,
                    };
                    // A picked-up row shows what left and right change.
                    let status = if dragged || (is_moving && movable_only) {
                        t("settings.list.moving")
                    } else if movable_only {
                        t("settings.list.always")
                    } else if is_shown {
                        t("settings.list.shown")
                    } else {
                        t("settings.list.hidden")
                    };
                    rsx! {
                        div {
                            key: "{row}",
                            class: if dragged { "lm-list-slot lm-list-slot-dragged" } else { "lm-list-slot" },
                            style: "transform: translateY({dy:.1}px);",
                            onmounted: move |e: MountedEvent| { slots.write().insert(row_mount.clone(), e.data()); },
                            Focusable {
                                id: "list-{row}",
                                group: "settings-rows".to_string(),
                                class: "lm-setting lm-list-item",
                                label: list_label(id, &row).to_string(),
                                onactivate: move |_| {
                                    moving.set((!is_moving).then(|| format!("list-{row_ok}")));
                                },
                                // Like a slider: the arrows change nothing until
                                // OK has picked the row up.
                                onkey: move |key: String| {
                                    if !is_moving {
                                        return false;
                                    }
                                    let mut list = shown_key.clone();
                                    let pos = list.iter().position(|r| *r == row_key);
                                    match (key.as_str(), pos) {
                                        ("ArrowUp", Some(p)) if p > 0 => {
                                            list.swap(p, p - 1);
                                            state.set(id, SettingValue::List(list));
                                        }
                                        ("ArrowDown", Some(p)) if p + 1 < list.len() => {
                                            list.swap(p, p + 1);
                                            state.set(id, SettingValue::List(list));
                                        }
                                        ("ArrowLeft" | "ArrowRight", _) => toggle.call(row_key.clone()),
                                        // At an end, or hidden: it has nowhere to go.
                                        ("ArrowUp" | "ArrowDown", _) => return true,
                                        _ => return false,
                                    }
                                    // The row's element may have moved, which
                                    // drops focus; put it back.
                                    let f = focus.clone();
                                    let rid = format!("list-{row_key}");
                                    spawn(async move {
                                        crate::time::sleep(std::time::Duration::from_millis(16)).await;
                                        f.focus(&rid);
                                    });
                                    true
                                },
                                div { class: "lm-setting-line",
                                    span { class: "lm-setting-label",
                                        if is_shown {
                                            span {
                                                class: "lm-list-handle lm-list-grip",
                                                "aria-hidden": "true",
                                                onpointerdown: move |e: PointerEvent| {
                                                    if !e.is_primary() {
                                                        return;
                                                    }
                                                    e.prevent_default();
                                                    e.stop_propagation();
                                                    start.call((index, Point::of(&e).y));
                                                },
                                                onclick: move |e: MouseEvent| e.stop_propagation(),
                                                if is_moving { "↕" } else { "≡" }
                                            }
                                        } else {
                                            span { class: "lm-list-handle", "aria-hidden": "true", "≡" }
                                        }
                                        "{list_label(id, &row)}"
                                    }
                                    // Phones: a switch to tap (on = shown); the word stays
                                    // for screen readers. Elsewhere the word.
                                    if touch && !is_moving && !dragged && !movable_only {
                                        span {
                                            class: "lm-setting-value lm-list-toggle lm-list-switch",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                toggle.call(row_toggle.clone());
                                            },
                                            span { class: "lm-switch", "data-on": "{is_shown}", "aria-hidden": "true" }
                                            span { class: "lm-sr-only", "{status}" }
                                        }
                                    } else {
                                        span {
                                            class: if movable_only { "lm-setting-value lm-list-toggle lm-list-always" } else { "lm-setting-value lm-list-toggle" },
                                            "data-held": if is_moving && !movable_only { "true" },
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                toggle.call(row_toggle.clone());
                                            },
                                            "{status}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(start_y) = active.as_ref().map(|d| d.start_y) {
                DragCatcher {
                    onmove: move |p: Point| {
                        if let Some(cur) = drag.write().as_mut() {
                            cur.dy = p.y - start_y;
                        }
                    },
                    onend: move |(_, released): (Point, bool)| finish.call(released),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drag(from: usize, dy: f64) -> Drag {
        Drag {
            from,
            start_y: 0.0,
            dy,
            centers: vec![10.0, 30.0, 50.0, 70.0],
        }
    }

    #[test]
    fn dropping_moves_past_rows_whose_centre_was_crossed() {
        assert_eq!(drag(0, 0.0).target(), 0);
        assert_eq!(drag(0, 19.0).target(), 0);
        assert_eq!(drag(0, 21.0).target(), 1);
        assert_eq!(drag(0, 500.0).target(), 3);
        assert_eq!(drag(3, -41.0).target(), 1);
        assert_eq!(drag(3, -500.0).target(), 0);
    }

    #[test]
    fn passed_rows_slide_one_slot() {
        let d = drag(0, 45.0); // over row 2
        assert_eq!(d.target(), 2);
        assert_eq!(d.offset(0), 45.0);
        assert_eq!(d.offset(1), -20.0);
        assert_eq!(d.offset(2), -20.0);
        assert_eq!(d.offset(3), 0.0);
        let d = drag(3, -45.0); // up past rows 2 and 1
        assert_eq!(d.target(), 1);
        assert_eq!(d.offset(1), 20.0);
        assert_eq!(d.offset(2), 20.0);
        assert_eq!(d.offset(0), 0.0);
    }

    #[test]
    fn moved_keeps_the_rest_in_order() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            moved(l(&["a", "b", "c", "d"]), 0, 2),
            l(&["b", "c", "a", "d"])
        );
        assert_eq!(
            moved(l(&["a", "b", "c", "d"]), 3, 0),
            l(&["d", "a", "b", "c"])
        );
        assert_eq!(moved(l(&["a", "b"]), 1, 9), l(&["a", "b"]));
    }
}
