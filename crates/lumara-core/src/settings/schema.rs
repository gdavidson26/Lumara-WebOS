//! Types that describe a setting: what it is, what values it accepts, where it
//! appears, and which scopes may override it.

use serde::{Deserialize, Serialize};

use crate::Platform;

/// The Settings menu sections, in on-screen order.
///
/// Per-OS sections (e.g. "LG webOS") are added in the phase that builds that
/// platform. A section with no visible settings on a device is hidden there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Section {
    /// Theme, accent colour, glass, text size, motion.
    Appearance,
    /// Home screen rows, card style and hero.
    Home,
    /// Streaming quality, conversion rules, sound language and skipping.
    Playback,
    /// Subtitle language, when they show, and how they look.
    Subtitles,
    /// What only a TV has: its own player, the remote's color buttons.
    Tv,
    /// Remote / D-pad navigation behaviour.
    Navigation,
    /// Keyboard shortcut bindings (computers only).
    Shortcuts,
    /// Requests, discovery and the calendar (shown when the server's
    /// Companion plugin offers them).
    Requests,
    /// In-app notifications: which events show a toast and go in the list.
    Notifications,
    /// The on-device taste engine: whether it learns, how long it remembers,
    /// and (below the settings) what it has learned and erasing it.
    Privacy,
    /// Accessibility options that go beyond appearance.
    Accessibility,
    /// Version numbers (app, Companion plugin, server), update checks and
    /// licence; always listed.
    About,
}

impl Section {
    /// Every section in display order.
    pub const ALL: [Section; 12] = [
        Section::Appearance,
        Section::Home,
        Section::Playback,
        Section::Subtitles,
        Section::Tv,
        Section::Navigation,
        Section::Shortcuts,
        Section::Requests,
        Section::Notifications,
        Section::Privacy,
        Section::Accessibility,
        Section::About,
    ];

    /// Stable id used in routes (`/settings/appearance`) and i18n keys.
    pub const fn id(self) -> &'static str {
        match self {
            Section::Appearance => "appearance",
            Section::Home => "home",
            Section::Playback => "playback",
            Section::Subtitles => "subtitles",
            Section::Tv => "tv",
            Section::Navigation => "navigation",
            Section::Shortcuts => "shortcuts",
            Section::Requests => "requests",
            Section::Notifications => "notifications",
            Section::Privacy => "privacy",
            Section::Accessibility => "accessibility",
            Section::About => "about",
        }
    }

    /// Looks a section up by its [`Section::id`].
    pub fn from_id(id: &str) -> Option<Section> {
        Section::ALL.iter().copied().find(|s| s.id() == id)
    }
}

/// One option of a [`SettingKind::Choice`] setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceOption {
    /// Stored value. Never shown to users and never changed once released,
    /// because saved settings refer to it.
    pub id: &'static str,
    /// i18n key for the label shown in the UI.
    pub label_key: &'static str,
}

/// What kind of control a setting needs, and the values it accepts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingKind {
    /// On/off switch.
    Toggle,
    /// Pick exactly one of a fixed set of options.
    Choice(&'static [ChoiceOption]),
    /// Whole number in `min..=max`, adjusted in `step` increments (left/right on a remote).
    Range {
        /// Smallest allowed value.
        min: i64,
        /// Largest allowed value.
        max: i64,
        /// Increment per left/right press.
        step: i64,
        /// i18n key for the unit suffix (e.g. "%"), if any.
        unit_key: Option<&'static str>,
    },
    /// An sRGB colour stored as `#rrggbb`, chosen from curated swatches
    /// (free colour entry is awkward with a remote, so swatches come first).
    Color(&'static [&'static str]),
    /// An ordered list of ids drawn from `allowed` (e.g. home row order).
    /// Duplicates are rejected; any subset in any order is valid.
    OrderedList(&'static [&'static str]),
    /// A keyboard shortcut binding (see [`super::keys`]); empty = unassigned.
    Key,
}

