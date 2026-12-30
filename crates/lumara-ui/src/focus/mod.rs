//! # Focus: D-pad navigation for every remote
//!
//! - [`engine`]: pure spatial-navigation geometry (unit-tested).
//! - [`keys`]: platform key codes → [`keys::RemoteKey`].
//! - This module: the Dioxus glue. [`FocusManager`] keeps a registry of
//!   mounted focusable elements; [`Focusable`] registers one; and
//!   [`FocusManager::navigate`] measures them, asks the engine for the next
//!   target, focuses it and scrolls it into view.
//!
//! Focus is real DOM focus, so CSS `:focus` styles it, screen readers follow
//! it, and moving it doesn't re-render any component.

pub mod engine;
mod field;
mod focusable;
pub mod keys;
mod places;
mod repeat;

pub use field::TextField;
pub use focusable::{Focusable, Shown};
pub use places::GridPlace;
pub use repeat::{Moves, Repeat};

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::html::geometry::euclid::Rect as EuclidRect;
use dioxus::html::{ScrollBehavior, ScrollLogicalPosition, ScrollToOptions};
use dioxus::prelude::*;

use engine::{Candidate, Direction, Rect};

/// Room kept free around the selected element, in rem: how far its glow
/// reaches (`--lm-glow-room` in the stylesheet).
const GLOW_ROOM: f64 = 2.0;

/// Group of the main buttons on a title, album or person page.
pub const ACTIONS: &str = "details-actions";

/// Focus groups that are always one line across the screen (see the engine's
/// module notes). Rows of cards announce themselves instead, through
/// [`use_focus_line`], because their names come from the content.
const LINES: &[&str] = &[
    "nav",
    "hero",
    ACTIONS,
    "details-tags",
    "title-companies",
    "seasons",
    "browse-tools",
    "alpha",
    "admin-tabs",
    "music-tabs",
    "requests-tabs",
    "livetv-tabs",
    "notes-head",
    "notes-versions",
];

/// One registered focusable element.
struct Entry {
    mounted: Rc<MountedData>,
    group: Option<String>,
    /// Text fields keep Left/Right (caret) and Backspace (delete) for themselves.
    text_input: bool,
}

#[derive(Default)]
struct Inner {
    entries: BTreeMap<String, Entry>,
    current: Option<String>,
    /// The screen `current` got focus on, to tell a button that went away from
    /// a screen that did.
    current_on: Option<String>,
    /// The last input was a mouse or a finger, which don't need anything to
    /// be selected; keys do.
    pointing: bool,
    /// Last focused element id per group, for "remember position in rows".
    memory: BTreeMap<String, String>,
    /// Rows of cards on screen, by group, with how many are mounted: while a
    /// row's placeholders give way to its cards, two exist for a moment.
    rows: BTreeMap<String, u32>,
    /// Debug info about the last move, shown by the dev panel's focus debugger.
    last_move: Option<String>,
    /// Last pointer position in *screen* coordinates (see `pointer_moved`).
    last_pointer: Option<(f64, f64)>,
    /// Scroll instantly instead of gliding (Lite and Off motion tiers).
    instant_scroll: bool,
    /// A mouse is in use (desktop only): an element loses its glow when the
    /// pointer leaves it, as hover does everywhere else on the web.
    pointer_mode: bool,
    /// The pointer left the focused element, so nothing glows: `current` is
    /// only where the next key press carries on from.
    pointer_away: bool,
    /// Last pointer position seen by the app root, separate from
    /// `last_pointer` so both checks see the same event as a real move.
    root_pointer: Option<(f64, f64)>,
    /// Open dialogs, innermost last: (focus group scope, element to focus
    /// again when it closes). While one is open, arrow keys only reach
    /// elements whose group is the scope or starts with "scope-".
    modals: Vec<(String, Option<String>)>,
    /// Where focus was on the screens on the way here (see [`places`]).
    places: places::Places,
    /// The menu down the side of the open screen (see [`use_focus_column`]).
    column: Option<String>,
    /// Where Down from the top bar goes on the open screen, when that isn't
    /// simply what is straight below (see [`use_below_bar`]).
    below_bar: Option<String>,
}

/// Shared focus state, provided as context by the app root.
#[derive(Clone, Default)]
pub struct FocusManager(Rc<RefCell<Inner>>);

