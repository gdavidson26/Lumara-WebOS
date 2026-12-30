//! The player's on-screen controls.
//!
//! Quiet by design: a title at the top, controls floating over the bottom of
//! the picture (scrub bar, times, a handful of icon buttons) with only a soft
//! shade behind them, and side panels for tracks and playback info. Secondary
//! buttons stay dimmed until pointed at or focused. The video is the hero, so
//! everything fades away after a few seconds of playback and comes back on any
//! input.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::{ItemKind, MediaItem};
use lumara_core::playback::{MediaStream, SegmentKind, StreamKind};
use lumara_core::track_name::TrackName;
use lumara_playback::Reason;

use super::session::{Prepared, Steps, format_time, skip_label};
use super::slow::SlowLine;
use super::{Ctl, Menu, rung_key, tracks_of};
use crate::app::use_initial_focus;
use crate::components::Button;
use crate::focus::{FocusManager, Focusable, use_focus};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::hero_images;
use crate::session::use_connection;
use crate::shortcuts::Action;
use crate::viewing::{SLEEP_MINUTES, Sleep};

/// Width of the trickplay preview, in rem.
const PREVIEW_REM: f64 = 11.0;

/// The full control layer for a playing item.
#[component]
pub fn Chrome(prepared: Prepared, steps: Steps, onback: EventHandler<()>) -> Element {
    let ctl = use_context::<Ctl>();
    let companion = crate::companion::use_companion();
    // Hidden, the buttons leave every key to the player.
    use_context_provider(|| crate::focus::Shown(ctl.visible));
    use_initial_focus("player-play");
    let item = prepared.item.clone();
    let prepared_for_bookmark = prepared.clone();
    let (_, _, logo) = hero_images(&item);
    let (title, subtitle) = titles(&item);
    let menu = (ctl.menu)();
    let paused = (ctl.paused)();
    let fill = (ctl.fill)();
    let mut app = crate::state::use_app();
    // Volume lives on the desktop only: TVs and phones have volume keys that
    // drive the system volume, which a web page can't see or change.
    let desktop = app.form() == crate::form::FormFactor::Desktop;
    let tv = app.form() == crate::form::FormFactor::Tv;
    // The bar's height places the skip and up-next cards just above it.
    let mut bar_el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let measure_bar = move || {
        spawn(async move {
            crate::time::sleep(Duration::from_millis(16)).await;
            if let Some(m) = bar_el.peek().clone()
                && let Ok(r) = m.get_client_rect().await
            {
                let mut h = ctl.bar_h;
                if (*h.peek() - r.size.height).abs() > 0.5 {
                    h.set(r.size.height);
                }
            }
        });
    };
    // Re-measure when the controls come back (the window may have changed).
    use_effect(move || {
        if (ctl.visible)() {
            measure_bar();
        }
    });
    // For menus opened from another menu. It's made here because this outlives
    // both: what a menu starts itself ends when it's taken away.
    let focus = use_focus();
    let onmenu = use_callback(move |menu: Menu| toggle_menu(ctl, &focus, menu));
    let can_find = super::find_subs::offered(&use_connection(), &prepared);
    // Live TV: no scrub bar or skipping, a programme bar and channel list instead.
    let live = super::live::is_live(&prepared);
    let rewind = t("player.rewind").replace("{s}", &format!("{:.0}", steps.back));
    let forward = t("player.forward").replace("{s}", &format!("{:.0}", steps.forward));
    // Tooltips name each icon button, with its keyboard shortcut on desktop.
    let tip =
        move |label: &str, action: Option<Action>| crate::shortcuts::tooltip(&app, label, action);
    let play_label = if paused {
        t("player.play")
    } else {
        t("player.pause")
    };
    let fit_label = if fill {
        t("player.fit")
    } else {
        t("player.fill")
    };

    rsx! {
        div { class: "lm-player-chrome",
            div { class: "lm-player-top",
                Focusable { id: "player-back", group: "player-top".to_string(), class: "lm-icon-button", label: t("player.back").to_string(), tooltip: tip(t("player.back"), None),
                    onactivate: move |_| onback.call(()),
                    IconView { icon: Icon::Back }
                }
                div { class: "lm-player-title",
                    div { class: "lm-player-name",
                        crate::media::TitleLogo { src: logo, class: "lm-player-logo", title: title.clone(), h1 { "{title}" } }
                        if !live { super::formats::Formats { prepared: prepared.clone() } }
                    }
                    if let Some(s) = subtitle { p { "{s}" } }
                }
            }
            div { class: "lm-player-bottom",
                onmounted: move |e: MountedEvent| { bar_el.set(Some(e.data())); measure_bar(); },
                if live {
                    super::live::LiveBar { channel_id: item.id.clone() }
                } else {
                    Scrubber { prepared: prepared.clone(), steps }
                    div { class: "lm-player-times",
                        span { "{format_time((ctl.position)())}" }
                        span { class: "lm-player-ends", "{ends_line(&ctl)}" }
                        span { "-{format_time(((ctl.duration)() - (ctl.position)()).max(0.0))}" }
                    }
                }
                div { class: "lm-player-buttons",
                    div { class: "lm-player-group",
                        if !live {
                            Focusable { id: "player-rewind", group: "player-buttons".to_string(), class: "lm-icon-button", label: rewind.clone(), tooltip: tip(&rewind, Some(Action::JumpBack)),
                                onactivate: move |_| { ctl.jump(-steps.back); ctl.poke(); },
                                IconView { icon: Icon::Rewind }
                            }
                        }
                        Focusable { id: "player-play", group: "player-buttons".to_string(), class: "lm-icon-button lm-icon-button-main",
                            label: play_label.to_string(), tooltip: tip(play_label, Some(Action::PlayPause)),
                            onactivate: move |_| { ctl.toggle_play(); ctl.poke(); },
                            IconView { icon: if paused { Icon::Play } else { Icon::Pause } }
                        }
                        if !live {
                            Focusable { id: "player-forward", group: "player-buttons".to_string(), class: "lm-icon-button", label: forward.clone(), tooltip: tip(&forward, Some(Action::JumpForward)),
                                onactivate: move |_| { ctl.jump(steps.forward); ctl.poke(); },
                                IconView { icon: Icon::Forward }
                            }
                        }
                    }
                    div { class: "lm-player-group",
                        if desktop { VolumeControl {} }
                        // Shown even with one track, so you can always see
                        // what's playing and know there's nothing to switch to.
                        if !tracks_of(&prepared, StreamKind::Audio).is_empty() {
                            MenuButton { id: "player-audio", icon: Icon::Audio, label: t("player.audio").to_string(), menu: Menu::Audio, action: Action::Audio }
                        }
                        if !tracks_of(&prepared, StreamKind::Subtitle).is_empty() || can_find {
                            MenuButton { id: "player-subs", icon: Icon::Subtitles, label: t("player.subtitles").to_string(), menu: Menu::Subtitles, action: Action::Subtitles }
                        }
                        if live {
                            MenuButton { id: "player-channels", icon: Icon::Tv, label: t("livetv.channels").to_string(), menu: Menu::Channels }
                        }
                        if super::chapters::has_chapters(&prepared) {
                            MenuButton { id: "player-chapters", icon: Icon::Chapters, label: t("player.chapters").to_string(), menu: Menu::Chapters }
                        }
                        MenuButton { id: "player-sleep", icon: Icon::Clock, label: t("player.sleep").to_string(), menu: Menu::Sleep }
                        MenuButton { id: "player-info", icon: Icon::Info, label: t("player.info").to_string(), menu: Menu::Info, action: Action::Info }
                        if *companion.available.read() {
                            Focusable { id: "player-bookmark", group: "player-buttons".to_string(), class: "lm-icon-button", label: t("player.bookmark").to_string(), tooltip: tip(t("player.bookmark"), Some(Action::Bookmark)),
                                onactivate: move |_| {
                                    let p = prepared_for_bookmark.clone();
                                    ctl.flash(super::bookmarks::add_here(&p.item, *ctl.position.peek()));
                                    ctl.poke();
                                },
                                IconView { icon: Icon::Bookmark }
                            }
                        }
                        Focusable { id: "player-fit", group: "player-buttons".to_string(), class: "lm-icon-button",
                            label: fit_label.to_string(), tooltip: tip(fit_label, Some(Action::Fit)),
                            onactivate: move |_| { ctl.toggle_fill(&mut app); ctl.poke(); },
                            IconView { icon: if fill { Icon::Fit } else { Icon::Fill } }
                        }
                        // Only where the browser has picture-in-picture.
                        if (ctl.video)().as_ref().is_some_and(|v| v.pip_supported()) {
                            Focusable { id: "player-pip", group: "player-buttons".to_string(), class: "lm-icon-button",
                                label: t("player.pip").to_string(), tooltip: tip(t("player.pip"), Some(Action::Pip)),
                                onactivate: move |_| { if let Some(v) = (ctl.video)().as_ref() { v.toggle_pip(); } },
                                IconView { icon: Icon::Pip }
                            }
                        }
                        // An app on a TV always fills the screen.
                        if !tv { Focusable { id: "player-fullscreen", group: "player-buttons".to_string(), class: "lm-icon-button", label: t("player.fullscreen").to_string(), tooltip: tip(t("player.fullscreen"), Some(Action::Fullscreen)),
                            onactivate: move |_| { if let Some(v) = (ctl.video)().as_ref() { v.toggle_fullscreen(); } },
                            IconView { icon: Icon::Fullscreen }
                        } }
                    }
                }
            }
            if menu.is_some() { MenuScope {} }
            match menu {
                Some(Menu::Audio) => rsx! { TrackPanel { prepared: prepared.clone(), kind: StreamKind::Audio, onmenu } },
                Some(Menu::Subtitles) => rsx! { TrackPanel { prepared: prepared.clone(), kind: StreamKind::Subtitle, onmenu } },
                Some(Menu::Second) => rsx! { SecondPanel { prepared: prepared.clone() } },
                Some(Menu::FindSubtitles) => rsx! { super::find_subs::FindPanel { prepared: prepared.clone() } },
                Some(Menu::Chapters) => rsx! { super::chapters::ChaptersPanel { prepared: prepared.clone() } },
                Some(Menu::Channels) => rsx! { super::live::ChannelsPanel { prepared: prepared.clone() } },
                Some(Menu::Info) => rsx! { InfoPanel { prepared: prepared.clone() } },
                Some(Menu::Sleep) => rsx! { SleepPanel { live, episode: item.kind == ItemKind::Episode } },
                None => rsx! {},
            }
        }
    }
}

