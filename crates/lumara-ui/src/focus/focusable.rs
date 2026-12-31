//! The focusable wrapper every interactive element on screen uses.

use dioxus::prelude::*;

use super::use_focus;

/// Wraps content in a focusable element registered with the [`FocusManager`].
///
/// - `id`: unique among elements on screen at the same time.
/// - `group`: e.g. the row id, enabling "remember position in rows".
/// - `onactivate`: OK/Enter, a click, or a tap.
/// - `onkey`: optional handler for keys *while focused* (DOM key names such
///   as `ArrowLeft`), used e.g. by settings rows to change a value in place
///   with Left/Right. Return `true` to consume the key so focus doesn't move.
/// - `tooltip`: a short label shown above the element on hover (after a
///   moment) and on keyboard focus (at once), for icon-only buttons. Drawn
///   by CSS from a `data-tooltip` attribute, so it adds no elements; hidden on
///   touch screens, where there's no hover.
#[component]
pub fn Focusable(
    id: String,
    #[props(default)] group: Option<String>,
    #[props(default = "".to_string())] class: String,
    #[props(default)] label: Option<String>,
    #[props(default = "button".to_string())] role: String,
    #[props(default)] current: bool,
    /// A toggle's state, read out by screen readers ("pressed"). Leave unset
    /// for things that aren't toggles.
    #[props(default)]
    pressed: Option<bool>,
    #[props(default)] onactivate: Option<EventHandler<()>>,
    #[props(default)] onkey: Option<Callback<String, bool>>,
    #[props(default)] onfocus: Option<EventHandler<()>>,
    #[props(default)] tooltip: Option<String>,
    /// Pointing at it selects it. Off for something the pointer crosses on its
    /// way to something else, where the arrows would then do another thing.
    #[props(default = true)]
    hover: bool,
    /// For something that opens a menu: whether that menu is open. Screen
    /// readers then say so. Leave unset for everything else.
    #[props(default)]
    menu_open: Option<bool>,
    /// Opens the element's actions: right-click, a long press on touch
    /// screens (browsers report it as a context menu), or the Menu key.
    #[props(default)]
    oncontext: Option<EventHandler<()>>,
    children: Element,
) -> Element {
    let focus = use_focus();
    let reg_id = id.clone();
    let drop_id = id.clone();
    let focus_for_drop = focus.clone();
    use_drop(move || focus_for_drop.unregister(&drop_id));

    let focus_id = id.clone();
    let f2 = focus.clone();
    let f3 = focus.clone();
    let f4 = focus.clone();
    let hover_id = id.clone();
    let leave_id = id.clone();
    let press_id = id.clone();

    let shown = try_use_context::<Shown>();
    let aria = current_attr(&role, current, pressed);
    rsx! {
        div {
            class: "lm-focusable {class}",
            "data-focus-id": "{id}",
            tabindex: "-1",
            role: "{role}",
            "aria-label": label,
            // Styling reads data-current; assistive tech gets the attribute
            // that fits the role (see `current_attr`).
            "data-current": if current { "true" } else { "false" },
            "aria-checked": aria.checked,
            "aria-selected": aria.selected,
            "aria-current": aria.current,
            "aria-pressed": aria.pressed,
            "aria-haspopup": menu_open.map(|_| "menu"),
            "aria-expanded": menu_open.map(|open| if open { "true" } else { "false" }),
            "data-tooltip": tooltip,
            onmounted: move |evt: MountedEvent| {
                focus.register(reg_id.clone(), group.clone(), evt.data(), false);
            },
            onfocus: move |_| {
                f2.did_focus(&focus_id);
                if let Some(h) = &onfocus {
                    h.call(());
                }
            },
            // Magic Remote / mouse: pointing at an element focuses it, but only
            // when the pointer actually moves (see `pointer_moved`).
            onmousemove: move |evt: MouseEvent| {
                let p = evt.screen_coordinates();
                if f3.pointer_moved(p.x, p.y) && hover && !f3.has_focus(&hover_id) {
                    f3.focus(&hover_id);
                }
            },
            onmouseleave: move |_| f4.pointer_left(&leave_id),
            oncontextmenu: move |evt: MouseEvent| {
                if let Some(h) = &oncontext {
                    evt.prevent_default();
                    h.call(());
                }
            },
            onclick: move |_| {
                if let Some(h) = &onactivate {
                    h.call(());
                }
            },
            onkeydown: move |evt: KeyboardEvent| {
                if shown.is_some_and(|s| !*s.0.peek()) {
                    return;
                }
                // Most of these stop here and never reach the app's own handler,
                // but someone is there.
                if let Some(idle) = try_consume_context::<crate::screensaver::Idle>() {
                    idle.touch();
                }
                let key = evt.key().to_string();
                if let Some(cb) = &onkey
                    && cb.call(key.clone())
                {
                    evt.prevent_default();
                    evt.stop_propagation();
                    return;
                }
                if key == "Enter"
                    && let Some(h) = &onactivate
                {
                    evt.prevent_default();
                    evt.stop_propagation();
                    // A remote's OK gives no feedback of its own.
                    lumara_platform::glide::press(&press_id);
                    h.call(());
                }
                if key == "ContextMenu"
                    && let Some(h) = &oncontext
                {
                    evt.prevent_default();
                    evt.stop_propagation();
                    h.call(());
                }
            },
            {children}
        }
    }
}