impl PartialEq for FocusManager {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl FocusManager {
    /// Glide or jump when a long text scrolls (follows the motion tier).
    pub fn set_smooth_scroll(&self, smooth: bool) {
        self.0.borrow_mut().instant_scroll = !smooth;
    }

    fn register(
        &self,
        id: String,
        group: Option<String>,
        mounted: Rc<MountedData>,
        text_input: bool,
    ) {
        self.0.borrow_mut().entries.insert(
            id,
            Entry {
                mounted,
                group,
                text_input,
            },
        );
    }

    /// How scrolling moves: gliding, or straight there where motion is off or
    /// the device is slow.
    pub fn scroll_behavior(&self) -> ScrollBehavior {
        if self.0.borrow().instant_scroll {
            ScrollBehavior::Instant
        } else {
            ScrollBehavior::Smooth
        }
    }

    /// Whether `group` reads as one line across the screen.
    fn is_line(&self, group: &str) -> bool {
        LINES.contains(&group) || self.0.borrow().rows.contains_key(group)
    }

    fn add_row(&self, group: &str) {
        *self
            .0
            .borrow_mut()
            .rows
            .entry(group.to_string())
            .or_default() += 1;
    }

    fn remove_row(&self, group: &str) {
        let mut inner = self.0.borrow_mut();
        if let Some(n) = inner.rows.get_mut(group) {
            *n -= 1;
            if *n == 0 {
                inner.rows.remove(group);
            }
        }
    }

    /// Whether the focused element is a text field. The global key handler
    /// then leaves Left/Right and Backspace to the field.
    pub fn current_is_text_input(&self) -> bool {
        let inner = self.0.borrow();
        inner
            .current
            .as_ref()
            .and_then(|c| inner.entries.get(c))
            .is_some_and(|e| e.text_input)
    }

    fn unregister(&self, id: &str) {
        let mut inner = self.0.borrow_mut();
        let gone = inner.entries.remove(id);
        if inner.current.as_deref() != Some(id) {
            return;
        }
        inner.current = None;
        let on = inner.places.path().map(str::to_string);
        // A new screen picks its own first selection, and the player (no path)
        // hides its controls on purpose.
        if inner.pointing || on.is_none() || on != inner.current_on {
            return;
        }
        drop(inner);
        if let Some(e) = gone {
            self.stand_in(measured(id), e.group, on);
        }
    }

    /// The selected button went away while its screen stayed: "Request" once
    /// the request is sent, a row that was removed. With a remote nothing would
    /// be selected then, so the nearest one takes over: one of the same group
    /// if any is left, otherwise anything but the top bar.
    fn stand_in(&self, was: Option<Rect>, group: Option<String>, on: Option<String>) {
        let me = self.clone();
        dioxus::core::spawn_forever(async move {
            // The first wait lets a closing dialog hand focus back, or the same
            // button be drawn again. The others are for a screen that loads
            // its buttons anew.
            for _ in 0..STAND_IN_TRIES {
                crate::time::sleep(STAND_IN_AFTER).await;
                {
                    let inner = me.0.borrow();
                    if inner.current.is_some() || inner.places.path() != on.as_deref() {
                        return;
                    }
                }
                if let Some(id) = me.nearest_to(was, group.as_deref()) {
                    me.move_to(&id).await;
                    return;
                }
            }
        });
    }

    /// What takes over from a button that was at `was`, if anything is there.
    fn nearest_to(&self, was: Option<Rect>, group: Option<&str>) -> Option<String> {
        let around: Vec<_> = {
            let inner = self.0.borrow();
            let same = |e: &Entry| group.is_some() && e.group.as_deref() == group;
            let any = inner.entries.values().any(same);
            inner
                .entries
                .iter()
                .filter(|(_, e)| same(e) || (!any && e.group.as_deref() != Some("nav")))
                .map(|(id, e)| (id.clone(), e.group.clone()))
                .collect()
        };
        let rects: Vec<_> = around
            .into_iter()
            .filter(|(_, group)| self.in_scope(group.as_deref()))
            .filter_map(|(id, _)| measured(&id).map(|r| (id, r)))
            .collect();
        nearest(was, &rects)
    }