/// "Ends at 10:45 PM", and what's left on the sleep timer.
fn ends_line(ctl: &Ctl) -> String {
    let mut parts = Vec::new();
    let left = (ctl.duration)() - (ctl.position)();
    if left > 0.0
        && let Some(clock) = crate::time::clock_in(left.round() as i64)
    {
        parts.push(t("player.ends_at").replace("{t}", &clock));
    }
    let sleep = (ctl.viewing.sleep)();
    if let Some(n) = sleep.minutes_left(crate::time::now_ms()) {
        parts.push(t("player.sleep.left").replace("{n}", &n.to_string()));
    }
    parts.join(" \u{00b7} ")
}

/// Title and second line: "Show" + "S1 · E2 · Episode", or the film title.
pub fn titles(item: &MediaItem) -> (String, Option<String>) {
    match (&item.kind, &item.episode) {
        (ItemKind::Episode, Some(ep)) => {
            let mut parts = Vec::new();
            if let Some(s) = ep.season {
                parts.push(format!("S{s}"));
            }
            if let Some(e) = ep.episode {
                parts.push(format!("E{e}"));
            }
            parts.push(item.title.clone());
            (ep.series_name.clone(), Some(parts.join(" · ")))
        }
        _ => (item.title.clone(), item.year.map(|y| y.to_string())),
    }
}

/// Keeps the arrows inside the open menu, and puts the selection back on the
/// button it was opened from when it closes. Without it, Left from a menu
/// lands on the scrub bar behind it, and the next press jumps the film.
#[component]
fn MenuScope() -> Element {
    let focus = use_focus();
    let close = focus.clone();
    use_hook(move || focus.push_modal("player-menu"));
    use_drop(move || close.pop_modal("player-menu"));
    rsx! {}
}

