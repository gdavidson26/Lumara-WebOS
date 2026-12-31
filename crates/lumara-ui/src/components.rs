//! Shared building blocks. Screens compose these instead of styling their own
//! cards or rows (CLAUDE.md §12: one component library, used everywhere).

use std::rc::Rc;

use dioxus::html::ScrollBehavior;
use dioxus::html::geometry::PixelsVector2D;
use dioxus::prelude::*;

use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};

/// Card shape, from the `home.card_style` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardStyle {
    /// 2:3 poster.
    Poster,
    /// 16:9 still.
    Landscape,
    /// Small 2:3 poster.
    Compact,
}

impl CardStyle {
    /// Parses the setting's option id.
    pub fn from_id(id: &str) -> Self {
        match id {
            "landscape" => CardStyle::Landscape,
            "compact" => CardStyle::Compact,
            _ => CardStyle::Poster,
        }
    }

    fn class(self) -> &'static str {
        match self {
            CardStyle::Poster => "",
            CardStyle::Landscape => "lm-card-landscape",
            CardStyle::Compact => "lm-card-compact",
        }
    }
}

/// A horizontally scrolling row of cards with a title. `id` doubles as the
/// focus group, which enables "remember position in rows".
///
/// With a mouse, arrows appear at the row's ends while it's hovered (only on
/// a side with more to show) and scroll it by most of its width: a mouse
/// wheel only scrolls rows sideways with Shift held, which nobody knows.
#[component]
pub fn Row(
    id: String,
    title: String,
    children: Element,
    /// Leaves the heading out where the page has drawn one already; `title`
    /// still names the row for screen readers.
    #[props(default)]
    untitled: bool,
) -> Element {
    let app = crate::state::use_app();
    // A Magic Remote points too, but can't scroll sideways.
    let pointer = match app.form() {
        crate::form::FormFactor::Desktop => true,
        crate::form::FormFactor::Tv => {
            app.caps
                .read()
                .has(lumara_core::settings::Capability::PointerRemote)
                && app.flag("tv.pointer_rows", true)
        }
        crate::form::FormFactor::Touch => false,
    };
    crate::focus::use_focus_line(&id);
    let mut track = use_signal(|| None::<Rc<MountedData>>);
    // Whether there is more to scroll to on the left and on the right.
    let mut more = use_signal(|| (false, false));
    let measure = move || {
        spawn(async move {
            let Some(m) = track.peek().clone() else {
                return;
            };
            let (Ok(off), Ok(size), Ok(rect)) = (
                m.get_scroll_offset().await,
                m.get_scroll_size().await,
                m.get_client_rect().await,
            ) else {
                return;
            };
            let next = (off.x > 4.0, off.x + rect.size.width < size.width - 4.0);
            if *more.peek() != next {
                more.set(next);
            }
        });
    };
    let page = move |dir: f64| {
        spawn(async move {
            let Some(m) = track.peek().clone() else {
                return;
            };
            let (Ok(off), Ok(rect)) = (m.get_scroll_offset().await, m.get_client_rect().await)
            else {
                return;
            };
            let x = (off.x + dir * rect.size.width * 0.8).max(0.0);
            let _ = m
                .scroll(PixelsVector2D::new(x, 0.0), ScrollBehavior::Smooth)
                .await;
        });
    };
    let (left, right) = more();
    // The arrows only show under a pointer. A TV mostly has none, and measuring
    // makes the browser lay the page out at once: 200 ms while Home opened on a
    // 2020 LG, with the cards still coming in.
    let mouse_first = app.form() == crate::form::FormFactor::Desktop;
    let mut pointed = use_signal(|| false);
    let follow = move || {
        if mouse_first || *pointed.peek() {
            measure();
        }
    };
    rsx! {
        section { class: "lm-row", "aria-label": "{title}",
            onmouseenter: move |_| { pointed.set(true); follow(); },
            onmouseleave: move |_| pointed.set(false),
            if !untitled { h2 { class: "lm-row-title", "{title}" } }
            div { class: "lm-row-body",
                div { class: "lm-row-track", role: "list",
                    onmounted: move |e: MountedEvent| { track.set(Some(e.data())); follow(); },
                    onscroll: move |_| follow(),
                    {children}
                }
                if pointer && left {
                    button { class: "lm-row-arrow lm-row-arrow-left", r#type: "button", tabindex: "-1",
                        "aria-label": "{t(\"row.scroll_left\")}",
                        onclick: move |_| page(-1.0),
                        IconView { icon: Icon::Back }
                    }
                }
                if pointer && right {
                    button { class: "lm-row-arrow lm-row-arrow-right", r#type: "button", tabindex: "-1",
                        "aria-label": "{t(\"row.scroll_right\")}",
                        onclick: move |_| page(1.0),
                        IconView { icon: Icon::ChevronRight }
                    }
                }
            }
        }
    }
}