    /// Records that `id` received focus (from a key move, pointer or touch).
    fn did_focus(&self, id: &str) {
        let mut inner = self.0.borrow_mut();
        inner.current = Some(id.to_string());
        inner.current_on = inner.places.path().map(str::to_string);
        inner.pointer_away = false;
        if let Some(group) = inner.entries.get(id).and_then(|e| e.group.clone()) {
            inner.memory.insert(group, id.to_string());
        }
        // A dialog's buttons are gone by the time anyone comes back.
        if inner.modals.is_empty() {
            inner.places.focused(id);
        }
    }

    /// Goes back one screen, where focus returns to what was left there. Use
    /// this instead of the navigator's own `go_back`.
    pub fn go_back(&self) {
        self.0.borrow_mut().places.going_back();
        navigator().go_back();
    }

    /// The player opened (`true`) or closed: what is selected in it isn't
    /// what Back should return to on the screen underneath.
    pub fn playing(&self, playing: bool) {
        self.0.borrow_mut().places.playing(playing);
    }

    /// The app shell shows the screen at `path` (called on every render).
    pub fn arrive(&self, path: &str) {
        self.0.borrow_mut().places.arrive(path);
    }

    /// What to focus on the screen Back led to, until [`Self::settled`].
    pub fn return_target(&self) -> Option<String> {
        self.0.borrow().places.target().map(str::to_string)
    }

    /// Focus is back in place, or the person moved it themselves.
    pub fn settled(&self) {
        self.0.borrow_mut().places.settled();
    }

    /// Remembers how far the open screen's grid is loaded.
    pub fn grid_loaded(&self, grid: GridPlace) {
        self.0.borrow_mut().places.grid_loaded(grid);
    }

    /// How far the grid was loaded when the person left it, once after Back.
    pub fn take_grid(&self) -> Option<GridPlace> {
        self.0.borrow_mut().places.take_grid()
    }

    /// Keeps something of the open screen for when the person comes back to it
    /// (one note a screen): the text typed into Search, the chosen season.
    pub fn keep(&self, note: &str) {
        self.0.borrow_mut().places.keep(note);
    }

    /// What this screen kept, once after Back.
    pub fn take_note(&self) -> Option<String> {
        self.0.borrow_mut().places.take_note()
    }

    /// Scrolls `id` into view if anything of it is outside, without gliding.
    pub async fn show(&self, id: &str) {
        let mounted = self.0.borrow().entries.get(id).map(|e| e.mounted.clone());
        if let Some(m) = mounted {
            let _ = m
                .scroll_to_with_options(ScrollToOptions {
                    behavior: ScrollBehavior::Instant,
                    vertical: ScrollLogicalPosition::Nearest,
                    horizontal: ScrollLogicalPosition::Nearest,
                })
                .await;
            lumara_platform::reveal::reveal(id, GLOW_ROOM);
        }
    }

    /// Id of the focused element, if any.
    pub fn current(&self) -> Option<String> {
        self.0.borrow().current.clone()
    }

    /// Number of registered focusable elements (dev panel).
    pub fn count(&self) -> usize {
        self.0.borrow().entries.len()
    }

    /// Whether the element currently focused is still on screen.
    pub fn current_is_registered(&self) -> bool {
        let inner = self.0.borrow();
        inner
            .current
            .as_ref()
            .is_some_and(|c| inner.entries.contains_key(c))
    }

    /// Whether anything outside the top bar (focus group "nav") is registered:
    /// a screen's own content has mounted.
    pub fn has_content(&self) -> bool {
        self.0
            .borrow()
            .entries
            .values()
            .any(|e| e.group.as_deref() != Some("nav"))
    }

    /// Human-readable description of the last move (dev panel).
    pub fn last_move(&self) -> Option<String> {
        self.0.borrow().last_move.clone()
    }

    /// Records input from the app root: a real mouse move (on desktop) turns
    /// pointer mode on, a key press turns it off. Returns the new mode.
    pub fn note_input(&self, pointer_at: Option<(f64, f64)>, desktop: bool) -> bool {
        let mut inner = self.0.borrow_mut();
        match pointer_at {
            Some((x, y)) => {
                let moved = inner
                    .root_pointer
                    .is_none_or(|(px, py)| (px - x).abs() > 1.0 || (py - y).abs() > 1.0);
                inner.root_pointer = Some((x, y));
                if moved {
                    inner.pointing = true;
                }
                if moved && desktop {
                    inner.pointer_mode = true;
                }
            }
            None => {
                inner.pointer_mode = false;
                inner.pointing = false;
            }
        }
        inner.pointer_mode
    }