/// Opens `menu` with the remote's selection inside it, or closes it when it's
/// the one that's open. Every way to a menu comes through here (its button,
/// a key, the remote's color buttons), so none of them leaves the selection
/// behind on the control bar.
pub(super) fn toggle_menu(ctl: Ctl, focus: &FocusManager, menu: Menu) {
    let mut open = ctl.menu;
    if *open.peek() == Some(menu) {
        open.set(None);
    } else {
        open.set(Some(menu));
        let f = focus.clone();
        spawn(async move {
            // The menu is drawn first.
            crate::time::sleep(Duration::from_millis(32)).await;
            // Track lists open on the track in use.
            let in_use = match menu {
                Menu::Subtitles => (*ctl.subtitle.peek()).map(|i| format!("player-track-{i}")),
                Menu::Audio => (*ctl.audio.peek()).map(|i| format!("player-track-{i}")),
                Menu::Second => ctl.second_now().map(|i| format!("player-second-{i}")),
                Menu::Info => Some("player-info-keep".to_string()),
                _ => None,
            };
            if !in_use.is_some_and(|id: String| f.focus(&id)) {
                f.focus_first_in_group("player-menu");
            }
        });
    }
    ctl.poke();
}

#[component]
fn MenuButton(
    id: String,
    icon: Icon,
    label: String,
    menu: Menu,
    /// The keyboard shortcut that does the same, shown in the tooltip.
    #[props(default)]
    action: Option<Action>,
) -> Element {
    let ctl = use_context::<Ctl>();
    let app = crate::state::use_app();
    let tooltip = crate::shortcuts::tooltip(&app, &label, action);
    let focus = use_focus();
    let open = (ctl.menu)() == Some(menu);
    rsx! {
        Focusable { id: "{id}", group: "player-buttons".to_string(), class: "lm-icon-button", label: label.clone(), current: open, tooltip,
            onactivate: move |_| {
                toggle_menu(ctl, &focus, menu);
            },
            IconView { icon }
        }
    }
}

/// Mute button and volume slider. Drag or click the slider, use the mouse
/// wheel over it, or Up/Down when it's focused (Left/Right keep moving
/// between buttons, so the slider never traps the keyboard). The level is
/// saved when a change ends, so the next video starts there.
#[component]
fn VolumeControl() -> Element {
    let ctl = use_context::<Ctl>();
    let mut app = crate::state::use_app();
    let mut el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    // Slider track position in client coordinates (left, width).
    let mut bar = use_signal(|| (0.0f64, 0.0f64));
    let mut dragging = use_signal(|| false);
    let muted = (ctl.muted)();
    let volume = (ctl.volume)();
    let level = if muted { 0.0 } else { volume };
    let pct = level * 100.0;
    let icon = if level <= 0.0 {
        Icon::Muted
    } else if level < 0.5 {
        Icon::VolumeLow
    } else {
        Icon::Volume
    };
    let measure = move || {
        spawn(async move {
            if let Some(m) = el.peek().clone()
                && let Ok(r) = m.get_client_rect().await
            {
                bar.set((r.origin.x, r.size.width));
            }
        });
    };
    let set_at = move |x: f64| {
        let (left, w) = *bar.peek();
        if w > 0.0 {
            ctl.set_volume(crate::drag::fraction(x, left, w));
        }
    };

    rsx! {
        div { class: if dragging() { "lm-volume lm-volume-dragging" } else { "lm-volume" },
            Focusable { id: "player-mute", group: "player-buttons".to_string(), class: "lm-icon-button",
                label: if muted { t("player.unmute").to_string() } else { t("player.mute").to_string() },
                tooltip: crate::shortcuts::tooltip(&app, if muted { t("player.unmute") } else { t("player.mute") }, Some(Action::Mute)),
                onactivate: move |_| { ctl.toggle_mute(); ctl.poke(); },
                IconView { icon }
            }
            Focusable { id: "player-volume", group: "player-buttons".to_string(), class: "lm-volume-slider", role: "slider",
                label: super::volume_label(level),
                onkey: Callback::new(move |key: String| {
                    let delta = match key.as_str() {
                        "ArrowUp" => super::VOLUME_STEP,
                        "ArrowDown" => -super::VOLUME_STEP,
                        _ => return false,
                    };
                    let from = if *ctl.muted.peek() { 0.0 } else { *ctl.volume.peek() };
                    ctl.set_volume(from + delta);
                    ctl.save_volume(&mut app);
                    ctl.poke();
                    true
                }),
                div { class: "lm-volume-hit",
                    onmouseenter: move |_| measure(),
                    onpointerdown: move |e: PointerEvent| {
                        if !e.is_primary() || e.trigger_button().is_some_and(|b| b != dioxus::html::input_data::MouseButton::Primary) {
                            return;
                        }
                        e.prevent_default();
                        set_at(crate::drag::Point::of(&e).x);
                        dragging.set(true);
                        ctl.poke();
                    },
                    onwheel: move |e: WheelEvent| {
                        e.prevent_default();
                        let dy = e.delta().strip_units().y;
                        if dy == 0.0 {
                            return;
                        }
                        let from = if *ctl.muted.peek() { 0.0 } else { *ctl.volume.peek() };
                        ctl.set_volume(from + if dy < 0.0 { super::VOLUME_STEP } else { -super::VOLUME_STEP });
                        ctl.save_volume(&mut app);
                        ctl.poke();
                    },
                    // Measured, not the padded hit area around it, so the
                    // level under the pointer is the level you get.
                    div { class: "lm-volume-track",
                        onmounted: move |e: MountedEvent| { el.set(Some(e.data())); measure(); },
                        div { class: "lm-volume-level", style: "width: {pct:.1}%" }
                        div { class: "lm-volume-thumb", style: "left: {pct:.1}%" }
                    }
                }
            }
            if dragging() {
                crate::drag::DragCatcher {
                    onmove: move |p: crate::drag::Point| { set_at(p.x); ctl.poke(); },
                    onend: move |_| {
                        dragging.set(false);
                        ctl.save_volume(&mut app);
                    },
                }
            }
        }
    }
}