/// A loading/placeholder card. Real media cards (artwork, title, progress)
/// arrive with the Jellyfin adapter in Phase 2 and reuse the same shell.
#[component]
pub fn PlaceholderCard(
    id: String,
    group: String,
    style: CardStyle,
    /// Only a picture of a card, which the remote skips: a sixth of the work,
    /// for places that are held for a moment.
    #[props(default)]
    plain: bool,
) -> Element {
    if plain {
        return rsx! {
            div { class: "lm-card {style.class()}", "aria-hidden": "true",
                div { class: "lm-card-art lm-skeleton" }
                div { class: "lm-card-label lm-skeleton" }
            }
        };
    }
    rsx! {
        Focusable {
            id: "{id}",
            group: group,
            class: "lm-card {style.class()}",
            role: "listitem",
            label: t("home.row.placeholder").to_string(),
            div { class: "lm-card-art lm-skeleton" }
            div { class: "lm-card-label lm-skeleton" }
        }
    }
}

/// A page or list with nothing in it, or that couldn't be loaded: says which,
/// what to do about it, and offers the way on as buttons (`children`).
#[component]
pub fn EmptyState(
    icon: Icon,
    title: String,
    #[props(default)] text: Option<String>,
    /// Something went wrong (read out at once by screen readers).
    #[props(default)]
    problem: bool,
    #[props(default)] children: Element,
) -> Element {
    rsx! {
        div { class: "lm-empty-state", role: if problem { "alert" } else { "status" },
            span { class: "lm-empty-icon", "aria-hidden": "true", IconView { icon } }
            h2 { "{title}" }
            if let Some(line) = text { p { "{line}" } }
            div { class: "lm-form-actions", {children} }
        }
    }
}

/// What a button that starts something slow is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Work {
    /// Ready to be pressed.
    #[default]
    Idle,
    /// Under way: the button fills up. For work that doesn't say how far
    /// along it is, so the fill slows down and never reaches the end by
    /// itself, and no percentage is shown.
    Running,
    /// Finished: full.
    Done,
}

/// A pill button. `primary` uses the accent fill; `disabled` keeps it
/// focusable, dims it, and adds "unavailable" to what screen readers say.
#[component]
pub fn Button(
    id: String,
    label: String,
    #[props(default)] primary: bool,
    #[props(default)] disabled: bool,
    /// Destructive action (delete): drawn in red.
    #[props(default)]
    danger: bool,
    /// Focus group; required inside a [`Dialog`] (its scope) so arrow keys reach it.
    #[props(default)]
    group: Option<String>,
    /// An icon before the label (toolbar buttons such as Sort and Filters).
    #[props(default)]
    icon: Option<Icon>,
    /// What screen readers say instead of `label`, when the visible word
    /// alone is ambiguous in a list ("Forget" → "Forget Dune").
    #[props(default)]
    aria_label: Option<String>,
    /// Shows progress inside the button; pressing it does nothing meanwhile.
    #[props(default)]
    work: Work,
    #[props(default)] onactivate: Option<EventHandler<()>>,
) -> Element {
    // Disabled buttons stay focusable (so the remote doesn't skip over them
    // and lose its place) but look dimmed and do nothing when pressed.
    let mut class = String::from("lm-button");
    if primary {
        class.push_str(" lm-button-primary");
    }
    if danger {
        class.push_str(" lm-button-danger");
    }
    if disabled {
        class.push_str(" lm-button-disabled");
    }
    if work != Work::Idle {
        class.push_str(" lm-button-work");
    }
    let spoken = aria_label.unwrap_or_else(|| label.clone());
    let label_text = if disabled {
        format!("{spoken} ({})", crate::i18n::t("common.unavailable"))
    } else {
        spoken
    };
    rsx! {
        Focusable {
            id: "{id}",
            group,
            class: "{class}",
            label: label_text,
            onactivate: move |_| {
                if disabled || work != Work::Idle {
                    return;
                }
                if let Some(h) = &onactivate {
                    h.call(());
                }
            },
            if work != Work::Idle { span { class: "lm-button-fill", "aria-hidden": "true" } }
            if work == Work::Done { span { class: "lm-button-full", "aria-hidden": "true" } }
            if let Some(icon) = icon { IconView { icon } }
            span { class: "lm-button-label", "{label}" }
        }
    }
}

