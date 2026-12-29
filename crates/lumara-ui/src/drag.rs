//! Pointer dragging (mouse, pen and touch) without platform glue.
//!
//! The browser's own answer to "keep receiving moves after the pointer leaves
//! the element" is pointer capture (`setPointerCapture`), which Dioxus doesn't
//! expose. Instead, while a drag is active the component that started it
//! renders a [`DragCatcher`]: a transparent layer over the whole window that
//! receives every move and the release, wherever the pointer goes. It exists
//! only during a drag, so it never blocks anything else.
//!
//! Used by the player's scrub bar and volume slider, the music scrub bar and
//! the Home rows editor in Settings. Pointer Events exist from Chromium 55, so
//! this works on 2020 TVs (Chromium 68/69) too.

use dioxus::prelude::*;

/// A pointer position in client (viewport) coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Pixels from the left of the viewport.
    pub x: f64,
    /// Pixels from the top of the viewport.
    pub y: f64,
}

impl Point {
    /// Reads the position of a pointer event.
    pub fn of(e: &PointerEvent) -> Self {
        let c = e.client_coordinates();
        Self { x: c.x, y: c.y }
    }
}

/// Where `x` falls along a bar that starts at `left` and is `width` wide, as
/// a fraction from 0 to 1. A zero-width bar (not measured yet) gives 0.
pub fn fraction(x: f64, left: f64, width: f64) -> f64 {
    if width > 0.0 {
        ((x - left) / width).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The full-window layer that follows a drag. Render it only while dragging.
///
/// `onmove` gets every pointer move; `onend` gets the release (or the browser
/// cancelling the pointer, e.g. a touch turned into a system gesture), with
/// `true` for a real release and `false` for a cancel.
#[component]
pub fn DragCatcher(
    onmove: EventHandler<Point>,
    onend: EventHandler<(Point, bool)>,
    /// CSS cursor while dragging ("grabbing", "ew-resize"...).
    #[props(default = "grabbing".to_string())]
    cursor: String,
) -> Element {
    rsx! {
        div {
            class: "lm-drag-catcher",
            style: "cursor: {cursor};",
            "aria-hidden": "true",
            onpointermove: move |e: PointerEvent| {
                e.prevent_default();
                onmove.call(Point::of(&e));
            },
            onpointerup: move |e: PointerEvent| onend.call((Point::of(&e), true)),
            onpointercancel: move |e: PointerEvent| onend.call((Point::of(&e), false)),
            // A mouse released outside the window never sends pointerup to the
            // page; leaving the window ends the drag where it was.
            onpointerleave: move |e: PointerEvent| onend.call((Point::of(&e), true)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_clamps_and_handles_unmeasured_bars() {
        assert_eq!(fraction(150.0, 100.0, 200.0), 0.25);
        assert_eq!(fraction(50.0, 100.0, 200.0), 0.0);
        assert_eq!(fraction(400.0, 100.0, 200.0), 1.0);
        assert_eq!(fraction(150.0, 100.0, 0.0), 0.0);
    }
}
