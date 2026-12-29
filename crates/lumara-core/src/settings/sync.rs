//! # Settings sync through the Companion plugin
//!
//! With the Lumara Companion plugin on the server, a person's settings follow
//! them from device to device, and the server's admin can choose defaults for
//! everyone. The plugin stores two plain JSON objects (`GET /Lumara/Settings`
//! answers `{ "defaults": {...}, "user": {...} }`):
//!
//! - **defaults**: written by admins (`PUT /Lumara/Defaults`),
//! - **user**: this person's own choices (`PUT /Lumara/Settings`).
//!
//! Both map a setting id to a *plain* JSON value (`true`, `3`, `"dark"`,
//! `["continue", "next_up"]`), typed by the setting's kind in the registry, so
//! an admin can also write them by hand in the plugin's dashboard page.
//!
//! Resolution for a synced setting: the person's value, then the admin's
//! default, then this device's own value, then the platform default. With
//! the person's sync switched off ([`SyncLayers::defaults_only`]), the
//! admin's defaults still apply, but under this device's own choices. Values
//! that don't validate (a typo, an option a newer app removed) are skipped,
//! so a bad document can never break the UI. Ids this app doesn't know are
//! kept when the document is written back, so an older app never deletes
//! what a newer one saved.
//!
//! Some settings describe the *device*, not the person (how much motion this
//! TV can draw, the bitrate this connection can carry, the speaker's volume),
//! and the taste engine's switches stay on the device like its data does
//! (CLAUDE.md §10). Those are in [`DEVICE_ONLY`] and never sync.

use serde_json::{Map, Value};

use super::registry;
use super::schema::{SettingDef, SettingKind, SettingValue};
use super::store::{Resolved, Scope, Source};

/// Settings that belong to this device and never leave it.
pub const DEVICE_ONLY: &[&str] = &[
    // Picked from what this device can draw smoothly.
    "appearance.glass_tier",
    "appearance.motion",
    // Depend on this device's connection and screen.
    "appearance.image_quality",
    "playback.max_bitrate",
    "playback.hdr_on_sdr",
    // Depend on what's plugged into this device.
    "playback.audio_channels",
    "playback.volume",
    "playback.start_fullscreen",
    // The taste engine is on-device only, and so are its switches.
    "privacy.taste",
    "privacy.taste_paused",
    "privacy.taste_keep",
    // Kept on the server already, through the plugin's request preferences.
    "requests.auto_request",
    // Whether this device is shared.
    "home.ask_profile",
    // How this TV behaves when someone switches back to it.
    "playback.continue_on_return",
    // What this TV, its remote and its soundbar are like.
    "playback.subtitle_hdr_brightness",
    "playback.subtitle_hdr_color",
    "playback.subtitle_hdr_background",
    "playback.prefer_direct_audio",
    "tv.screen_edge",
    "tv.key_repeat",
    "tv.dts",
    "tv.converted_player",
    "tv.converted_format",
    "tv.pointer_rows",
    "tv.screensaver",
    "tv.key_red",
    "tv.key_green",
    "tv.key_yellow",
    "tv.key_blue",
    // The switch for sync itself.
    "privacy.sync_settings",
    // Whether this device asks for updates (CLAUDE.md §10a).
    "about.check_updates",
];

/// Whether `id` is shared through the server (everything not in [`DEVICE_ONLY`]).
pub fn syncs(id: &str) -> bool {
    !DEVICE_ONLY.contains(&id)
}

/// A value as the plain JSON the plugin stores.
pub fn to_plain(value: &SettingValue) -> Value {
    match value {
        SettingValue::Bool(b) => Value::Bool(*b),
        SettingValue::Int(i) => Value::from(*i),
        SettingValue::Choice(s) | SettingValue::Color(s) | SettingValue::Key(s) => {
            Value::String(s.clone())
        }
        SettingValue::List(l) => Value::Array(l.iter().cloned().map(Value::String).collect()),
    }
}

