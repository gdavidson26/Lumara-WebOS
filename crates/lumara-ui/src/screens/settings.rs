//! Settings screen, generated from the settings schema.
//!
//! Nothing here knows about individual settings. Each row is rendered from its
//! [`SettingDef`] by kind, which is how every platform gets the same Settings
//! UI while only showing what that device supports (CLAUDE.md §13).
//!
//! Remote controls (TV): the arrow keys only ever move, and only OK changes
//! something. OK flips a switch, opens the options of a choice or a color, and
//! picks up a slider, which Left and Right then move until OK or Back puts it
//! down. Left leads back to the menu of sections from every row, and so does
//! Back. The pane at the right explains the selected setting and shows what
//! there is to choose from, so the rows themselves are one line each.
//!
//! Pointer devices (desktop and touch) get controls you point at instead (see
//! `settings_pointer.rs`), with the explanation under each. Toggles are the
//! whole row everywhere.

use dioxus::prelude::*;
use lumara_core::companion::UserList;
use lumara_core::settings::{self, Section, SettingDef, SettingKind, SettingValue, Source};

use crate::app::{FocusWhenReady, Route, use_initial_focus};
use crate::components::{Dialog, DialogAction};
use crate::focus::{Focusable, keys, use_below_bar, use_focus, use_focus_column};
use crate::i18n::{list_label, section_label, t};
use crate::icons::{Icon, IconView};
use crate::screens::settings_aside::SettingAside;
use crate::screens::settings_color::{ColorMenu, ColorValue, color_name};
use crate::screens::settings_list::ListEditor;
use crate::screens::settings_pointer::PointerRow;
use crate::screens::title_lists::TitleList;
use crate::state::use_app;

/// Focus group of the menu of sections.
const SECTIONS: &str = "settings-sections";