/// A modal dialog: a glass panel over a dim scrim, used for item actions,
/// pickers and confirmations.
///
/// While it's open, arrow keys stay inside it (every focusable inside uses a
/// focus group equal to `scope` or starting with `"{scope}-"`), Back or Esc
/// closes it, as does a click or tap on the scrim, and focus returns to
/// whatever opened it. `initial` is the element to focus first. A dialog
/// with several steps passes `onback`, so the Back key steps back a level
/// while the scrim and the close button still close it outright.
///
/// With `under` (a focus id) it opens as a menu right below that element
/// instead of in the middle, without a heading and with the page still in
/// view. Phones show the usual sheet from the bottom. `end` lines it up with
/// the element's right edge, for something at the right of the screen.
#[component]
pub fn Dialog(
    scope: String,
    title: String,
    onclose: EventHandler<()>,
    #[props(default)] onback: Option<EventHandler<()>>,
    #[props(default)] initial: Option<String>,
    #[props(default)] wide: bool,
    #[props(default)] under: Option<String>,
    #[props(default)] end: bool,
    children: Element,
) -> Element {
    let focus = crate::focus::use_focus();
    let under = under.filter(|_| crate::state::use_app().form() != crate::form::FormFactor::Touch);
    let menu = under.is_some();
    // Where the menu goes, once measured; it's kept out of sight until then.
    let mut spot = use_signal(|| None::<(f64, f64)>);
    let place_focus = focus.clone();
    use_hook(move || {
        if let Some(id) = under {
            spawn(async move {
                let at = place_focus.place_of(&id).await;
                spot.set(Some(at.map_or((0.0, 0.0), |r| {
                    (if end { r.x + r.w } else { r.x }, r.y + r.h)
                })));
            });
        }
    });
    let (open_focus, open_scope) = (focus.clone(), scope.clone());
    use_hook(move || {
        open_focus.push_modal(&open_scope);
        let f = open_focus.clone();
        spawn(async move {
            // The dialog's elements register over the next few frames; keep
            // trying the intended one briefly before falling back to any.
            for _ in 0..12 {
                crate::time::sleep(std::time::Duration::from_millis(25)).await;
                if initial.as_deref().is_some_and(|i| f.focus(i)) {
                    return;
                }
                if initial.is_none() {
                    break;
                }
            }
            f.focus_first_in_group(&open_scope);
        });
    });
    let (close_focus, close_scope) = (focus.clone(), scope.clone());
    use_drop(move || close_focus.pop_modal(&close_scope));
    let class = match (menu, wide) {
        (true, _) if end => "lm-dialog lm-dialog-under lm-dialog-under-end lm-glass",
        (true, _) => "lm-dialog lm-dialog-under lm-glass",
        (false, true) => "lm-dialog lm-dialog-wide lm-glass",
        (false, false) => "lm-dialog lm-glass",
    };
    let place = spot().map(|(x, y)| {
        if end {
            format!("right: calc(100% - {x:.1}px); top: {y:.1}px;")
        } else {
            format!("left: {x:.1}px; top: {y:.1}px;")
        }
    });
    rsx! {
        div { class: if menu { "lm-dialog-layer lm-dialog-layer-under" } else { "lm-dialog-layer" },
            onkeydown: move |evt: KeyboardEvent| {
                let key = evt.key().to_string();
                // Backspace deletes text inside fields rather than closing.
                if key == "Backspace" && focus.current_is_text_input() {
                    return;
                }
                if crate::focus::keys::map(&key, crate::app::key_code(&evt))
                    == Some(crate::focus::keys::RemoteKey::Back)
                {
                    evt.prevent_default();
                    evt.stop_propagation();
                    match onback {
                        Some(back) => back.call(()),
                        None => onclose.call(()),
                    }
                }
            },
            div { class: "lm-dialog-scrim", onclick: move |_| onclose.call(()) }
            div { class: "{class}", role: if menu { "menu" } else { "dialog" }, "aria-modal": "true", "aria-label": "{title}",
                style: place, "data-placed": if menu && spot().is_none() { "false" } else { "true" },
                if !menu { div { class: "lm-dialog-head",
                    h2 { class: "lm-dialog-title", "{title}" }
                    Focusable { id: format!("{scope}-close"), group: format!("{scope}-head"), class: "lm-chip-remove",
                        label: t("dialog.close").to_string(), onactivate: move |_| onclose.call(()),
                        IconView { icon: Icon::Close }
                    }
                } }
                {children}
            }
        }
    }
}