    /// The pointer left `id`: in pointer mode it stops glowing. It stays the
    /// remembered position, so the next key press carries on from it.
    fn pointer_left(&self, id: &str) {
        let mut inner = self.0.borrow_mut();
        if !inner.pointer_mode || inner.current.as_deref() != Some(id) {
            return;
        }
        if let Some(m) = inner.entries.get(id).map(|e| e.mounted.clone()) {
            inner.pointer_away = true;
            spawn(async move {
                let _ = m.set_focus(false).await;
            });
        }
    }

    /// Whether `id` has the focus right now, rather than being where the
    /// pointer last was: pointing at that one again has to focus it again.
    fn has_focus(&self, id: &str) -> bool {
        let inner = self.0.borrow();
        !inner.pointer_away && inner.current.as_deref() == Some(id)
    }

    /// Returns `true` if the pointer really moved since the last event.
    ///
    /// Browsers fire hover events when content scrolls under a pointer that's
    /// standing still. On a TV that's the LG Magic Remote cursor parked on the
    /// screen: without this check, every D-pad scroll would let the card under
    /// the idle cursor steal focus. Screen coordinates don't change when the
    /// page scrolls, so comparing them filters those events out.
    fn pointer_moved(&self, x: f64, y: f64) -> bool {
        let mut inner = self.0.borrow_mut();
        let moved = inner
            .last_pointer
            .is_none_or(|(px, py)| (px - x).abs() > 1.0 || (py - y).abs() > 1.0);
        inner.last_pointer = Some((x, y));
        moved
    }

    /// Entering `group` next goes to `id`, whatever had the focus there last.
    pub fn remember(&self, group: &str, id: &str) {
        self.0
            .borrow_mut()
            .memory
            .insert(group.to_string(), id.to_string());
    }

    /// Where entering `group` goes: what had the focus there last.
    pub fn remembered(&self, group: &str) -> Option<String> {
        self.0.borrow().memory.get(group).cloned()
    }

    /// Forgets remembered row positions (e.g. when "remember position" is off).
    pub fn clear_memory(&self) {
        self.0.borrow_mut().memory.clear();
    }

    /// A dialog opened: keep arrow keys inside `scope` until [`Self::pop_modal`].
    pub fn push_modal(&self, scope: &str) {
        let mut inner = self.0.borrow_mut();
        let back = inner.current.clone();
        inner.modals.push((scope.to_string(), back));
    }

    /// A dialog closed: release the scope and put focus back where it was.
    pub fn pop_modal(&self, scope: &str) {
        let back = {
            let mut inner = self.0.borrow_mut();
            let at = inner.modals.iter().rposition(|(s, _)| s == scope);
            let back = at.and_then(|i| inner.modals.remove(i).1);
            // One dialog gave way to another (the title menu's "Report a
            // problem"): focus is that one's now, and it hands it back here.
            match at.and_then(|i| inner.modals.get_mut(i)) {
                Some(next) => {
                    next.1 = back;
                    None
                }
                None => back,
            }
        };
        // Called while the dialog is being removed: a task spawned from its
        // scope would be cancelled with it, so this one is detached.
        let mounted =
            back.and_then(|id| self.0.borrow().entries.get(&id).map(|e| e.mounted.clone()));
        if let Some(m) = mounted {
            dioxus::core::spawn_forever(async move {
                let _ = m.set_focus(true).await;
            });
        }
    }

    /// The dialog `scope` is closing because it opens another screen, which
    /// picks its own first selection: focus doesn't go back to the opener.
    pub fn leave_modal(&self, scope: &str) {
        let mut inner = self.0.borrow_mut();
        if let Some(modal) = inner.modals.iter_mut().rfind(|(s, _)| s == scope) {
            modal.1 = None;
        }
    }