/// Reads a plain JSON value for `def`. `None` if it has the wrong shape or
/// doesn't validate (out of range, unknown option, bad colour...).
pub fn from_plain(def: &SettingDef, value: &Value) -> Option<SettingValue> {
    let v = match (def.kind, value) {
        (SettingKind::Toggle, Value::Bool(b)) => SettingValue::Bool(*b),
        (SettingKind::Range { .. }, Value::Number(n)) => SettingValue::Int(n.as_i64()?),
        (SettingKind::Choice(_), Value::String(s)) => SettingValue::Choice(s.clone()),
        (SettingKind::Color(_), Value::String(s)) => SettingValue::Color(s.clone()),
        (SettingKind::Key, Value::String(s)) => SettingValue::Key(s.clone()),
        (SettingKind::OrderedList(_), Value::Array(items)) => SettingValue::List(
            items
                .iter()
                .map(|i| i.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?,
        ),
        _ => return None,
    };
    def.validate(&v).then_some(v)
}

/// One settings document (the person's, or the admin's defaults).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncDoc(Map<String, Value>);

impl SyncDoc {
    /// Parses a document. Anything but a JSON object gives an empty one.
    pub fn parse(text: &str) -> Self {
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(m)) => Self(m),
            _ => Self::default(),
        }
    }

    fn from_value(value: Option<Value>) -> Self {
        match value {
            Some(Value::Object(m)) => Self(m),
            _ => Self::default(),
        }
    }

    /// The valid value for a synced `id`, if the document has one.
    pub fn get(&self, id: &str) -> Option<SettingValue> {
        if !syncs(id) {
            return None;
        }
        let def = registry::find(id)?;
        from_plain(def, self.0.get(id)?)
    }

    /// Stores `value` for `id`. Device-only ids are refused (returns false).
    pub fn set(&mut self, id: &str, value: &SettingValue) -> bool {
        if !syncs(id) || registry::find(id).is_none() {
            return false;
        }
        self.0.insert(id.to_string(), to_plain(value));
        true
    }

    /// Removes `id`. Returns `true` if it was there.
    pub fn remove(&mut self, id: &str) -> bool {
        self.0.remove(id).is_some()
    }

    /// No entries at all (unknown ids count too).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Ids with a valid value, in id order.
    pub fn ids(&self) -> Vec<&'static str> {
        registry::all()
            .iter()
            .map(|d| d.id)
            .filter(|id| self.get(id).is_some())
            .collect()
    }

    /// The document as JSON text for the plugin.
    pub fn to_json(&self) -> String {
        Value::Object(self.0.clone()).to_string()
    }
}

/// What the plugin holds for the signed-in person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncLayers {
    /// The admin's defaults for everyone on the server.
    pub defaults: SyncDoc,
    /// This person's own choices.
    pub user: SyncDoc,
    /// The person turned sync off on this device: `user` is ignored and the
    /// device's own values come before the admin's defaults.
    pub defaults_only: bool,
}

impl SyncLayers {
    /// Parses `GET /Lumara/Settings`. Missing or malformed parts are empty.
    pub fn parse(text: &str) -> Self {
        let mut root = match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(m)) => m,
            _ => Map::new(),
        };
        Self {
            defaults: SyncDoc::from_value(root.remove("defaults")),
            user: SyncDoc::from_value(root.remove("user")),
            defaults_only: false,
        }
    }

    /// Parses the plugin's answer strictly: `None` unless it's an object with
    /// a `user` object. Some reverse proxies answer unknown paths with a web
    /// page and status 200; that must read as "no plugin", never as "this
    /// person has nothing saved" (which would upload this device's settings).
    pub fn parse_answer(text: &str) -> Option<Self> {
        let root = serde_json::from_str::<Value>(text).ok()?;
        root.get("user")?.as_object()?;
        Some(Self::parse(text))
    }

    /// The synced value for `id` and where it came from, if either layer has one.
    pub fn lookup(&self, id: &str) -> Option<Resolved> {
        if let Some(value) = self.user.get(id).filter(|_| !self.defaults_only) {
            return Some(Resolved {
                value,
                source: Source::Synced,
            });
        }
        self.defaults.get(id).map(|value| Resolved {
            value,
            source: Source::ServerDefault,
        })
    }

    /// Serialises both layers for the device's offline copy (same shape as
    /// the plugin's answer, so [`SyncLayers::parse`] reads it back).
    pub fn to_json(&self) -> String {
        let mut m = Map::new();
        m.insert("defaults".into(), Value::Object(self.defaults.0.clone()));
        m.insert("user".into(), Value::Object(self.user.0.clone()));
        Value::Object(m).to_string()
    }
}

