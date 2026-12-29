//! A box of text to read: one stop for the remote, which Up and Down scroll.
//! Up at the top and Down at the end move on to what's next to it. Used for
//! patch notes and the server's logs.

use std::rc::Rc;

use dioxus::html::ScrollBehavior;
use dioxus::html::geometry::PixelsVector2D;
use dioxus::prelude::*;

use crate::focus::{Focusable, use_focus};

/// How far one press scrolls, as a share of the box.
const LOG_STEP: f64 = 0.8;
const PROSE_STEP: f64 = 0.4;

/// Where a press on `key` scrolls to, or `None` to let the selection move on.
fn target(key: &str, at: f64, step: f64, end: f64) -> Option<f64> {
    match key {
        "ArrowDown" if at < end - 1.0 => Some((at + step).min(end)),
        "ArrowUp" if at > 0.5 => Some((at - step).max(0.0)),
        _ => None,
    }
}

/// The box. `class` styles the part that scrolls.
#[component]
pub fn ReadingPane(
    id: String,
    /// Read out by screen readers.
    label: String,
    #[props(default)] class: String,
    /// Sentences to read rather than lines to skim: glides, in smaller steps,
    /// so the eye keeps its place (where motion is on).
    #[props(default)]
    prose: bool,
    children: Element,
) -> Element {
    let focus = use_focus();
    let mut mounted = use_signal(|| None::<Rc<MountedData>>);
    // Last scroll position and size, from scroll events, so key handling
    // can answer at once whether Up should scroll or leave the box.
    let mut top = use_signal(|| 0.0f64);
    let mut page = use_signal(|| 400.0f64);
    let mut max = use_signal(|| f64::MAX);
    let onkey = Callback::new(move |key: String| {
        let step = *page.peek() * if prose { PROSE_STEP } else { LOG_STEP };
        let Some(to) = target(&key, *top.peek(), step, *max.peek()) else {
            return false;
        };
        top.set(to);
        if let Some(m) = mounted.peek().clone() {
            let how = if prose {
                focus.scroll_behavior()
            } else {
                ScrollBehavior::Instant
            };
            spawn(async move {
                let _ = m.scroll(PixelsVector2D::new(0.0, to), how).await;
            });
        }
        true
    });
    rsx! {
        Focusable { id: id.clone(), group: id, class: "lm-reading", role: "region", label, onkey,
            div { class: "lm-reading-box {class}",
                onmounted: move |e: MountedEvent| async move {
                    let el = e.data();
                    // Text that fits doesn't scroll and never says so itself.
                    if let (Ok(all), Ok(seen)) = (el.get_scroll_size().await, el.get_client_rect().await) {
                        page.set(seen.size.height);
                        max.set((all.height - seen.size.height).max(0.0));
                    }
                    mounted.set(Some(el));
                },
                onscroll: move |e: ScrollEvent| {
                    let d = e.data();
                    top.set(d.scroll_top());
                    page.set(f64::from(d.client_height()));
                    max.set(f64::from(d.scroll_height() - d.client_height()).max(0.0));
                },
                {children}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn scrolls_until_an_end_then_lets_go() {
        assert_eq!(target("ArrowDown", 0.0, 100.0, 150.0), Some(100.0));
        assert_eq!(target("ArrowDown", 100.0, 100.0, 150.0), Some(150.0));
        assert_eq!(target("ArrowDown", 150.0, 100.0, 150.0), None);
        assert_eq!(target("ArrowUp", 150.0, 100.0, 150.0), Some(50.0));
        assert_eq!(target("ArrowUp", 0.0, 100.0, 150.0), None);
        // Nothing to scroll: both ways out are open.
        assert_eq!(target("ArrowDown", 0.0, 100.0, 0.0), None);
        assert_eq!(target("ArrowLeft", 50.0, 100.0, 150.0), None);
    }
}