    /// Where the element `id` is in the window, for placing a menu by it.
    pub async fn place_of(&self, id: &str) -> Option<Rect> {
        let mounted = self.0.borrow().entries.get(id)?.mounted.clone();
        mounted.get_client_rect().await.ok().map(to_rect)
    }

    /// Whether a dialog currently holds focus.
    pub fn in_modal(&self) -> bool {
        !self.0.borrow().modals.is_empty()
    }

    /// Whether `group` is inside the innermost open dialog (always true when
    /// no dialog is open).
    fn in_scope(&self, group: Option<&str>) -> bool {
        let inner = self.0.borrow();
        match inner.modals.last() {
            None => true,
            Some((scope, _)) => group.is_some_and(|g| {
                g == scope
                    || g.strip_prefix(scope.as_str())
                        .is_some_and(|r| r.starts_with('-'))
            }),
        }
    }

    /// Focuses a specific element by id. Returns `false` if it isn't mounted.
    pub fn focus(&self, id: &str) -> bool {
        let mounted = self.0.borrow().entries.get(id).map(|e| e.mounted.clone());
        match mounted {
            Some(m) => {
                // `spawn_forever`: callers are often in a component that is
                // about to unmount (a closing dialog, a replaced view), and a
                // scoped task would be cancelled before focus moves.
                dioxus::core::spawn_forever(async move {
                    let _ = m.set_focus(true).await;
                });
                true
            }
            None => false,
        }
    }

    /// Focuses the first registered element of `group` (by on-screen order is
    /// not needed here: groups like season tabs register in render order).
    pub fn focus_first_in_group(&self, group: &str) -> bool {
        let first = {
            let inner = self.0.borrow();
            let mut ids: Vec<&String> = inner
                .entries
                .iter()
                .filter(|(_, e)| e.group.as_deref() == Some(group))
                .map(|(id, _)| id)
                .collect();
            ids.sort();
            ids.first().map(|s| s.to_string())
        };
        first.is_some_and(|id| self.focus(&id))
    }