/// A compile-time default. Converted to a [`SettingValue`] when resolved.
///
/// This exists because `const` definitions can't own heap data like `String`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefaultValue {
    /// Default for [`SettingKind::Toggle`].
    Bool(bool),
    /// Default for [`SettingKind::Range`].
    Int(i64),
    /// Default option id for [`SettingKind::Choice`].
    Choice(&'static str),
    /// Default `#rrggbb` for [`SettingKind::Color`].
    Color(&'static str),
    /// Default binding for [`SettingKind::Key`] (may be empty).
    Key(&'static str),
    /// Default order for [`SettingKind::OrderedList`].
    List(&'static [&'static str]),
}

impl DefaultValue {
    /// Converts the compile-time default into an owned runtime value.
    pub fn to_value(self) -> SettingValue {
        match self {
            DefaultValue::Bool(b) => SettingValue::Bool(b),
            DefaultValue::Int(i) => SettingValue::Int(i),
            DefaultValue::Choice(c) => SettingValue::Choice(c.to_string()),
            DefaultValue::Color(c) => SettingValue::Color(c.to_string()),
            DefaultValue::List(l) => SettingValue::List(l.iter().map(|s| s.to_string()).collect()),
            DefaultValue::Key(k) => SettingValue::Key(k.to_string()),
        }
    }
}

/// A runtime setting value, as stored and as returned by resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "kebab-case")]
pub enum SettingValue {
    /// Toggle value.
    Bool(bool),
    /// Range value.
    Int(i64),
    /// Choice option id.
    Choice(String),
    /// `#rrggbb` colour.
    Color(String),
    /// Ordered list of ids.
    List(Vec<String>),
    /// Keyboard shortcut binding ("" = unassigned).
    Key(String),
}

impl SettingValue {
    /// The boolean, if this is a toggle value.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            SettingValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The integer, if this is a range value.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            SettingValue::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// The option id or colour string, if this is a choice or colour value.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SettingValue::Choice(s) | SettingValue::Color(s) => Some(s),
            _ => None,
        }
    }

    /// The binding, if this is a keyboard shortcut value.
    pub fn as_key(&self) -> Option<&str> {
        match self {
            SettingValue::Key(k) => Some(k),
            _ => None,
        }
    }

    /// The list, if this is an ordered-list value.
    pub fn as_list(&self) -> Option<&[String]> {
        match self {
            SettingValue::List(l) => Some(l),
            _ => None,
        }
    }
}

/// Which platforms show a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformFilter {
    /// Every platform.
    All,
    /// Remote-driven "10-foot" platforms only (see [`Platform::is_tv`]).
    TvOnly,
    /// Touch platforms only (phones and tablets).
    TouchOnly,
    /// Exactly these platforms.
    Only(&'static [Platform]),
}

impl PlatformFilter {
    /// Whether a setting with this filter is shown on `platform`.
    pub fn includes(self, platform: Platform) -> bool {
        match self {
            PlatformFilter::All => true,
            PlatformFilter::TvOnly => platform.is_tv(),
            PlatformFilter::TouchOnly => matches!(platform, Platform::AndroidMobile),
            PlatformFilter::Only(list) => list.contains(&platform),
        }
    }
}

/// A device capability a setting depends on. Detected at runtime by
/// `lumara-platform` (and, for playback, by the capability probe in Phase 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    /// The web engine supports CSS `backdrop-filter` (live glass, tier A).
    BackdropFilter,
    /// A pointer-style remote is present (LG Magic Remote).
    PointerRemote,
    /// The remote has red/green/yellow/blue keys.
    ColorKeys,
    /// The server's Companion plugin offers requests, discovery or the
    /// calendar (added at runtime once the plugin answers).
    ServerRequests,
    /// The server requests next seasons or films automatically, so each
    /// person can opt out (added at runtime).
    ServerAutoRequest,
    /// The server's Companion plugin keeps settings, so they can follow the
    /// person to their other devices (added at runtime).
    ServerSettingsSync,
    /// The signed-in person is a server admin (added at runtime), for
    /// settings that only matter to admins.
    ServerAdmin,
    /// This copy of Lumara can ask whether a newer version is out. One from
    /// an app store can't: the store updates it.
    UpdateChecks,
}

/// The set of capabilities a device has. Built once at start-up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapabilitySet(Vec<Capability>);

impl CapabilitySet {
    /// An empty set (no optional capabilities).
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a set from a list of capabilities.
    pub fn from_slice(caps: &[Capability]) -> Self {
        let mut set = Self::new();
        for c in caps {
            set.insert(*c);
        }
        set
    }

    /// Adds a capability (no-op if already present).
    pub fn insert(&mut self, cap: Capability) {
        if !self.0.contains(&cap) {
            self.0.push(cap);
        }
    }

    /// Removes a capability (no-op if absent). Used for capabilities that
    /// depend on the signed-in server, which change at runtime.
    pub fn remove(&mut self, cap: Capability) {
        self.0.retain(|c| *c != cap);
    }