/// The scrub bar: buffered and played ranges, a thumb, and trickplay
/// previews while seeking with the remote or hovering with a mouse.
///
/// Mouse and touch can drag the thumb: it and the played fill follow the
/// pointer, the preview shows where you'll land, and the seek happens once,
/// on release (seeking on every move would make the server restart a stream
/// dozens of times). A press without moving is a click-to-seek.
#[component]
fn Scrubber(prepared: Prepared, steps: Steps) -> Element {
    let ctl = use_context::<Ctl>();
    let conn = use_connection();
    // Where a drag currently is, in seconds; `None` when not dragging.
    let mut drag = use_signal(|| None::<f64>);
    let mut el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    // Bar position in page coordinates (left, width). Pointer math uses page
    // coordinates because offsets would be relative to whichever child (the
    // thumb, the played fill) happens to be under the pointer.
    let mut bar = use_signal(|| (0.0f64, 0.0f64));
    let duration = (ctl.duration)();
    let pct = |t: f64| {
        if duration > 0.0 {
            (t / duration * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    };
    let dragging = drag();
    let played = pct(dragging.unwrap_or_else(|| (ctl.position)()));
    let buffered = pct((ctl.buffered)());
    let preview = dragging.or((ctl.preview)());

    let measure = move || {
        spawn(async move {
            if let Some(m) = el.peek().clone()
                && let Ok(r) = m.get_client_rect().await
            {
                bar.set((r.origin.x, r.size.width));
            }
        });
    };

    let tile = preview.and_then(|t| {
        let info = ctl.extras.read().trickplay.clone()?;
        let server = conn.server()?;
        let (sheet, col, row) = info.locate(t);
        let url = server.trickplay_sheet_url(&prepared.item.id, &prepared.source.id, &info, sheet);
        let h = PREVIEW_REM * info.height as f64 / info.width.max(1) as f64;
        Some((url, col, row, info.tile_width, h))
    });

    rsx! {
        Focusable {
            id: "player-scrub",
            group: "player-scrub".to_string(),
            class: if dragging.is_some() { "lm-scrub lm-scrub-dragging" } else { "lm-scrub" },
            role: "slider",
            // The pointer crosses it on the way to the buttons, and still
            // clicks and drags it. Selecting it too would leave the arrows
            // jumping through the film.
            hover: false,
            label: format!("{} {}", format_time((ctl.position)()), format_time(duration)),
            onkey: Callback::new(move |key: String| {
                match key.as_str() {
                    // A slip on the way here from the buttons.
                    "ArrowLeft" | "ArrowRight" if !ctl.meant(true) => {}
                    "ArrowLeft" => ctl.jump(-steps.back),
                    "ArrowRight" => ctl.jump(steps.forward),
                    // There's nothing else OK could mean on the bar.
                    "Enter" => ctl.toggle_play(),
                    _ => return false,
                }
                ctl.poke();
                true
            }),
            div {
                class: "lm-scrub-hit",
                onmounted: move |e: MountedEvent| { el.set(Some(e.data())); measure(); },
                onmouseenter: move |_| measure(),
                onmousemove: move |e: MouseEvent| {
                    if drag.peek().is_some() {
                        return;
                    }
                    let (left, w) = *bar.peek();
                    let d = *ctl.duration.peek();
                    if w > 0.0 && d > 0.0 {
                        let mut p = ctl.preview;
                        p.set(Some(crate::drag::fraction(e.client_coordinates().x, left, w) * d));
                    }
                },
                onmouseleave: move |_| { let mut p = ctl.preview; p.set(None); },
                onpointerdown: move |e: PointerEvent| {
                    // Primary button / a single touch only.
                    if !e.is_primary() || e.trigger_button().is_some_and(|b| b != dioxus::html::input_data::MouseButton::Primary) {
                        return;
                    }
                    e.prevent_default();
                    let (left, w) = *bar.peek();
                    let d = *ctl.duration.peek();
                    if w > 0.0 && d > 0.0 {
                        drag.set(Some(crate::drag::fraction(crate::drag::Point::of(&e).x, left, w) * d));
                        ctl.poke();
                    }
                    // The layout may have changed since the last measure (a
                    // touch never sends mouseenter); later moves use the new size.
                    measure();
                },
                div { class: "lm-scrub-track",
                    div { class: "lm-scrub-buffer", style: "width: {buffered}%" }
                    div { class: "lm-scrub-played", style: "width: {played}%" }
                    super::chapters::ChapterMarks { chapters: prepared.item.chapters.clone(), duration }
                    super::bookmarks::BookmarkMarks { item_id: prepared.item.id.clone(), duration }
                    div { class: "lm-scrub-thumb", style: "left: {played}%" }
                }
            }
            if dragging.is_some() {
                crate::drag::DragCatcher {
                    cursor: "grabbing".to_string(),
                    onmove: move |p: crate::drag::Point| {
                        let (left, w) = *bar.peek();
                        let d = *ctl.duration.peek();
                        if d > 0.0 {
                            drag.set(Some(crate::drag::fraction(p.x, left, w) * d));
                            ctl.poke();
                        }
                    },
                    onend: move |(_, released): (crate::drag::Point, bool)| {
                        let target = *drag.peek();
                        drag.set(None);
                        let mut pv = ctl.preview;
                        pv.set(None);
                        if released && let Some(t) = target {
                            ctl.seek_to(t);
                        }
                        ctl.poke();
                    },
                }
            }
            if let Some(t) = preview {
                div { class: "lm-scrub-preview", style: "left: {pct(t)}%",
                    if let Some((url, col, row, across, h)) = tile {
                        div {
                            class: "lm-scrub-tile",
                            style: "width: {PREVIEW_REM}rem; height: {h}rem; background-image: url('{url}'); background-size: {PREVIEW_REM * across as f64}rem auto; background-position: -{PREVIEW_REM * col as f64}rem -{h * row as f64}rem;",
                        }
                    }
                    span { "{format_time(t)}" }
                }
            }
        }
    }
}

/// Audio or subtitle choices.
#[component]
fn TrackPanel(prepared: Prepared, kind: StreamKind, onmenu: EventHandler<Menu>) -> Element {
    let ctl = use_context::<Ctl>();
    let streams = tracks_of(&prepared, kind);
    let current = if kind == StreamKind::Audio {
        (ctl.audio)()
    } else {
        (ctl.subtitle)()
    };
    let title = if kind == StreamKind::Audio {
        t("player.audio")
    } else {
        t("player.subtitles")
    };
    let close = move || {
        let mut m = ctl.menu;
        m.set(None);
    };
    let subtitles = kind == StreamKind::Subtitle;
    let second = subtitles && current.is_some() && !second_choices(&prepared, current).is_empty();
    let second_now = ctl
        .second_now()
        .and_then(|i| prepared.source.stream(i))
        .map(|s| s.track_name().name);
    let find = subtitles && super::find_subs::offered(&use_connection(), &prepared);
    rsx! {
        div { class: "lm-player-menu lm-glass", role: "dialog", "aria-label": "{title}",
            h2 { "{title}" }
            if kind == StreamKind::Subtitle {
                Focusable { id: "player-sub-off", group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio", current: current.is_none(),
                    onactivate: move |_| { ctl.set_subtitle(None); close(); },
                    "{t(\"player.subtitles_off\")}"
                }
            }
            for s in streams {
                TrackItem { key: "{s.index}", stream: s.clone(), kind, selected: current == Some(s.index), onpick: move |_| close() }
            }
            // Burned-in subtitles are part of the picture and can't move.
            if kind == StreamKind::Subtitle && current.and_then(|i| prepared.source.stream(i)).is_some_and(|s| !super::session::needs_burn_in(s)) {
                SubtitleTiming {}
            }
            if second || find {
                div { class: "lm-menu-more",
                    if second {
                        MoreItem { id: "player-sub-second", to: Menu::Second, onmenu, name: t("player.second").to_string(),
                            detail: second_now.unwrap_or_else(|| t("player.subtitles_off").to_string()) }
                    }
                    if find {
                        MoreItem { id: "player-sub-find", to: Menu::FindSubtitles, onmenu, name: t("player.find").to_string(), detail: String::new() }
                    }
                }
            }
        }
    }
}

/// An entry that opens another menu in place of this one.
#[component]
fn MoreItem(
    id: String,
    to: Menu,
    name: String,
    detail: String,
    onmenu: EventHandler<Menu>,
) -> Element {
    rsx! {
        Focusable { id, group: "player-menu".to_string(), class: "lm-menu-item", label: if detail.is_empty() { name.clone() } else { format!("{name}, {detail}") },
            onactivate: move |_| onmenu.call(to),
            span { "{name}" }
            span { class: "lm-menu-detail", "{detail}" }
        }
    }
}

/// The text tracks that could go next to the first one.
fn second_choices(p: &Prepared, first: Option<u32>) -> Vec<MediaStream> {
    tracks_of(p, StreamKind::Subtitle)
        .into_iter()
        .filter(|s| s.is_text && Some(s.index) != first)
        .collect()
}

/// Picks a second set of subtitles, shown together with the first.
#[component]
fn SecondPanel(prepared: Prepared) -> Element {
    let ctl = use_context::<Ctl>();
    let now = ctl.second_now();
    let title = t("player.second");
    let pick = move |index: Option<u32>| {
        let mut p = ctl.second_pick;
        p.set(Some(index));
        let mut m = ctl.menu;
        m.set(None);
    };
    rsx! {
        div { class: "lm-player-menu lm-glass", role: "dialog", "aria-label": "{title}",
            h2 { "{title}" }
            Focusable { id: "player-second-off", group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio", current: now.is_none(),
                onactivate: move |_| pick(None),
                "{t(\"player.subtitles_off\")}"
            }
            for s in second_choices(&prepared, (ctl.subtitle)()) {
                Focusable { key: "{s.index}", id: format!("player-second-{}", s.index), group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio",
                    current: now == Some(s.index),
                    label: menu_name(&s, now == Some(s.index) && (ctl.second_loading)()).line(),
                    onactivate: move |_| pick(Some(s.index)),
                    TrackLines { named: menu_name(&s, now == Some(s.index) && (ctl.second_loading)()) }
                }
            }
        }
    }
}

/// Moves subtitles that come too early or too late. The panel stays open, so
/// the lines can be watched while pressing.
#[component]
fn SubtitleTiming() -> Element {
    let ctl = use_context::<Ctl>();
    let delay = (ctl.sub_delay)();
    let seconds = crate::i18n::decimal(delay.abs(), 0, 2);
    let now = if delay == 0.0 {
        t("player.sub_delay.none").to_string()
    } else if delay > 0.0 {
        t("player.sub_delay.later").replace("{n}", &seconds)
    } else {
        t("player.sub_delay.earlier").replace("{n}", &seconds)
    };
    let step = move |later: bool| {
        let mut d = ctl.sub_delay;
        let next = super::ctl::step_sub_delay(*d.peek(), later);
        d.set(next);
        ctl.poke();
    };
    rsx! {
        div { class: "lm-sub-timing", role: "group", "aria-label": "{t(\"player.sub_delay\")}",
            span { class: "lm-sub-timing-name", "{t(\"player.sub_delay\")}" }
            Focusable { id: "player-sub-earlier", group: "player-menu".to_string(), class: "lm-icon-button", label: t("player.sub_delay.less").to_string(),
                onactivate: move |_| step(false),
                IconView { icon: Icon::Minus }
            }
            span { class: "lm-sub-timing-now", role: "status", "{now}" }
            Focusable { id: "player-sub-later", group: "player-menu".to_string(), class: "lm-icon-button", label: t("player.sub_delay.more").to_string(),
                onactivate: move |_| step(true),
                IconView { icon: Icon::Plus }
            }
        }
    }
}

/// The sleep timer's choices.
#[component]
fn SleepPanel(live: bool, episode: bool) -> Element {
    let ctl = use_context::<Ctl>();
    let now = (ctl.viewing.sleep)();
    let pick = move |to: Sleep| {
        ctl.set_sleep(to);
        let mut m = ctl.menu;
        m.set(None);
    };
    let end = if episode {
        t("player.sleep.end_episode")
    } else {
        t("player.sleep.end_film")
    };
    rsx! {
        div { class: "lm-player-menu lm-glass", role: "dialog", "aria-label": "{t(\"player.sleep\")}",
            h2 { "{t(\"player.sleep\")}" }
            Focusable { id: "player-sleep-off", group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio", current: now == Sleep::Off,
                onactivate: move |_| pick(Sleep::Off),
                "{t(\"player.sleep.off\")}"
            }
            for m in SLEEP_MINUTES {
                Focusable { key: "{m}", id: format!("player-sleep-{m}"), group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio",
                    current: matches!(now, Sleep::At { minutes, .. } if minutes == m),
                    onactivate: move |_| pick(Sleep::minutes(m, crate::time::now_ms())),
                    {t("player.sleep.minutes").replace("{n}", &m.to_string())}
                }
            }
            if !live {
                Focusable { id: "player-sleep-end", group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio", current: now == Sleep::EndOfTitle,
                    onactivate: move |_| pick(Sleep::EndOfTitle),
                    "{end}"
                }
            }
        }
    }
}

/// After several episodes with nobody touching anything: go on or stop. The
/// place is saved either way, and nothing plays until someone answers.
#[component]
pub fn StillWatching(played: u32, onstay: EventHandler<()>, onstop: EventHandler<()>) -> Element {
    use_initial_focus("player-still-go");
    let text = t("player.still_text").replace("{n}", &played.to_string());
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass lm-player-problem", role: "alertdialog", "aria-label": "{t(\"player.still_title\")}",
                h2 { "{t(\"player.still_title\")}" }
                p { "{text}" }
                div { class: "lm-form-actions",
                    Button { id: "player-still-go", label: t("player.still_go").to_string(), primary: true, onactivate: move |_| onstay.call(()) }
                    Button { id: "player-still-stop", label: t("player.still_stop").to_string(), onactivate: move |_| onstop.call(()) }
                }
            }
        }
    }
}

#[component]
fn TrackItem(
    stream: MediaStream,
    kind: StreamKind,
    selected: bool,
    onpick: EventHandler<()>,
) -> Element {
    let ctl = use_context::<Ctl>();
    let index = stream.index;
    let loading = selected && kind == StreamKind::Subtitle && (ctl.subs_loading)();
    let named = menu_name(&stream, loading);
    rsx! {
        Focusable { id: format!("player-track-{index}"), group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio", current: selected,
            label: named.line(),
            onactivate: move |_| {
                if kind == StreamKind::Audio { ctl.set_audio(index) } else { ctl.set_subtitle(Some(index)) }
                onpick.call(());
            },
            TrackLines { named }
        }
    }
}

/// What a track is called in a menu, with the marks the menus word themselves.
fn menu_name(stream: &MediaStream, loading: bool) -> TrackName {
    let mut named = stream.track_name();
    for (is, key) in [
        (stream.is_forced, "player.track_forced"),
        (stream.is_external, "player.track_external"),
        (loading, "player.subtitles_loading_short"),
    ] {
        if is {
            named.detail.push(t(key).to_string());
        }
    }
    named
}

/// A track in a menu: the language, and the rest smaller under it.
#[component]
fn TrackLines(named: TrackName) -> Element {
    let detail = named.detail.join(" · ");
    rsx! {
        span { class: "lm-menu-track",
            span { class: "lm-menu-lang", "{named.name}" }
            if !detail.is_empty() { span { class: "lm-menu-detail", "{detail}" } }
        }
    }
}

/// How the file is reaching the screen, and why if it's being converted.
#[component]
fn InfoPanel(prepared: Prepared) -> Element {
    let ctl = use_context::<Ctl>();
    let report = super::stats::use_conversion();
    let mut keep = ctl.viewing.stats;
    rsx! {
        div { class: "lm-player-menu lm-player-info lm-glass", role: "dialog", "aria-label": "{t(\"player.info\")}",
            h2 { "{t(\"player.info\")}" }
            // At the top, where the panel opens: with a remote only the choices can
            // be reached, and opening at the bottom would hide the first rows.
            Focusable { id: "player-info-keep", group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemcheckbox", current: keep(),
                onactivate: move |_| { let on = *keep.peek(); keep.set(!on); },
                "{t(\"player.stats.keep\")}"
            }
            // A focusable anchor so the remote can reach and close the panel.
            InfoFacts { prepared: prepared.clone(), report: report.clone() }
            dl { super::stats::LiveStats { under: (prepared, report) } }
            Focusable { id: "player-info-close", group: "player-menu".to_string(), class: "lm-menu-item", label: t("player.back").to_string(),
                onactivate: move |_| { let mut m = ctl.menu; m.set(None); },
                "{t(\"player.back\")}"
            }
        }
    }
}

/// The facts on the failure card, which has no live numbers under them.
#[component]
fn ProblemFacts(prepared: Prepared) -> Element {
    let report = super::stats::use_conversion();
    rsx! {
        InfoFacts { prepared, report }
    }
}

/// How the video is reaching this device (delivery, container, streams,
/// bitrate) and why it isn't the original file, for the info panel and the
/// failure card.
#[component]
fn InfoFacts(prepared: Prepared, report: Option<lumara_core::playback::Conversion>) -> Element {
    let p = &prepared;
    let mut facts: Vec<(String, String)> = vec![(
        t("player.fact_delivery").to_string(),
        t(rung_key(p.plan.rung)).to_string(),
    )];
    facts.push((
        t("player.fact_container").to_string(),
        container_label(&p.source.container),
    ));
    // Some servers answer 0 for "not known".
    if let Some(b) = p.source.bitrate.filter(|b| *b >= 50_000) {
        facts.push((
            t("player.fact_bitrate").to_string(),
            super::stats::bitrate_label(b),
        ));
    }
    rsx! {
        dl {
            for (k, v) in facts {
                div { key: "{k}", class: "lm-info-row", dt { "{k}" } dd { "{v}" } }
            }
            super::stats::Tracks { prepared: prepared.clone(), report, brief: false }
        }
        if !p.plan.reasons.is_empty() {
            p { class: "lm-info-why", "{t(\"player.info_why\")}" }
            ReasonList { reasons: p.plan.reasons.clone() }
        }
    }
}

/// ffprobe names the MP4 family "mov,mp4,m4a..."; show what people call it.
fn container_label(c: &str) -> String {
    let first = c.split(',').next().unwrap_or(c).trim();
    match first {
        "mov" | "mp4" | "m4v" => "MP4".into(),
        "matroska" | "mkv" => "MKV".into(),
        "mpegts" | "ts" | "m2ts" => "MPEG-TS".into(),
        other => other.to_uppercase(),
    }
}

#[component]
fn ReasonList(reasons: Vec<Reason>) -> Element {
    rsx! {
        ul { class: "lm-reasons",
            for r in reasons { li { key: "{r.i18n_key()}", "{t(r.i18n_key())}" } }
        }
    }
}

/// "Skip intro" and friends. Takes focus when it appears, so OK skips.
#[component]
pub fn SkipButton(kind: SegmentKind, onskip: EventHandler<()>) -> Element {
    let focus = use_focus();
    use_hook(move || {
        let f = focus.clone();
        spawn(async move {
            crate::time::sleep(Duration::from_millis(32)).await;
            f.focus("player-skip");
        });
    });
    rsx! {
        div { class: "lm-skip",
            Button { id: "player-skip", label: t(skip_label(kind)).to_string(), primary: true, onactivate: move |_| onskip.call(()) }
        }
    }
}

/// What the player shows for music: the album cover over a blurred copy of
/// itself, with the track, artist and album underneath.
#[component]
pub fn NowPlaying(item: MediaItem) -> Element {
    let cover = item
        .primary
        .as_ref()
        .and_then(|img| crate::media::sized_url(img, 16.0));
    let artist = crate::media::artist_names(&item);
    let album = item.music.as_ref().and_then(|m| m.album.clone());
    rsx! {
        div { class: "lm-now-playing", "aria-hidden": "true",
            if let Some(src) = cover.clone() {
                div { class: "lm-now-playing-wash", style: "background-image: url('{src}');" }
                img { class: "lm-now-playing-cover", src: "{src}", alt: "" }
            }
            p { class: "lm-now-playing-title", "{item.title}" }
            if !artist.is_empty() { p { class: "lm-now-playing-artist", "{artist}" } }
            if let Some(a) = album { p { class: "lm-now-playing-album", "{a}" } }
        }
    }
}

/// The "Up next" card during the credits: the next episode, or the next
/// title in a play queue (Play all on a collection or playlist).
#[component]
pub fn UpNext(
    next: MediaItem,
    remaining: f64,
    onplay: EventHandler<()>,
    oncancel: EventHandler<()>,
) -> Element {
    let key = if next.kind == lumara_core::model::ItemKind::Episode {
        "player.next_in"
    } else {
        "player.next_title_in"
    };
    let label = t(key).replace("{s}", &format!("{:.0}", remaining.ceil()));
    let ep = next
        .episode
        .as_ref()
        .map(|e| match (e.season, e.episode) {
            (Some(s), Some(n)) => format!("S{s} · E{n} · {}", next.title),
            _ => next.title.clone(),
        })
        .unwrap_or_else(|| next.title.clone());
    // The episode's own still, or its series art when it has none; blurred
    // by the server when Spoiler Guard covers the next episode.
    let guarded = crate::media::spoiler_guarded(&next);
    let still = next
        .primary
        .as_ref()
        .or(next.thumb.as_ref())
        .or(next.backdrop.as_ref())
        .and_then(|img| {
            if guarded && img.item_id == next.id {
                crate::media::guarded_url(img)
            } else {
                crate::media::sized_url(img, 17.0)
            }
        });
    rsx! {
        div { class: "lm-upnext lm-glass", role: "status",
            if let Some(src) = still {
                div { class: "lm-upnext-still", img { src: "{src}", alt: "", loading: "lazy" } }
            }
            p { class: "lm-upnext-kicker", "{t(\"player.next_up\")}" }
            p { class: "lm-upnext-title", "{ep}" }
            p { class: "lm-upnext-time", "{label}" }
            div { class: "lm-form-actions",
                Button { id: "player-next", label: t("player.play_next").to_string(), primary: true, onactivate: move |_| onplay.call(()) }
                Button { id: "player-next-cancel", label: t("player.cancel").to_string(), onactivate: move |_| oncancel.call(()) }
            }
        }
    }
}

/// The pause screen: shown after a few seconds paused and untouched, in place
/// of the controls. Any key, click or mouse move brings the controls back.
#[component]
pub fn PauseScreen(prepared: Prepared, remaining: f64) -> Element {
    let item = prepared.item.clone();
    let (_, _, logo) = hero_images(&item);
    let (title, subtitle) = titles(&item);
    // Films' second line is just the year, already in the details line.
    let subtitle = subtitle.filter(|_| item.kind == ItemKind::Episode);
    let meta = crate::screens::home::meta_line(&item);
    // When it would end if playback resumed now, in the clock's format.
    let ends = crate::time::clock_in(remaining.round() as i64)
        .map(|clock| t("player.ends_at").replace("{t}", &clock));
    let mut how = vec![t(rung_key(prepared.plan.rung)).to_string()];
    how.extend(crate::screens::details::format_badges(
        &prepared.source.streams,
    ));
    rsx! {
        div { class: "lm-pause-screen", role: "status", "aria-live": "polite",
            div { class: "lm-pause-body",
                p { class: "lm-pause-kicker", "{t(\"player.paused_kicker\")}" }
                crate::media::TitleLogo { src: logo, class: "lm-pause-logo", title: title.clone(),
                    h1 { class: "lm-pause-title", "{title}" }
                }
                if let Some(s) = subtitle { p { class: "lm-pause-sub", "{s}" } }
                if !meta.is_empty() { p { class: "lm-meta", "{meta}" } }
                // Spoiler Guard keeps an unwatched episode's summary hidden here too.
                if let Some(o) = item.overview.clone().filter(|_| !crate::media::spoiler_guarded(&item)) {
                    p { class: "lm-pause-overview lm-clamp-4", "{o}" }
                }
                div { class: "lm-pause-facts",
                    if let Some(e) = ends { span { class: "lm-pause-ends", "{e}" } }
                    span { class: "lm-pause-how", "{how.join(\" \u{00b7} \")}" }
                }
            }
        }
    }
}

/// The title's own artwork while it's being opened: a TV needs a few seconds
/// before the first picture, and a black screen says nothing about what's
/// coming. Its name is in the controls already. Decoration only, so screen
/// readers skip it (the cover is hidden).
#[component]
pub fn OpeningArt(item: MediaItem) -> Element {
    let mut seen = use_signal(|| false);
    // Not the episode's own still: that can give the story away.
    let back = item
        .backdrop
        .as_ref()
        .and_then(crate::media::full_width_url)
        .filter(|_| item.kind != ItemKind::Track);
    let Some(back) = back else {
        return rsx! {};
    };
    rsx! {
        div { class: "lm-opening-art", "data-seen": "{seen}",
            img { class: "lm-opening-back", src: "{back}", alt: "", decoding: "async", draggable: "false",
                onload: move |_| seen.set(true),
            }
        }
    }
}

/// The page's own picture and name with the lights down, while the film opens:
/// the screen never goes black in between. Decoration, like
/// [`OpeningArt`], which stands in when the page wasn't on screen.
///
/// The name is drawn exactly where the controls have theirs, which stays hidden
/// as long as this one shows (`data-named` in the stylesheet): there's never a
/// second one, and nothing moves when the controls take over.
#[component]
pub fn LightsDown(lit: crate::scene::Lit) -> Element {
    use crate::scene::Name;
    // The movement itself is on top of this (`lumara_platform::scene::lights`),
    // where it could start before the player was built. Here it's over already.
    use_effect(lumara_platform::scene::lights_ready);
    rsx! {
        div { class: "lm-opening-art lm-lights", "data-seen": "true",
            // `sync`: it's in memory already, and may not miss the first frame.
            img { class: "lm-opening-back", style: "{lit.place}", src: "{lit.picture}", alt: "", decoding: "sync", draggable: "false" }
            match lit.name {
                Some((Name::Logo(src), place)) => rsx! {
                    img { class: "lm-lights-name", style: "{place}", src: "{src}", alt: "", decoding: "sync", draggable: "false" }
                },
                Some((Name::Text(text), place)) => rsx! {
                    div { class: "lm-lights-name lm-lights-words", style: "{place}", "{text}" }
                },
                None => rsx! {},
            }
        }
    }
}

/// Centre status: spinner while buffering, or a short message.
#[component]
pub fn Status(text: String, busy: bool) -> Element {
    rsx! {
        div { class: "lm-player-status", role: "status",
            if busy { span { class: "lm-spinner", "aria-hidden": "true" } }
            if !text.is_empty() { p { "{text}" } }
        }
    }
}

/// A playback error with a way out.
#[component]
pub fn Problem(message: String, onback: EventHandler<()>) -> Element {
    use_initial_focus("player-problem-back");
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass", role: "alert",
                p { "{message}" }
                div { class: "lm-form-actions",
                    Button { id: "player-problem-back", label: t("player.back").to_string(), primary: true, onactivate: move |_| onback.call(()) }
                }
            }
        }
    }
}