/// The color setting whose menu is open. Rows open it; the screen draws it.
#[derive(Clone, Copy)]
pub(super) struct OpenMenu(pub(super) Signal<Option<&'static str>>);

/// The control (by its focus id) that OK has picked up: a slider being moved
/// or a list row looking for its place. The arrow keys work on it until OK or
/// Back puts it down, or the selection goes elsewhere.
#[derive(Clone, Copy)]
pub(super) struct Held(pub(super) Signal<Option<String>>);

/// How long the selection rests on a row before the pane at the right follows.
/// Holding Down passes rows faster than that, and drawing the pane for each
/// would only slow the rows down.
const ASIDE_REST: std::time::Duration = std::time::Duration::from_millis(90);

/// How long the selection rests on a section, on a TV, before that section
/// opens beside the menu. Long enough to walk down the menu without drawing
/// every page on the way.
const OPEN_REST: std::time::Duration = std::time::Duration::from_millis(260);

/// The section a menu link's focus id stands for.
fn section_of(id: &str) -> Option<Section> {
    id.strip_prefix("section-").and_then(Section::from_id)
}

/// The focus id of the first control in `section`: where Right from the menu
/// goes. Without it the closest one by height would do, which in a short
/// section is "Reset to default".
fn first_control(section: Section, defs: &[&'static SettingDef]) -> Option<String> {
    settings::grouped(section, defs)
        .into_iter()
        .flat_map(|(_, defs)| defs)
        .find(|d| !matches!(d.kind, SettingKind::OrderedList(_)))
        .map(|d| format!("setting-{}", d.id))
        // A copy that a store updates has no settings here, only buttons.
        .or_else(|| (section == Section::About).then(|| "about-whats-new".into()))
}

/// The icon beside a section's name in the menu.
fn section_icon(section: Section) -> Icon {
    match section {
        Section::Appearance => Icon::Appearance,
        Section::Home => Icon::Home,
        Section::Playback => Icon::PlayOutline,
        Section::Subtitles => Icon::Subtitles,
        Section::Tv => Icon::Tv,
        Section::Navigation => Icon::Move,
        Section::Shortcuts => Icon::Keyboard,
        Section::Requests => Icon::Inbox,
        Section::Notifications => Icon::Bell,
        Section::Privacy => Icon::Shield,
        Section::Accessibility => Icon::Person,
        Section::About => Icon::Info,
    }
}

/// The Settings screen for one section.
#[component]
pub fn Settings(section: String) -> Element {
    let state = use_app();
    let nav = navigator();
    let platform = state.platform();
    let caps = state.caps.read().clone();
    let sections = settings::sections(platform, &caps);
    let current = Section::from_id(&section)
        .filter(|s| sections.contains(s))
        .unwrap_or(Section::Appearance);
    let defs = settings::visible_in(current, platform, &caps);
    // The open section's link, so Back/OK from a deep link lands in context.
    let link = format!("section-{}", current.id());
    use_initial_focus(link.clone());
    use_below_bar(&link);
    let tv = state.form() == crate::form::FormFactor::Tv;
    let focus = use_focus();
    use_focus_column(SECTIONS);
    let (open_link, back_link) = (link.clone(), link.clone());
    let back_focus = focus.clone();
    let menu = use_context_provider(|| OpenMenu(Signal::new(None)));
    let mut held = use_context_provider(|| Held(Signal::new(None)));
    // What the pane at the right is about: the focus id it last rested on.
    let mut looking = use_signal(|| None::<String>);
    let mut looked = use_signal(|| 0u32);
    let nav_focus = focus.clone();
    let look = move |id: Option<String>| {
        if !tv {
            return;
        }
        let turn = looked.peek().wrapping_add(1);
        looked.set(turn);
        spawn(async move {
            crate::time::sleep(ASIDE_REST).await;
            if *looked.peek() != turn {
                return;
            }
            let section = id.as_deref().and_then(section_of);
            if *looking.peek() != id {
                looking.set(id);
            }
            // Resting on a section opens it, so the page beside the menu is
            // always the one that's selected.
            if let Some(section) = section.filter(|s| *s != current) {
                crate::time::sleep(OPEN_REST).await;
                if *looked.peek() == turn {
                    nav.replace(Route::Settings {
                        section: section.id().to_string(),
                    });
                }
            }
        });
    };
    // The row left for the menu, to come back to with Right.
    let mut left_at = use_signal(|| None::<(Section, String)>);
    let (enter_focus, all_caps) = (focus.clone(), state.caps);
    let enter = move |evt: KeyboardEvent| {
        let key = evt.key().to_string();
        let code = crate::app::key_code(&evt);
        if !tv || keys::map(&key, code) != Some(keys::RemoteKey::Right) {
            return;
        }
        let Some(target) = enter_focus.current().as_deref().and_then(section_of) else {
            return;
        };
        let defs = settings::visible_in(target, platform, &all_caps.peek());
        let Some(first) = first_control(target, &defs) else {
            return;
        };
        evt.prevent_default();
        evt.stop_propagation();
        // Whatever was about to open after a rest: this is what's wanted now.
        let turn = looked.peek().wrapping_add(1);
        looked.set(turn);
        if target != current {
            nav.replace(Route::Settings {
                section: target.id().to_string(),
            });
        }
        let back_to = left_at
            .peek()
            .clone()
            .filter(|(s, _)| *s == target)
            .map(|(_, id)| id);
        let f = enter_focus.clone();
        spawn(async move {
            if back_to.is_some_and(|id| f.focus(&id)) {
                return;
            }
            // A section that has just opened takes a moment to be drawn.
            for _ in 0..40 {
                // Someone pressed something else meanwhile.
                if *looked.peek() != turn || f.focus(&first) {
                    return;
                }
                crate::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        });
    };
    let (mut look_nav, mut look_row) = (look, look);
    // A phone's sections are a strip to swipe: keep the open one in view.
    let touch = state.form() == crate::form::FormFactor::Touch;
    let strip = link.clone();
    use_effect(use_reactive!(|(strip, touch)| {
        if touch {
            lumara_platform::reveal::glide(&strip, 1.0);
        }
    }));

    rsx! {
        // Outside the panel: its blur would hold a full-screen layer inside it.
        if let Some(id) = menu.0() { AccentMenu { id } ChoiceMenu { id } }
        // On a TV, opening Settings goes straight to its menu instead of
        // staying on the icon in the top bar.
        if tv { FocusWhenReady { id: link } }
        div { class: "lm-settings",
            nav { class: "lm-settings-nav lm-glass", "aria-label": "{t(\"settings.title\")}",
                onfocusin: move |_| look_nav(nav_focus.current().filter(|id| id.starts_with("section-"))),
                onkeydown: enter,
                h2 { "{t(\"settings.title\")}" }
                for s in sections {
                    Focusable {
                        key: "{s.id()}",
                        id: format!("section-{}", s.id()),
                        group: SECTIONS.to_string(),
                        class: "lm-section-link",
                        current: s == current,
                        onactivate: move |_| { nav.replace(Route::Settings { section: s.id().to_string() }); },
                        IconView { icon: section_icon(s) }
                        span { "{section_label(s.id())}" }
                    }
                }
            }
            div { class: "lm-settings-panel lm-glass", role: "region", "aria-label": "{section_label(current.id())}",
                onfocusin: move |_| {
                    // Left returns to the open section, not to one that was
                    // only passed on the way here.
                    focus.remember(SECTIONS, &open_link);
                    let at = focus.current();
                    if held.0.peek().is_some() && *held.0.peek() != at {
                        held.0.set(None);
                    }
                    if let Some(id) = at.clone().filter(|_| tv) {
                        left_at.set(Some((current, id)));
                    }
                    look_row(at);
                },
                // Back puts down what's picked up, then goes to the menu; from
                // there it leaves Settings.
                onkeydown: move |evt: KeyboardEvent| {
                    let key = evt.key().to_string();
                    let code = crate::app::key_code(&evt);
                    if !tv || keys::map(&key, code) != Some(keys::RemoteKey::Back) {
                        return;
                    }
                    evt.prevent_default();
                    evt.stop_propagation();
                    if held.0.peek().is_some() {
                        held.0.set(None);
                    } else {
                        back_focus.focus(&back_link);
                    }
                },
                h3 { "{section_label(current.id())}" }
                // Its own scroller on a TV: the page, the bar and both sides
                // stay still, so only this part is drawn again.
                // A new one for each section, so every page starts at its top.
                for page in [current] {
                    div { key: "{page.id()}", class: "lm-settings-scroll",
                        for (n, (heading, defs)) in settings::grouped(current, &defs).into_iter().enumerate() {
                            section { key: "{n}-{current.id()}", class: "lm-settings-group",
                                if let Some(h) = heading { h4 { "{t(h)}" } }
                                for def in defs {
                                    if matches!(def.kind, SettingKind::OrderedList(_)) {
                                        ListEditor { key: "{def.id}", id: def.id }
                                    } else {
                                        SettingRow { key: "{def.id}", id: def.id }
                                    }
                                    // The subtitle look, right under its last
                                    // setting; on a TV it's in the pane beside them.
                                    if !tv && def.id == "playback.subtitle_position" {
                                        crate::screens::player::subtitles::SubtitlePreview { key: "{def.id}-preview" }
                                    }
                                }
                            }
                        }
                        // Companion lists live with the settings they relate to.
                        if current == Section::Home { TitleList { list: UserList::Hidden } }
                        if current == Section::Playback { TitleList { list: UserList::Spoiler } }
                        // What the on-device taste engine has learned, and erasing it.
                        if current == Section::Privacy { crate::screens::privacy::SavedSignIns {} crate::screens::household::ShareSwitch {} crate::screens::privacy::TasteProfile {} }
                        if current == Section::About {
                            crate::screens::about::About {}
                        } else {
                            // A new one for each section: focus knows a control by the
                            // id it was drawn with first, and this one's would change.
                            for s in [current] { ResetSection { key: "{s.id()}", section: s } }
                        }
                    }
                }
            }
            if tv { SettingAside { section: current, at: looking() } }
        }
    }
}

/// A note beside a setting's name, only where someone else chose the value.
/// That it's a default, or that it was changed, says nothing anyone needs.
pub(super) fn source_label(source: &Source) -> Option<&'static str> {
    match source {
        Source::Default | Source::PlatformDefault(_) | Source::Set(_) | Source::Synced => None,
        Source::ServerDefault => Some(t("settings.source.server")),
    }
}

/// A setting's value in words, for places that list values rather than edit
/// them (the admin's server defaults).
pub(crate) fn value_text(def: &SettingDef, value: &SettingValue) -> String {
    match (def.kind, value) {
        (SettingKind::Toggle, SettingValue::Bool(b)) => {
            t(if *b { "common.on" } else { "common.off" }).to_string()
        }
        (SettingKind::Choice(opts), SettingValue::Choice(c)) => opts
            .iter()
            .find(|o| o.id == c)
            .map(|o| t(o.label_key).to_string())
            .unwrap_or_default(),
        (SettingKind::Range { unit_key, .. }, SettingValue::Int(i)) => {
            format!("{i}{}", unit_key.map(t).unwrap_or(""))
        }
        (SettingKind::Color(_), SettingValue::Color(c)) => c.to_uppercase(),
        (SettingKind::Key, SettingValue::Key(k)) if k.is_empty() => {
            t("shortcuts.unset").to_string()
        }
        (SettingKind::Key, SettingValue::Key(k)) => settings::keys::display(k),
        (SettingKind::OrderedList(_), SettingValue::List(items)) => items
            .iter()
            .map(|r| list_label(def.id, r))
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// Most options OK steps through; a longer choice opens a menu instead. With
/// two there's only one other, so a menu would be a detour.
const MAX_STEPS: usize = 2;

/// What pressing OK on a row does.
#[derive(Debug, Clone, PartialEq)]
enum Press {
    /// Saves this value.
    Set(SettingValue),
    /// Opens the menu with the options.
    Menu,
    /// Picks the slider up, for Left and Right to move.
    Hold,
    /// Nothing: not a row for a remote.
    Nothing,
}

/// What OK does on `def`, whose value is `value`.
fn press(def: &SettingDef, value: &SettingValue) -> Press {
    match (def.kind, value) {
        (SettingKind::Toggle, SettingValue::Bool(on)) => Press::Set(SettingValue::Bool(!on)),
        (SettingKind::Choice(opts), _) if opts.len() > MAX_STEPS => Press::Menu,
        (SettingKind::Choice(opts), SettingValue::Choice(c)) => {
            opts.iter().find(|o| o.id != c).map_or(Press::Nothing, |o| {
                Press::Set(SettingValue::Choice(o.id.to_string()))
            })
        }
        (SettingKind::Color(_), _) => Press::Menu,
        (SettingKind::Range { .. }, _) => Press::Hold,
        _ => Press::Nothing,
    }
}

/// A slider's value one step up (`delta` = 1) or down (-1), if it has any left.
fn slid(def: &SettingDef, value: &SettingValue, delta: i64) -> Option<SettingValue> {
    let (SettingKind::Range { min, max, step, .. }, SettingValue::Int(i)) = (def.kind, value)
    else {
        return None;
    };
    let next = (*i + step * delta).clamp(min, max);
    (next != *i).then_some(SettingValue::Int(next))
}

/// One generated settings row (toggle, choice, range or color).
#[component]
fn SettingRow(id: &'static str) -> Element {
    let mut state = use_app();
    let mut menu = use_context::<OpenMenu>();
    let mut held = use_context::<Held>();
    // A memo, so picking one slider up doesn't draw every row again.
    let is_held =
        use_memo(move || held.0.read().as_deref() == Some(format!("setting-{id}").as_str()))();
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    if matches!(def.kind, SettingKind::Key) {
        return rsx! { KeyRow { id } };
    }
    let pointer = state.form() != crate::form::FormFactor::Tv;
    if pointer
        && matches!(
            def.kind,
            SettingKind::Choice(_) | SettingKind::Color(_) | SettingKind::Range { .. }
        )
    {
        return rsx! { PointerRow { id } };
    }
    let Some(resolved) = state.resolve(id) else {
        return rsx! {};
    };
    let value = resolved.value.clone();
    let source = source_label(&resolved.source);

    let v_ok = value.clone();
    let v_key = value.clone();

    let control = match (def.kind, &value) {
        (SettingKind::Toggle, SettingValue::Bool(on)) => rsx! {
            span { class: "lm-setting-value",
                // Decorative: the row itself is the switch (role and state
                // below), so screen readers hear one control, not two.
                span { class: "lm-switch", "data-on": "{on}", "aria-hidden": "true" }
            }
        },
        (SettingKind::Choice(opts), SettingValue::Choice(c)) => {
            let label = opts
                .iter()
                .find(|o| o.id == c)
                .map(|o| t(o.label_key))
                .unwrap_or("");
            if opts.len() > MAX_STEPS {
                rsx! { span { class: "lm-setting-value lm-chevrons", "{label}" } }
            } else {
                rsx! { span { class: "lm-setting-value", "{label}" } }
            }
        }
        (
            SettingKind::Range {
                min, max, unit_key, ..
            },
            SettingValue::Int(i),
        ) => {
            let pct = if max > min {
                (i - min) * 100 / (max - min)
            } else {
                0
            };
            let unit = unit_key.map(t).unwrap_or("");
            rsx! {
                span { class: "lm-setting-value lm-slider-value", "data-held": if is_held { "true" },
                    span { class: "lm-slider", span { class: "lm-slider-fill", style: "width: {pct}%;" } }
                    "{i}{unit}"
                }
            }
        }
        // The whole row is the control: OK opens the menu below.
        (SettingKind::Color(_), SettingValue::Color(c)) => rsx! {
            span { class: "lm-setting-value lm-color-value", ColorValue { value: c.clone() } }
        },
        _ => rsx! {},
    };

    // A toggle row is a switch with an on/off state; other rows are buttons
    // that step or open their value.
    let (role, pressed) = match (def.kind, &value) {
        (SettingKind::Toggle, SettingValue::Bool(on)) => ("switch", Some(*on)),
        _ => ("button", None),
    };
    let label = match &value {
        SettingValue::Color(c) => format!("{}: {}", t(def.label_key), color_name(c)),
        _ => t(def.label_key).to_string(),
    };
    rsx! {
        Focusable {
            id: "setting-{id}",
            group: "settings-rows".to_string(),
            class: "lm-setting",
            role: role.to_string(),
            pressed,
            label,
            onactivate: move |_| match press(def, &v_ok) {
                Press::Set(next) => state.set(id, next),
                Press::Menu => menu.0.set(Some(id)),
                Press::Hold => held.0.set((!is_held).then(|| format!("setting-{id}"))),
                Press::Nothing => {}
            },
            onkey: move |key: String| {
                if !is_held {
                    return false;
                }
                let delta = match key.as_str() {
                    "ArrowLeft" => -1,
                    "ArrowRight" => 1,
                    // Moving on puts it down.
                    _ => return false,
                };
                if let Some(next) = slid(def, &v_key, delta) {
                    state.set(id, next);
                }
                // Also at its end: the selection stays with the slider.
                true
            },
            div { class: "lm-setting-line",
                span { class: "lm-setting-label",
                    "{t(def.label_key)}"
                    if let Some(src) = source { span { class: "lm-setting-source", "{src}" } }
                }
                {control}
            }
            // A TV has it in the pane at the right instead.
            if pointer { div { class: "lm-setting-help", "{t(def.help_key)}" } }
        }
    }
}

/// The menu of a color setting. Picking a color saves it and closes the menu.
#[component]
fn AccentMenu(id: &'static str) -> Element {
    let mut state = use_app();
    let mut menu = use_context::<OpenMenu>();
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let SettingKind::Color(colors) = def.kind else {
        return rsx! {};
    };
    let value = match state.resolve(id).map(|r| r.value) {
        Some(SettingValue::Color(c)) => c,
        _ => String::new(),
    };
    rsx! {
        ColorMenu { id, title: t(def.label_key).to_string(), colors, value,
            onpick: move |c| {
                state.set(id, SettingValue::Color(c));
                menu.0.set(None);
            },
            onclose: move |_| menu.0.set(None),
        }
    }
}

/// The menu of a choice with many options, for a remote: stepping through 28
/// languages one press at a time is no way to find one.
#[component]
fn ChoiceMenu(id: &'static str) -> Element {
    let mut state = use_app();
    let mut menu = use_context::<OpenMenu>();
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let SettingKind::Choice(options) = def.kind else {
        return rsx! {};
    };
    let value = state.choice(id, "");
    let scope = format!("setting-{id}-menu");
    let option = |o: &str| format!("{scope}-{o}");
    rsx! {
        Dialog { scope: scope.clone(), title: t(def.label_key).to_string(), initial: option(&value), onclose: move |_| menu.0.set(None),
            for o in options.iter() {
                DialogAction { key: "{o.id}", id: option(o.id), group: scope.clone(), label: t(o.label_key).to_string(), checked: o.id == value,
                    onactivate: move |_| {
                        state.set(id, SettingValue::Choice(o.id.to_string()));
                        menu.0.set(None);
                    }
                }
            }
        }
    }
}

/// A keyboard shortcut: the current key, and "Change" to record a new one.
///
/// While recording, the next key press becomes the binding (Esc cancels,
/// Backspace removes it). A key another action already uses moves to this
/// one, and the row says where it came from, so two actions never share a key.
#[component]
fn KeyRow(id: &'static str) -> Element {
    let mut state = use_app();
    let focus = use_focus();
    let mut recording = use_signal(|| false);
    let mut note = use_signal(|| None::<String>);
    let Some(def) = settings::find(id) else {
        return rsx! {};
    };
    let Some(resolved) = state.resolve(id) else {
        return rsx! {};
    };
    let binding = resolved.value.as_key().unwrap_or_default().to_string();
    let shown = if binding.is_empty() {
        t("shortcuts.unset").to_string()
    } else {
        settings::keys::display(&binding)
    };
    let source = source_label(&resolved.source);
    let label = t(def.label_key);

    // Back to the Change button once recording ends.
    let refocus = move || {
        let f = focus.clone();
        spawn(async move {
            crate::time::sleep(std::time::Duration::from_millis(16)).await;
            f.focus(&format!("setting-{id}"));
        });
    };

    let record = move |evt: KeyboardEvent| {
        // Nothing reaches the app's own key handling while recording.
        evt.prevent_default();
        evt.stop_propagation();
        match evt.key().to_string().as_str() {
            "Escape" => {
                recording.set(false);
                refocus();
            }
            "Backspace" => {
                state.set(id, SettingValue::Key(String::new()));
                note.set(None);
                recording.set(false);
                refocus();
            }
            _ => match crate::shortcuts::press(&evt) {
                None => note.set(Some(t("shortcuts.reserved").to_string())),
                Some(b) => {
                    let mut moved = None;
                    for other in crate::shortcuts::all() {
                        if other.setting_id() != id && crate::shortcuts::binding(&state, other) == b
                        {
                            state.set(other.setting_id(), SettingValue::Key(String::new()));
                            moved = Some(t(&other.label_key()).to_string());
                        }
                    }
                    state.set(id, SettingValue::Key(b));
                    note.set(moved.map(|m| t("shortcuts.moved").replace("{action}", &m)));
                    recording.set(false);
                    refocus();
                }
            },
        }
    };

    rsx! {
        div { class: "lm-setting lm-setting-static", role: "group", "aria-label": "{label}",
            div { class: "lm-setting-line",
                span { class: "lm-setting-label",
                    "{label}"
                    if let Some(src) = source { span { class: "lm-setting-source", "{src}" } }
                }
                span { class: "lm-setting-value lm-key-control",
                    if recording() {
                        div {
                            class: "lm-key-capture",
                            tabindex: "0",
                            role: "textbox",
                            "aria-label": "{label}",
                            onmounted: move |e: MountedEvent| {
                                spawn(async move {
                                    let _ = e.data().set_focus(true).await;
                                });
                            },
                            onkeydown: record,
                            onblur: move |_| recording.set(false),
                            "{t(\"shortcuts.press\")}"
                        }
                    } else {
                        kbd { class: "lm-kbd", "data-unset": "{binding.is_empty()}", "{shown}" }
                        Focusable {
                            id: "setting-{id}",
                            group: "settings-rows".to_string(),
                            class: "lm-select",
                            label: t("shortcuts.change_named").replace("{action}", label),
                            onactivate: move |_| {
                                note.set(None);
                                recording.set(true);
                            },
                            "{t(\"shortcuts.change\")}"
                        }
                    }
                }
            }
            if let Some(n) = note() { div { class: "lm-setting-note", role: "status", "{n}" } }
            div { class: "lm-setting-help", "{t(def.help_key)}" }
        }
    }
}

/// "Reset to default" for every setting in a section.
#[component]
fn ResetSection(section: Section) -> Element {
    let mut state = use_app();
    let platform = state.platform();
    let caps = state.caps.read().clone();
    let ids: Vec<&'static str> = settings::visible_in(section, platform, &caps)
        .iter()
        .map(|d| d.id)
        .collect();
    rsx! {
        Focusable {
            id: "reset-{section.id()}",
            group: "settings-rows".to_string(),
            class: "lm-setting lm-setting-reset",
            onactivate: move |_| {
                for id in &ids {
                    state.reset(id);
                }
            },
            span { class: "lm-setting-label", "{t(\"settings.reset\")}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliders_step_and_stop_at_their_ends() {
        let slide = |v, delta| {
            settings::find("appearance.glass_intensity")
                .and_then(|d| slid(d, &SettingValue::Int(v), delta))
        };
        assert_eq!(slide(100, 1), None);
        assert_eq!(slide(70, -1), Some(SettingValue::Int(60)));
        assert_eq!(slide(70, 1), Some(SettingValue::Int(80)));
        // Only a slider slides.
        let theme = settings::find("appearance.theme");
        let dark = SettingValue::Choice("dark".into());
        assert_eq!(theme.and_then(|d| slid(d, &dark, 1)), None);
    }

    #[test]
    fn ok_flips_steps_opens_or_picks_up() {
        let ok = |id: &str, v: SettingValue| settings::find(id).map(|d| press(d, &v));
        let on = |b| SettingValue::Bool(b);
        assert_eq!(
            ok("appearance.clock", on(true)),
            Some(Press::Set(on(false)))
        );
        assert_eq!(
            ok("appearance.clock", on(false)),
            Some(Press::Set(on(true)))
        );
        // Two options: the other one. More: a menu to choose from.
        let choice = |c: &str| SettingValue::Choice(c.into());
        assert_eq!(
            ok("appearance.density", choice("compact")),
            Some(Press::Set(choice("comfortable")))
        );
        assert_eq!(ok("appearance.theme", choice("dark")), Some(Press::Menu));
        let blue = SettingValue::Color("#8AA2F4".into());
        assert_eq!(ok("appearance.accent", blue), Some(Press::Menu));
        assert_eq!(
            ok("appearance.glass_intensity", SettingValue::Int(70)),
            Some(Press::Hold)
        );
    }
}