    /// Whether the device has `cap`.
    pub fn has(&self, cap: Capability) -> bool {
        self.0.contains(&cap)
    }
}

/// The kinds of scope a value can be set at, from broadest to most specific.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScopeKind {
    /// This device, for everyone.
    Global,
    /// One media server.
    Server,
    /// One Lumara profile on this device.
    Profile,
    /// One library (e.g. "Anime").
    Library,
    /// One series (e.g. audio language for a specific show).
    Series,
}

/// Which [`ScopeKind`]s are allowed to override a setting.
///
/// For example, the accent colour makes sense per profile but not per series,
/// while subtitle language makes sense right down to a single series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeMask(u8);

impl ScopeMask {
    /// Only the device-wide value.
    pub const GLOBAL: ScopeMask = ScopeMask(1);
    /// Device-wide or per profile (typical for appearance).
    pub const GLOBAL_PROFILE: ScopeMask = ScopeMask(1 | 4);
    /// Device-wide, per server or per profile (typical for home layout).
    pub const GLOBAL_SERVER_PROFILE: ScopeMask = ScopeMask(1 | 2 | 4);
    /// Every scope (typical for playback language preferences).
    pub const ALL: ScopeMask = ScopeMask(1 | 2 | 4 | 8 | 16);

    const fn bit(kind: ScopeKind) -> u8 {
        match kind {
            ScopeKind::Global => 1,
            ScopeKind::Server => 2,
            ScopeKind::Profile => 4,
            ScopeKind::Library => 8,
            ScopeKind::Series => 16,
        }
    }

    /// Whether values may be set at `kind`.
    pub const fn allows(self, kind: ScopeKind) -> bool {
        self.0 & Self::bit(kind) != 0
    }
}

/// The full description of one setting.
#[derive(Debug, Clone, Copy)]
pub struct SettingDef {
    /// Stable dotted id, e.g. `appearance.accent`. Saved values refer to it,
    /// so it must never change after release (add a migration instead).
    pub id: &'static str,
    /// Menu section the setting belongs to.
    pub section: Section,
    /// Control type and accepted values.
    pub kind: SettingKind,
    /// Default used when no platform override applies.
    pub default: DefaultValue,
    /// Per-platform defaults, checked before [`SettingDef::default`].
    pub platform_defaults: &'static [(Platform, DefaultValue)],
    /// Where the setting is shown.
    pub platforms: PlatformFilter,
    /// Capability required for the setting to be shown, if any.
    pub requires: Option<Capability>,
    /// Scopes allowed to override the device-wide value.
    pub scopes: ScopeMask,
    /// i18n key of the label.
    pub label_key: &'static str,
    /// i18n key of the one-sentence help text ("what happens if I change this?").
    pub help_key: &'static str,
}

impl SettingDef {
    /// The default for `platform`: its override if present, else the base default.
    pub fn default_for(&self, platform: Platform) -> DefaultValue {
        self.platform_defaults
            .iter()
            .find(|(p, _)| *p == platform)
            .map(|(_, v)| *v)
            .unwrap_or(self.default)
    }

    /// Whether the setting appears on `platform` with these capabilities.
    pub fn is_visible(&self, platform: Platform, caps: &CapabilitySet) -> bool {
        self.platforms.includes(platform) && self.requires.is_none_or(|c| caps.has(c))
    }

    /// Checks that `value` is acceptable for this setting.
    pub fn validate(&self, value: &SettingValue) -> bool {
        match (self.kind, value) {
            (SettingKind::Toggle, SettingValue::Bool(_)) => true,
            (SettingKind::Choice(opts), SettingValue::Choice(c)) => opts.iter().any(|o| o.id == c),
            (SettingKind::Range { min, max, step, .. }, SettingValue::Int(i)) => {
                *i >= min && *i <= max && step > 0 && (*i - min) % step == 0
            }
            (SettingKind::Color(_), SettingValue::Color(c)) => is_hex_color(c),
            (SettingKind::Key, SettingValue::Key(k)) => super::keys::is_valid(k),
            (SettingKind::OrderedList(allowed), SettingValue::List(items)) => {
                let mut seen: Vec<&str> = Vec::with_capacity(items.len());
                items.iter().all(|it| {
                    let ok = allowed.contains(&it.as_str()) && !seen.contains(&it.as_str());
                    seen.push(it);
                    ok
                })
            }
            _ => false,
        }
    }
}

/// `true` for strings of the form `#rrggbb` (hex digits, either case).
pub fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}