/// The server went away in the middle of a film. It carries on by itself when
/// the server is back, so there's little to do but wait or leave.
#[component]
pub fn ServerLost(onback: EventHandler<()>) -> Element {
    use_initial_focus("player-problem-retry");
    let health = crate::fault::use_health();
    let online = *health.online.read();
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass lm-player-problem", role: "alert",
                h2 { "{crate::fault::screens::lost_title(online)}" }
                p { "{t(\"player.lost_body\")}" }
                if online {
                    p { class: "lm-hint", "aria-live": "off", "{crate::fault::screens::retry_line(*health.retry_in.read())}" }
                }
                div { class: "lm-form-actions",
                    Button { id: "player-problem-retry", label: t("fault.try_now").to_string(), primary: true,
                        onactivate: move |_| health.try_now() }
                    Button { id: "player-problem-back", label: t("player.back").to_string(), onactivate: move |_| onback.call(()) }
                }
            }
        }
    }
}

/// The connection can't keep up: how fast it is, what the video needs, and a
/// lower quality to press. Never lowered without asking.
#[component]
pub fn TooSlow(
    line: SlowLine,
    /// "Never convert video" is on, and a lower quality is a conversion.
    never_convert: bool,
    onlower: EventHandler<u64>,
    onwait: EventHandler<()>,
    onback: EventHandler<()>,
) -> Element {
    let lower = line.lower.filter(|_| !never_convert);
    use_initial_focus(if lower.is_some() {
        "player-slow-lower"
    } else {
        "player-slow-wait"
    });
    // The number and its unit stay on one line.
    let rate = |bits| super::stats::bitrate_label(bits).replace(' ', "\u{a0}");
    let facts = match line.needed {
        Some(n) => t("player.slow_facts").replace("{needed}", &rate(n)),
        None => t("player.slow_measured").to_string(),
    }
    .replace("{measured}", &rate(line.measured));
    let more = match lower {
        Some(l) => t("player.slow_offer").replace("{rate}", &rate(l)),
        None if never_convert => t("player.slow_never").to_string(),
        None => t("player.slow_lowest").to_string(),
    };
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass lm-player-problem lm-player-slow", role: "alert",
                h2 { "{t(\"player.slow\")}" }
                p { "{facts}" }
                p { class: "lm-hint", "{more}" }
                div { class: "lm-form-actions",
                    if let Some(l) = lower {
                        Button { id: "player-slow-lower", label: t("player.slow_lower").to_string(), primary: true,
                            onactivate: move |_| onlower.call(l) }
                    }
                    Button { id: "player-slow-wait", label: t("player.slow_wait").to_string(), primary: lower.is_none(),
                        onactivate: move |_| onwait.call(()) }
                    Button { id: "player-problem-back", label: t("player.back").to_string(), onactivate: move |_| onback.call(()) }
                }
            }
        }
    }
}