/// Provided by something that hides its buttons for a while but keeps the
/// selection on them (the player's controls). While it's `false`, a key means
/// nothing to the button nobody can see: the screen around it gets it.
#[derive(Clone, Copy, PartialEq)]
pub struct Shown(pub Signal<bool>);

/// The ARIA state for "chosen" or "on", picked by role so screen readers say
/// the right word: switches and radios are checked, other toggles pressed,
/// tabs and list options selected, and anything else (top-bar entries,
/// section links) is the current page. Only one attribute is set.
#[derive(Debug, Default, PartialEq)]
struct AriaCurrent {
    pressed: Option<&'static str>,
    checked: Option<&'static str>,
    selected: Option<&'static str>,
    current: Option<&'static str>,
}

fn current_attr(role: &str, current: bool, pressed: Option<bool>) -> AriaCurrent {
    let flag = |on: bool| if on { "true" } else { "false" };
    // On/off: a switch is checked (ARIA requires it), a toggle button is
    // pressed.
    if let Some(on) = pressed {
        return if role == "switch" {
            AriaCurrent {
                checked: Some(flag(on)),
                ..Default::default()
            }
        } else {
            AriaCurrent {
                pressed: Some(flag(on)),
                ..Default::default()
            }
        };
    }
    let flag = flag(current);
    match role {
        "radio" | "menuitemradio" | "menuitemcheckbox" => AriaCurrent {
            checked: Some(flag),
            ..Default::default()
        },
        "tab" | "option" => AriaCurrent {
            selected: Some(flag),
            ..Default::default()
        },
        _ => AriaCurrent {
            current: current.then_some("page"),
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod aria_tests {
    use super::*;

    #[test]
    fn chosen_state_matches_the_role() {
        assert_eq!(current_attr("radio", true, None).checked, Some("true"));
        assert_eq!(current_attr("radio", false, None).checked, Some("false"));
        assert_eq!(current_attr("radio", true, None).current, None);
        assert_eq!(current_attr("tab", true, None).selected, Some("true"));
        assert_eq!(current_attr("button", true, None).current, Some("page"));
        assert_eq!(current_attr("button", false, None), AriaCurrent::default());
        assert_eq!(
            current_attr("switch", false, Some(true)).checked,
            Some("true")
        );
        assert_eq!(current_attr("switch", false, Some(true)).pressed, None);
        assert_eq!(
            current_attr("button", false, Some(false)).pressed,
            Some("false")
        );
    }
}