impl super::SettingsStore {
    /// Resolves `id` like [`resolve`](Self::resolve), with the synced layers
    /// on top for settings that sync. `sync` is `None` when sync is off or the
    /// server has no Companion plugin.
    pub fn resolve_with(
        &self,
        id: &str,
        ctx: &super::ScopeContext,
        platform: crate::Platform,
        sync: Option<&SyncLayers>,
    ) -> Option<Resolved> {
        let own = self.resolve(id, ctx, platform);
        let Some(sync) = sync else { return own };
        if sync.defaults_only
            && own
                .as_ref()
                .is_some_and(|r| matches!(r.source, Source::Set(_)))
        {
            return own;
        }
        sync.lookup(id).or(own)
    }

    /// This device's own values for synced settings, as a document. Used once,
    /// when someone has nothing saved on the server yet, so their first
    /// device's choices become their saved settings instead of being replaced
    /// by the admin's defaults.
    pub fn seed_doc(&self) -> SyncDoc {
        let mut doc = SyncDoc::default();
        for def in registry::all() {
            if let Some(v) = self.get_at(&Scope::Global, def.id) {
                doc.set(def.id, v);
            }
        }
        doc
    }

    /// Makes this device's values for synced settings match `doc` (copying
    /// what's there, clearing what isn't). Used when sync is switched off, so
    /// the screen keeps looking the way it did.
    pub fn adopt(&mut self, doc: &SyncDoc) {
        for def in registry::all().iter().filter(|d| syncs(d.id)) {
            match doc.get(def.id) {
                Some(v) => {
                    let _ = self.set(Scope::Global, def.id, v);
                }
                None => {
                    self.clear(&Scope::Global, def.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Platform;
    use crate::settings::{ScopeContext, SettingsStore};

    #[test]
    fn every_device_only_id_exists() {
        for id in DEVICE_ONLY {
            assert!(registry::find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn plain_values_round_trip_for_every_setting() {
        for def in registry::all() {
            let v = def.default_for(Platform::Desktop).to_value();
            assert_eq!(from_plain(def, &to_plain(&v)), Some(v), "{}", def.id);
        }
    }

    #[test]
    fn invalid_values_are_skipped() {
        let doc = SyncDoc::parse(
            r##"{"appearance.theme":"neon","appearance.accent":"#12","home.hero_count":3.5,"navigation.wrap_rows":"yes"}"##,
        );
        assert_eq!(doc.get("appearance.theme"), None);
        assert_eq!(doc.get("appearance.accent"), None);
        assert_eq!(doc.get("home.hero_count"), None);
        assert_eq!(doc.get("navigation.wrap_rows"), None);
        assert!(doc.ids().is_empty());
    }

    #[test]
    fn user_beats_defaults_beats_device() {
        let layers = SyncLayers::parse(
            r#"{"defaults":{"appearance.theme":"oled","navigation.wrap_rows":true},"user":{"appearance.theme":"light"}}"#,
        );
        let mut store = SettingsStore::new();
        store
            .set(
                Scope::Global,
                "navigation.wrap_rows",
                SettingValue::Bool(false),
            )
            .unwrap();
        let ctx = ScopeContext::default();
        let r = |id| store.resolve_with(id, &ctx, Platform::Desktop, Some(&layers));
        assert_eq!(
            r("appearance.theme").map(|r| (r.value, r.source)),
            Some((SettingValue::Choice("light".into()), Source::Synced))
        );
        assert_eq!(
            r("navigation.wrap_rows").map(|r| (r.value, r.source)),
            Some((SettingValue::Bool(true), Source::ServerDefault))
        );
        // Not in either layer: the device's own value or default.
        assert_eq!(
            r("appearance.clock").map(|r| r.source),
            Some(Source::Default)
        );
        // Without sync, the device's own value.
        assert_eq!(
            store
                .resolve_with("navigation.wrap_rows", &ctx, Platform::Desktop, None)
                .map(|r| r.value),
            Some(SettingValue::Bool(false))
        );
    }

    #[test]
    fn defaults_only_puts_the_device_first() {
        let mut layers = SyncLayers::parse(
            r#"{"defaults":{"appearance.theme":"oled","navigation.wrap_rows":true},"user":{"appearance.clock":true}}"#,
        );
        layers.defaults_only = true;
        let mut store = SettingsStore::new();
        store
            .set(
                Scope::Global,
                "appearance.theme",
                SettingValue::Choice("light".into()),
            )
            .unwrap();
        let ctx = ScopeContext::default();
        let r = |id| {
            store
                .resolve_with(id, &ctx, Platform::Desktop, Some(&layers))
                .map(|r| (r.value, r.source))
        };
        assert_eq!(
            r("appearance.theme"),
            Some((
                SettingValue::Choice("light".into()),
                Source::Set(Scope::Global)
            ))
        );
        assert_eq!(
            r("navigation.wrap_rows"),
            Some((SettingValue::Bool(true), Source::ServerDefault))
        );
        // The person's synced value is ignored while their sync is off.
        assert_eq!(
            r("appearance.clock"),
            Some((SettingValue::Bool(false), Source::Default))
        );
    }

    #[test]
    fn device_only_settings_never_sync() {
        let layers = SyncLayers::parse(
            r#"{"defaults":{"playback.volume":10},"user":{"appearance.motion":"off"}}"#,
        );
        assert_eq!(layers.lookup("playback.volume"), None);
        assert_eq!(layers.lookup("appearance.motion"), None);
        let mut doc = SyncDoc::default();
        assert!(!doc.set("playback.volume", &SettingValue::Int(50)));
        assert!(doc.is_empty());
    }

    #[test]
    fn unknown_ids_survive_a_rewrite() {
        let mut doc = SyncDoc::parse(r#"{"future.thing":42,"appearance.theme":"oled"}"#);
        doc.set("appearance.theme", &SettingValue::Choice("light".into()));
        let back = SyncDoc::parse(&doc.to_json());
        assert_eq!(
            back.get("appearance.theme"),
            Some(SettingValue::Choice("light".into()))
        );
        assert!(back.to_json().contains("\"future.thing\":42"));
    }

    #[test]
    fn seed_and_adopt() {
        let mut store = SettingsStore::new();
        store
            .set(
                Scope::Global,
                "appearance.theme",
                SettingValue::Choice("light".into()),
            )
            .unwrap();
        store
            .set(Scope::Global, "playback.volume", SettingValue::Int(40))
            .unwrap();
        let seed = store.seed_doc();
        assert_eq!(seed.ids(), vec!["appearance.theme"]);

        let other = SyncDoc::parse(r#"{"navigation.wrap_rows":true}"#);
        store.adopt(&other);
        assert_eq!(store.get_at(&Scope::Global, "appearance.theme"), None);
        assert_eq!(
            store.get_at(&Scope::Global, "navigation.wrap_rows"),
            Some(&SettingValue::Bool(true))
        );
        // Device-only values are left alone.
        assert_eq!(
            store.get_at(&Scope::Global, "playback.volume"),
            Some(&SettingValue::Int(40))
        );
    }

    #[test]
    fn malformed_answers_are_empty() {
        assert_eq!(SyncLayers::parse("not json"), SyncLayers::default());
        assert_eq!(SyncLayers::parse("[]"), SyncLayers::default());
        let l = SyncLayers::parse(r#"{"defaults":[],"user":{"appearance.theme":"oled"}}"#);
        assert!(l.defaults.is_empty());
        assert_eq!(SyncLayers::parse(&l.to_json()), l);
        assert_eq!(SyncLayers::parse_answer("<!doctype html><html>"), None);
        assert_eq!(SyncLayers::parse_answer(r#"{"defaults":{}}"#), None);
        assert!(SyncLayers::parse_answer(r#"{"defaults":{},"user":{}}"#).is_some());
    }
}