/// The video stopped with an error after it was ready to play: why, the
/// technical detail, a converted stream when that could help, the stream
/// facts on request, and Back.
#[component]
pub fn Unplayable(
    prepared: Prepared,
    detail: String,
    can_convert: bool,
    onconvert: EventHandler<()>,
    onback: EventHandler<()>,
) -> Element {
    use_initial_focus(if can_convert {
        "player-problem-convert"
    } else {
        "player-problem-back"
    });
    let mut info = use_signal(|| false);
    let reason = t(super::session::problem_key(&detail));
    let detail_line = t("player.problem_detail").replace("{detail}", &detail);
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass lm-player-problem", role: "alert",
                h2 { "{t(\"player.error\")}" }
                p { "{reason}" }
                p { class: "lm-hint", "{detail_line}" }
                if info() { div { class: "lm-player-problem-info", ProblemFacts { prepared: prepared.clone() } } }
                div { class: "lm-form-actions",
                    if can_convert {
                        Button { id: "player-problem-convert", label: t("player.problem_convert").to_string(), primary: true,
                            onactivate: move |_| onconvert.call(()) }
                    }
                    Button { id: "player-problem-info",
                        label: if info() { t("player.problem_hide_info").to_string() } else { t("player.info").to_string() },
                        onactivate: move |_| { let now = !*info.peek(); info.set(now); } }
                    Button { id: "player-problem-back", label: t("player.back").to_string(), primary: !can_convert,
                        onactivate: move |_| onback.call(()) }
                }
            }
        }
    }
}

/// While preparing: a spinner, then after a few seconds a line saying the
/// server is slow (no spinner forever with nothing said).
#[component]
pub fn Preparing() -> Element {
    let mut slow = use_signal(|| false);
    use_future(move || async move {
        crate::time::sleep(crate::fault::screens::SLOW_AFTER).await;
        slow.set(true);
    });
    rsx! {
        Status { text: if slow() { t("fault.slow").to_string() } else { t("player.loading").to_string() }, busy: true }
    }
}

/// "Never convert video" stopped playback: say so and say why.
#[component]
pub fn Refused(reasons: Vec<Reason>, onback: EventHandler<()>) -> Element {
    use_initial_focus("player-problem-back");
    rsx! {
        div { class: "lm-player-status",
            div { class: "lm-form lm-glass", role: "alert",
                p { "{t(\"player.refused\")}" }
                if !reasons.is_empty() {
                    p { class: "lm-info-why", "{t(\"player.refused_why\")}" }
                    ReasonList { reasons }
                }
                div { class: "lm-form-actions",
                    Button { id: "player-problem-back", label: t("player.back").to_string(), primary: true, onactivate: move |_| onback.call(()) }
                }
            }
        }
    }
}