/// A yes/no confirmation: a sentence explaining what happens and two buttons,
/// with Cancel focused first so a stray OK never confirms something
/// destructive. `busy` dims both buttons while the action runs.
///
/// The work behind `onconfirm` should run in the calling screen's scope (an
/// effect watching a signal), not in a task spawned from the dialog, which
/// would end when the dialog closes (CLAUDE.md §15i).
#[component]
pub fn ConfirmDialog(
    scope: String,
    title: String,
    body: String,
    action: String,
    #[props(default)] danger: bool,
    #[props(default)] busy: bool,
    /// Starts on the action instead of Cancel, for something that is easy to
    /// put back and that the person has just asked for.
    #[props(default)]
    ready: bool,
    onconfirm: EventHandler<()>,
    onclose: EventHandler<()>,
) -> Element {
    let (go, cancel) = (format!("{scope}-go"), format!("{scope}-cancel"));
    let initial = if ready { go.clone() } else { cancel.clone() };
    rsx! {
        Dialog { scope: scope.clone(), title, initial, onclose: move |_| onclose.call(()),
            p { class: "lm-dialog-text", "{body}" }
            div { class: "lm-form-actions",
                Button { id: go, group: scope.clone(), danger, primary: !danger, disabled: busy,
                    label: action, onactivate: move |_| onconfirm.call(()) }
                Button { id: cancel, group: scope.clone(), disabled: busy,
                    label: t("reviews.cancel").to_string(), onactivate: move |_| onclose.call(()) }
            }
        }
    }
}

/// Someone's initial in a small round badge. Decorative: the name is beside it.
#[component]
pub fn Avatar(name: String) -> Element {
    let initial = name.chars().next().unwrap_or('?').to_uppercase();
    rsx! { span { class: "lm-avatar", "aria-hidden": "true", "{initial}" } }
}

/// One row in a dialog's list of actions: an icon (optional, for plain lists
/// of values) and a label, optionally marked as current (a tick) or
/// dangerous (delete).
#[component]
pub fn DialogAction(
    id: String,
    group: String,
    #[props(default)] icon: Option<Icon>,
    /// A person's name: their initial shows where the icon would be.
    #[props(default)]
    person: Option<String>,
    label: String,
    #[props(default)] detail: Option<String>,
    #[props(default)] checked: bool,
    #[props(default)] danger: bool,
    /// Puts the detail beside the label instead of under it.
    #[props(default)]
    inline: bool,
    /// What it is outside a menu: "radio" in a list of choices, "button".
    #[props(default = "menuitem")]
    role: &'static str,
    onactivate: EventHandler<()>,
) -> Element {
    let class = if danger {
        "lm-dialog-action lm-dialog-danger"
    } else if inline {
        "lm-dialog-action lm-dialog-action-inline"
    } else {
        "lm-dialog-action"
    };
    rsx! {
        Focusable { id, group, class: "{class}", label: label.clone(), current: checked, role,
            onactivate: move |_| onactivate.call(()),
            if let Some(icon) = icon { span { class: "lm-dialog-action-icon", IconView { icon } } }
            if let Some(name) = person { span { class: "lm-dialog-action-icon", Avatar { name } } }
            span { class: "lm-dialog-action-text",
                span { class: "lm-dialog-action-label", "{label}" }
                if let Some(d) = detail { span { class: "lm-dialog-action-detail", "{d}" } }
            }
            if checked { span { class: "lm-dialog-action-check", IconView { icon: Icon::Check } } }
        }
    }
}

/// A compact on/off chip for toolbars ("Wrap lines"): a small switch and a
/// label. Use the full settings row (`lm-setting` + `lm-switch`) for options
/// that need help text.
#[component]
pub fn ToggleChip(
    id: String,
    label: String,
    on: bool,
    #[props(default)] group: Option<String>,
    onchange: EventHandler<bool>,
) -> Element {
    rsx! {
        // A toggle button (aria-pressed) rather than role=switch: Focusable
        // can't set aria-checked, and screen readers read both the same way.
        Focusable { id, group, class: "lm-chip-toggle lm-toggle-chip", pressed: on,
            label: label.clone(), onactivate: move |_| onchange.call(!on),
            span { class: "lm-switch lm-switch-small", "data-on": if on { "true" } else { "false" }, "aria-hidden": "true" }
            span { "{label}" }
        }
    }
}

/// A round, icon-only button (favorite, more actions). `label` is what
/// screen readers say and what shows as a tooltip; `pressed` marks a toggle
/// that's on (a favorite), drawn in the accent colour.
#[component]
pub fn IconButton(
    id: String,
    icon: Icon,
    label: String,
    #[props(default)] pressed: bool,
    #[props(default)] group: Option<String>,
    onactivate: EventHandler<()>,
) -> Element {
    let class = if pressed {
        "lm-button lm-button-icon lm-button-pressed"
    } else {
        "lm-button lm-button-icon"
    };
    rsx! {
        Focusable { id, group, class: "{class}", label: label.clone(), current: pressed, tooltip: label.clone(),
            onactivate: move |_| onactivate.call(()),
            IconView { icon }
        }
    }
}
