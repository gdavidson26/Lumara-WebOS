//! Keyboard shortcuts: the actions, their saved bindings, and matching a key
//! press to an action.
//!
//! Bindings live in the settings schema (`shortcuts.*`, section Keyboard
//! shortcuts, computers only), so they're changed in Settings like anything
//! else and follow the same scopes. The binding format and its rules are in
//! `lumara_core::settings::keys`.

use dioxus::prelude::*;
use lumara_core::settings::keys;

use crate::focus::keys::RemoteKey;
use crate::state::AppState;

/// Something a shortcut can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Open search.
    Search,
    /// Go home.
    Home,
    /// Show the shortcut list.
    Help,
    /// Play or pause.
    PlayPause,
    /// Jump back by the seek step.
    JumpBack,
    /// Jump forward by the seek step.
    JumpForward,
    /// Toggle full screen.
    Fullscreen,
    /// Toggle mute.
    Mute,
    /// Turn the volume up a step.
    VolumeUp,
    /// Turn the volume down a step.
    VolumeDown,
    /// Step through subtitle tracks, then off.
    Subtitles,
    /// Step through audio tracks.
    Audio,
    /// Toggle the playback info panel.
    Info,
    /// Skip the current intro, recap or credits.
    Skip,
    /// Play the next episode now.
    Next,
    /// Play faster.
    SpeedUp,
    /// Play slower.
    SpeedDown,
    /// Normal speed.
    SpeedReset,
    /// Switch between fitting the picture and filling the screen.
    Fit,
    /// Save a bookmark at the current moment (needs the Companion plugin).
    Bookmark,
    /// Picture-in-picture on or off (browsers that have it).
    Pip,
    /// Pause and go back one frame.
    FrameBack,
    /// Pause and go forward one frame.
    FrameForward,
}

impl Action {
    /// Actions that work on every screen.
    pub const GLOBAL: [Action; 3] = [Action::Search, Action::Home, Action::Help];

    /// Actions that work while watching.
    pub const PLAYER: [Action; 20] = [
        Action::PlayPause,
        Action::JumpBack,
        Action::JumpForward,
        Action::Fullscreen,
        Action::Mute,
        Action::VolumeUp,
        Action::VolumeDown,
        Action::Subtitles,
        Action::Audio,
        Action::Info,
        Action::Skip,
        Action::Next,
        Action::SpeedUp,
        Action::SpeedDown,
        Action::SpeedReset,
        Action::Fit,
        Action::Bookmark,
        Action::Pip,
        Action::FrameBack,
        Action::FrameForward,
    ];

    /// The setting that holds this action's binding.
    pub const fn setting_id(self) -> &'static str {
        match self {
            Action::Search => "shortcuts.search",
            Action::Home => "shortcuts.home",
            Action::Help => "shortcuts.help",
            Action::PlayPause => "shortcuts.play_pause",
            Action::JumpBack => "shortcuts.jump_back",
            Action::JumpForward => "shortcuts.jump_forward",
            Action::Fullscreen => "shortcuts.fullscreen",
            Action::Mute => "shortcuts.mute",
            Action::VolumeUp => "shortcuts.volume_up",
            Action::VolumeDown => "shortcuts.volume_down",
            Action::Subtitles => "shortcuts.subtitles",
            Action::Audio => "shortcuts.audio",
            Action::Info => "shortcuts.info",
            Action::Skip => "shortcuts.skip",
            Action::Next => "shortcuts.next",
            Action::SpeedUp => "shortcuts.speed_up",
            Action::SpeedDown => "shortcuts.speed_down",
            Action::SpeedReset => "shortcuts.speed_reset",
            Action::Fit => "shortcuts.fit",
            Action::Bookmark => "shortcuts.bookmark",
            Action::Pip => "shortcuts.pip",
            Action::FrameBack => "shortcuts.frame_back",
            Action::FrameForward => "shortcuts.frame_forward",
        }
    }

    /// i18n key of the action's name (shared with its settings row).
    pub fn label_key(self) -> String {
        format!("settings.{}", self.setting_id())
    }
}

/// The binding for a key press, if it can be one.
pub fn press(evt: &KeyboardEvent) -> Option<String> {
    let m = evt.modifiers();
    keys::from_press(
        &evt.key().to_string(),
        m.ctrl(),
        m.alt(),
        m.meta(),
        m.shift(),
    )
}

/// An action's current binding ("" when unassigned).
pub fn binding(state: &AppState, action: Action) -> String {
    state
        .resolve(action.setting_id())
        .and_then(|r| r.value.as_key().map(str::to_string))
        .unwrap_or_default()
}

/// A button's tooltip: its label plus the key that does the same, when one is
/// set and the device has a keyboard ("Subtitles (C)"). TVs and phones get
/// the label alone.
pub fn tooltip(state: &AppState, label: &str, action: Option<Action>) -> String {
    let key = action
        .filter(|_| state.form() == crate::form::FormFactor::Desktop)
        .map(|a| binding(state, a))
        .filter(|b| !b.is_empty());
    match key {
        Some(b) => format!("{label} ({})", keys::display(&b)),
        None => label.to_string(),
    }
}

/// Which of `actions` (if any) the binding `pressed` triggers.
pub fn find(state: &AppState, pressed: &str, actions: &[Action]) -> Option<Action> {
    actions.iter().copied().find(|a| {
        let b = binding(state, *a);
        !b.is_empty() && b == pressed
    })
}

/// What a color button on a TV remote does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorAction {
    /// The same as a keyboard shortcut.
    Do(Action),
    /// Steps the sleep timer on.
    SleepTimer,
}

impl ColorAction {
    /// Reads an option id of the `tv.key_*` settings.
    fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "audio" => Self::Do(Action::Audio),
            "subtitles" => Self::Do(Action::Subtitles),
            "info" => Self::Do(Action::Info),
            "bookmark" => Self::Do(Action::Bookmark),
            "search" => Self::Do(Action::Search),
            "home" => Self::Do(Action::Home),
            "sleep" => Self::SleepTimer,
            _ => return None,
        })
    }
}

/// What `key` is set to do, when it's a color button that does something.
pub fn color_key(state: &AppState, key: RemoteKey) -> Option<ColorAction> {
    let id = match key {
        RemoteKey::Red => "tv.key_red",
        RemoteKey::Green => "tv.key_green",
        RemoteKey::Yellow => "tv.key_yellow",
        RemoteKey::Blue => "tv.key_blue",
        _ => return None,
    };
    ColorAction::from_id(&state.choice(id, "none"))
}

/// Every shortcut action, for checking a new binding against the others.
pub fn all() -> impl Iterator<Item = Action> {
    Action::GLOBAL.into_iter().chain(Action::PLAYER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_button_choice_does_something() {
        let def = lumara_core::settings::find("tv.key_red").expect("setting exists");
        let lumara_core::settings::SettingKind::Choice(options) = def.kind else {
            panic!("not a choice")
        };
        for o in options {
            assert_eq!(
                ColorAction::from_id(o.id).is_none(),
                o.id == "none",
                "{}",
                o.id
            );
        }
    }

    #[test]
    fn every_action_has_a_valid_unique_default() {
        let mut seen = Vec::new();
        for a in all() {
            let def = lumara_core::settings::find(a.setting_id()).expect("setting exists");
            let lumara_core::settings::DefaultValue::Key(k) = def.default else {
                panic!("{} is not a key setting", a.setting_id())
            };
            assert!(keys::is_valid(k), "{k}");
            assert!(!seen.contains(&k), "default {k} used twice");
            seen.push(k);
        }
    }
}