    /// Focuses something sensible if nothing is focused yet: the element with
    /// `preferred` id if mounted, otherwise the top-left-most element.
    pub async fn ensure_focus(&self, preferred: Option<&str>) {
        if self
            .current()
            .is_some_and(|c| self.0.borrow().entries.contains_key(&c))
        {
            return;
        }
        if let Some(p) = preferred
            && self.focus(p)
        {
            return;
        }
        let rects = self.measure().await;
        let top_left = |content_only: bool| {
            rects
                .iter()
                .filter(|(_, r, g)| r.w > 0.0 && r.h > 0.0 && self.in_scope(g.as_deref()))
                // The screen's content before the top bar: otherwise the tallest
                // top-bar control (the account chip) is "first" and a TV starts
                // on it instead of on the screen.
                .filter(|(_, _, g)| !content_only || g.as_deref() != Some("nav"))
                .min_by(|a, b| {
                    (a.1.y, a.1.x)
                        .partial_cmp(&(b.1.y, b.1.x))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(id, _, _)| id.clone())
        };
        let first = top_left(true).or_else(|| top_left(false));
        if let Some(id) = first {
            self.focus(&id);
        }
    }

    /// Measures every registered element.
    async fn measure(&self) -> Vec<(String, Rect, Option<String>)> {
        let entries: Vec<(String, Rc<MountedData>, Option<String>)> = self
            .0
            .borrow()
            .entries
            .iter()
            .map(|(id, e)| (id.clone(), e.mounted.clone(), e.group.clone()))
            .collect();
        let mut out = Vec::with_capacity(entries.len());
        for (id, m, group) in entries {
            if let Ok(r) = m.get_client_rect().await {
                out.push((id, to_rect(r), group));
            }
        }
        out
    }

    /// Moves focus one step in `dir`. Returns `true` if focus moved.
    ///
    /// `wrap_group` enables "wrap around rows": at the end of a group, focus
    /// jumps to the opposite end of the same group. `fresh` is a new press
    /// rather than a held key: only that is answered at the end of a line.
    pub async fn navigate(
        &self,
        dir: Direction,
        remember: bool,
        wrap_group: bool,
        fresh: bool,
    ) -> bool {
        let mut rects = self.measure().await;
        // Inside a dialog, only its own elements are candidates.
        rects.retain(|(_, _, g)| self.in_scope(g.as_deref()));
        let current = self.current();
        let Some((from, group)) = current
            .as_ref()
            .and_then(|c| rects.iter().find(|(id, _, _)| id == c))
            .map(|(_, r, g)| (*r, g.clone()))
        else {
            self.ensure_focus(None).await;
            return true;
        };
        if dir == Direction::Down && group.as_deref() == Some("nav") {
            let below = self.0.borrow().below_bar.clone();
            if let Some(id) = below
                && rects.iter().any(|(r, _, _)| *r == id)
                && self.move_to(&id).await
            {
                return true;
            }
        }

        let column = self.0.borrow().column.clone();
        let candidates: Vec<Candidate<'_>> = rects
            .iter()
            .filter(|(_, _, g)| {
                column.as_deref().is_none_or(|c| {
                    keeps_column(dir, group.as_deref(), g.as_deref(), c, |g| self.is_line(g))
                })
            })
            .map(|(id, rect, g)| Candidate {
                id,
                rect: *rect,
                group: g.as_deref(),
            })
            .collect();
        let memory = self.0.borrow().memory.clone();
        let choice = engine::next(
            from,
            group.as_deref(),
            dir,
            &candidates,
            |g| {
                if remember {
                    memory.get(g).map(String::as_str)
                } else {
                    None
                }
            },
            |g| self.is_line(g),
        );

        let target = match choice {
            Some(ch) => {
                self.0.borrow_mut().last_move = Some(format!(
                    "{dir:?} → {} (score {:.0}{})",
                    candidates[ch.index].id,
                    ch.score,
                    if ch.from_memory {
                        ", from row memory"
                    } else {
                        ""
                    }
                ));
                Some(candidates[ch.index].id.to_string())
            }
            None if wrap_group && matches!(dir, Direction::Left | Direction::Right) => {
                // Wrap within the current group: jump to its far end.
                let siblings = candidates
                    .iter()
                    .filter(|c| c.group.is_some() && c.group == group.as_deref());
                let pick = if dir == Direction::Right {
                    siblings.min_by(|a, b| {
                        a.rect
                            .x
                            .partial_cmp(&b.rect.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                } else {
                    siblings.max_by(|a, b| {
                        a.rect
                            .x
                            .partial_cmp(&b.rect.x)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                };
                pick.map(|c| c.id.to_string())
            }
            None => None,
        };

        let Some(id) = target else {
            // The end of the line: a small push that way and back says the
            // press arrived and there's nothing more to come.
            if fresh && let Some(id) = current {
                let (x, y) = match dir {
                    Direction::Left => (-1, 0),
                    Direction::Right => (1, 0),
                    Direction::Up => (0, -1),
                    Direction::Down => (0, 1),
                };
                lumara_platform::glide::nudge(&id, x, y);
            }
            return false;
        };
        self.move_to(&id).await
    }

    /// Focuses `id` and brings all of it into view, glow included. Returns
    /// `false` if it isn't on screen.
    async fn move_to(&self, id: &str) -> bool {
        let mounted = self.0.borrow().entries.get(id).map(|e| e.mounted.clone());
        let Some(m) = mounted else { return false };
        // Focus first, scroll after: the browser's own scrolling jumps, and
        // stops at the element's edge.
        if !lumara_platform::reveal::focus_in_place(id) {
            let _ = m.set_focus(true).await;
        }
        lumara_platform::reveal::glide(id, GLOW_ROOM);
        true
    }
}

/// How long the selection may be nowhere before [`FocusManager::stand_in`]
/// moves it.
const STAND_IN_AFTER: std::time::Duration = std::time::Duration::from_millis(120);
/// How often it looks for something to select: about three seconds in all.
const STAND_IN_TRIES: u32 = 25;

/// Where `id` is on the page right now, if it's there.
fn measured(id: &str) -> Option<Rect> {
    match lumara_platform::reveal::place(id)[..] {
        [x, y, w, h] => Some(Rect::new(x, y, w, h)),
        _ => None,
    }
}

/// The id of the rectangle whose middle is closest to that of `was`, or the
/// topmost one when it isn't known where that was. Hidden ones don't count.
fn nearest(was: Option<Rect>, rects: &[(String, Rect)]) -> Option<String> {
    let shown = |r: &Rect| r.w > 0.0 && r.h > 0.0;
    let mid = |r: &Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let from = was.filter(shown).map(|r| mid(&r)).unwrap_or_default();
    let far = |r: &Rect| {
        let (x, y) = mid(r);
        (x - from.0).hypot(y - from.1)
    };
    rects
        .iter()
        .filter(|(_, r)| shown(r))
        .min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)))
        .map(|(id, _)| id.clone())
}

fn to_rect<U>(r: EuclidRect<f64, U>) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// Marks `group` as one line across the screen for as long as the calling
/// component is on it, so arrow keys treat a row of cards as a row.
pub fn use_focus_line(group: &str) {
    let focus = use_focus();
    let group = use_hook(|| {
        focus.add_row(group);
        group.to_string()
    });
    use_drop(move || focus.remove_row(&group));
}

/// Whether a move in `dir` from the group `from` to `to` respects `column`, a
/// menu down the side of the screen. Up and Down stay inside the menu, or
/// outside it: past the end of either, the nearest thing would be something in
/// the other. Lines such as the top bar are above both.
fn keeps_column(
    dir: Direction,
    from: Option<&str>,
    to: Option<&str>,
    column: &str,
    is_line: impl Fn(&str) -> bool,
) -> bool {
    dir.is_horizontal()
        || (from == Some(column)) == (to == Some(column))
        || from.is_some_and(&is_line)
        || to.is_some_and(is_line)
}

/// Marks `group` as a menu down the side of the calling screen, for as long as
/// it's open: Up and Down don't cross between it and what's beside it.
pub fn use_focus_column(group: &str) {
    let focus = use_focus();
    if focus.0.borrow().column.as_deref() != Some(group) {
        focus.0.borrow_mut().column = Some(group.to_string());
    }
    use_drop(move || focus.0.borrow_mut().column = None);
}

/// While the calling screen is open, Down from the top bar goes to `id`.
///
/// For a screen with a menu down its left side: the bar's icons sit above the
/// content, so geometry alone would pass the menu by and land on a setting,
/// where OK changes it.
pub fn use_below_bar(id: &str) {
    let focus = use_focus();
    if focus.0.borrow().below_bar.as_deref() != Some(id) {
        focus.0.borrow_mut().below_bar = Some(id.to_string());
    }
    use_drop(move || focus.0.borrow_mut().below_bar = None);
}

/// Returns the app's [`FocusManager`].
pub fn use_focus() -> FocusManager {
    use_context::<FocusManager>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_button_takes_over() {
        let at = |id: &str, x: f64, y: f64| (id.to_string(), Rect::new(x, y, 100.0, 40.0));
        let list = [
            at("top", 0.0, 0.0),
            at("next", 0.0, 210.0),
            at("last", 0.0, 400.0),
        ];
        let gone = Some(Rect::new(0.0, 160.0, 100.0, 40.0));
        assert_eq!(nearest(gone, &list).as_deref(), Some("next"));
        // Already off the page: start from the top.
        assert_eq!(nearest(None, &list).as_deref(), Some("top"));
        // Nothing to choose from, or nothing that can be seen.
        let hidden = [("hidden".to_string(), Rect::new(0.0, 0.0, 0.0, 0.0))];
        assert_eq!(nearest(gone, &hidden), None);
    }

    #[test]
    fn up_and_down_stay_on_their_side_of_a_menu() {
        let ok = |dir, from, to| keeps_column(dir, from, to, "menu", |g| g == "nav");
        let (menu, rows) = (Some("menu"), Some("rows"));
        assert!(ok(Direction::Down, menu, menu));
        assert!(ok(Direction::Down, rows, rows));
        assert!(ok(Direction::Down, rows, None));
        assert!(!ok(Direction::Down, rows, menu));
        assert!(!ok(Direction::Down, None, menu));
        assert!(!ok(Direction::Up, menu, rows));
        // Sideways is how to get across, and the top bar is above both.
        assert!(ok(Direction::Right, menu, rows));
        assert!(ok(Direction::Left, rows, menu));
        assert!(ok(Direction::Up, menu, Some("nav")));
        assert!(ok(Direction::Up, rows, Some("nav")));
    }
}
