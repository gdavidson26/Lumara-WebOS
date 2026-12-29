//! Scoped storage and resolution of setting values.
//!
//! A value can be set at several scopes. Resolution walks from the most
//! specific scope in the current [`ScopeContext`] to the broadest, then falls
//! back to the platform default and finally the base default:
//!
//! ```text
//! series → library → profile → server → global (this device) → platform default → default
//! ```
//!
//! The store is plain serialisable data so a platform can persist it as JSON
//! in its key-value storage. Unknown ids (from a newer or older app version)
//! are kept on load but ignored on resolve, so a downgrade never wipes them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::registry;
use super::schema::{ScopeKind, SettingValue};
use crate::{CoreError, CoreResult, Platform};

/// One concrete scope a value is stored under.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum Scope {
    /// This device, for everyone.
    Global,
    /// A media server, by its stable server id.
    Server(String),
    /// A Lumara profile on this device.
    Profile(String),
    /// A library, by server-assigned id.
    Library(String),
    /// A series, by server-assigned id.
    Series(String),
}

impl Scope {
    /// String key used in the serialized store (`global`, `server:<id>`, ...).
    ///
    /// JSON object keys must be strings, so scopes are flattened to this form
    /// when saved. The id part may itself contain `:`; only the first one splits.
    pub fn key(&self) -> String {
        match self {
            Scope::Global => "global".to_string(),
            Scope::Server(id) => format!("server:{id}"),
            Scope::Profile(id) => format!("profile:{id}"),
            Scope::Library(id) => format!("library:{id}"),
            Scope::Series(id) => format!("series:{id}"),
        }
    }

    /// Parses a key produced by [`Scope::key`]. Unknown prefixes return `None`.
    pub fn from_key(key: &str) -> Option<Scope> {
        if key == "global" {
            return Some(Scope::Global);
        }
        let (kind, id) = key.split_once(':')?;
        let id = id.to_string();
        match kind {
            "server" => Some(Scope::Server(id)),
            "profile" => Some(Scope::Profile(id)),
            "library" => Some(Scope::Library(id)),
            "series" => Some(Scope::Series(id)),
            _ => None,
        }
    }

    /// The kind of this scope.
    pub fn kind(&self) -> ScopeKind {
        match self {
            Scope::Global => ScopeKind::Global,
            Scope::Server(_) => ScopeKind::Server,
            Scope::Profile(_) => ScopeKind::Profile,
            Scope::Library(_) => ScopeKind::Library,
            Scope::Series(_) => ScopeKind::Series,
        }
    }
}

/// Where the viewer currently "is", which decides which scopes apply.
///
/// Example: while watching an episode of a show in the "Anime" library on the
/// home server, all four optional fields are set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScopeContext {
    /// Active server id.
    pub server: Option<String>,
    /// Active Lumara profile id.
    pub profile: Option<String>,
    /// Library being browsed or played from.
    pub library: Option<String>,
    /// Series being browsed or played.
    pub series: Option<String>,
}

impl ScopeContext {
    /// Scopes to consult, most specific first.
    fn chain(&self) -> Vec<Scope> {
        let mut out = Vec::with_capacity(5);
        if let Some(id) = &self.series {
            out.push(Scope::Series(id.clone()));
        }
        if let Some(id) = &self.library {
            out.push(Scope::Library(id.clone()));
        }
        if let Some(id) = &self.profile {
            out.push(Scope::Profile(id.clone()));
        }
        if let Some(id) = &self.server {
            out.push(Scope::Server(id.clone()));
        }
        out.push(Scope::Global);
        out
    }
}

/// Where a resolved value came from. Shown in Settings as "Inherited from …".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The setting's base default.
    Default,
    /// The default chosen for this platform.
    PlatformDefault(Platform),
    /// A value the user set at this scope.
    Set(Scope),
    /// The person's own value, saved on their server and shared by all their
    /// devices (Companion plugin settings sync, see `settings::sync`).
    Synced,
    /// The default the server's admin chose for everyone.
    ServerDefault,
}

/// A resolved value plus its provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The effective value.
    pub value: SettingValue,
    /// Where it came from.
    pub source: Source,
}

/// All user-set values, grouped by scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsStore {
    /// Schema version of the serialized form, for future migrations.
    #[serde(default = "current_version")]
    version: u32,
    /// Values keyed by [`Scope::key`], then by setting id. Keys that don't
    /// parse (from a future version) are preserved but never resolved.
    layers: BTreeMap<String, BTreeMap<String, SettingValue>>,
}

fn current_version() -> u32 {
    SettingsStore::VERSION
}

impl Default for SettingsStore {
    /// Same as [`SettingsStore::new`]: an empty store at the current version.
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStore {
    /// Current serialization version.
    ///
    /// - 1: Phase 1.
    /// - 2: `appearance.motion` went from full/reduced/off to the motion
    ///   tiers (auto/cinematic/standard/lite/off).
    pub const VERSION: u32 = 2;

    /// An empty store (everything at defaults).
    pub fn new() -> Self {
        Self {
            version: Self::VERSION,
            layers: BTreeMap::new(),
        }
    }

    /// Sets `id` to `value` at `scope`, after validating both.
    ///
    /// Fails with [`CoreError::InvalidSetting`] if the id is unknown, the value
    /// is out of range or the wrong type, or the setting can't be set at that
    /// scope (e.g. a per-series accent colour).
    pub fn set(&mut self, scope: Scope, id: &str, value: SettingValue) -> CoreResult<()> {
        let invalid = || CoreError::InvalidSetting { id: id.to_string() };
        let def = registry::find(id).ok_or_else(invalid)?;
        if !def.scopes.allows(scope.kind()) || !def.validate(&value) {
            return Err(invalid());
        }
        self.layers
            .entry(scope.key())
            .or_default()
            .insert(id.to_string(), value);
        Ok(())
    }

    /// Removes the value for `id` at `scope`, so it inherits again.
    /// Returns `true` if something was removed.
    pub fn clear(&mut self, scope: &Scope, id: &str) -> bool {
        let key = scope.key();
        let removed = self
            .layers
            .get_mut(&key)
            .and_then(|l| l.remove(id))
            .is_some();
        if self.layers.get(&key).is_some_and(BTreeMap::is_empty) {
            self.layers.remove(&key);
        }
        removed
    }

    /// The value stored exactly at `scope`, without inheritance.
    pub fn get_at(&self, scope: &Scope, id: &str) -> Option<&SettingValue> {
        self.layers.get(&scope.key()).and_then(|l| l.get(id))
    }

    /// Resolves the effective value of `id` for `platform` in `ctx`.
    ///
    /// Stored values that no longer validate (for example an option removed in
    /// a later version) are skipped, so a stale value can never break the UI.
    /// Returns `None` only for unknown ids.
    pub fn resolve(&self, id: &str, ctx: &ScopeContext, platform: Platform) -> Option<Resolved> {
        let def = registry::find(id)?;
        for scope in ctx.chain() {
            if !def.scopes.allows(scope.kind()) {
                continue;
            }
            if let Some(v) = self.get_at(&scope, id).filter(|v| def.validate(v)) {
                return Some(Resolved {
                    value: v.clone(),
                    source: Source::Set(scope),
                });
            }
        }
        let has_platform_default = def.platform_defaults.iter().any(|(p, _)| *p == platform);
        Some(Resolved {
            value: def.default_for(platform).to_value(),
            source: if has_platform_default {
                Source::PlatformDefault(platform)
            } else {
                Source::Default
            },
        })
    }

    /// Upgrades values saved by an older version so the viewer's choices
    /// carry over. Call after loading; it's a no-op on current data.
    pub fn migrate(&mut self) {
        if self.version < 2 {
            // Full motion meant "as much as possible", which is what the
            // device-chosen level now gives; Reduced kept fades without
            // zooming, which is Lite; Off stays Off.
            for layer in self.layers.values_mut() {
                if let Some(SettingValue::Choice(v)) = layer.get_mut("appearance.motion") {
                    let mapped = match v.as_str() {
                        "full" => "auto",
                        "reduced" => "lite",
                        other => other,
                    };
                    *v = mapped.to_string();
                }
            }
        }
        self.version = Self::VERSION;
    }

    /// Removes every stored value (factory reset of settings).
    pub fn reset_all(&mut self) {
        self.layers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_motion_values() {
        let json = r#"{"version":1,"layers":{"global":{"appearance.motion":{"type":"choice","value":"reduced"}},"profile:p1":{"appearance.motion":{"type":"choice","value":"full"}}}}"#;
        let mut s: SettingsStore = serde_json::from_str(json).unwrap();
        s.migrate();
        assert_eq!(
            s.get_at(&Scope::Global, "appearance.motion"),
            Some(&SettingValue::Choice("lite".into()))
        );
        let ctx = ScopeContext::default();
        assert_eq!(
            s.resolve("appearance.motion", &ctx, Platform::Desktop)
                .unwrap()
                .value,
            SettingValue::Choice("lite".into())
        );
        let profile = Scope::from_key("profile:p1").unwrap();
        assert_eq!(
            s.get_at(&profile, "appearance.motion"),
            Some(&SettingValue::Choice("auto".into()))
        );
        assert!(serde_json::to_string(&s).unwrap().contains("\"version\":2"));
    }

    fn ctx(server: Option<&str>, profile: Option<&str>, series: Option<&str>) -> ScopeContext {
        ScopeContext {
            server: server.map(str::to_string),
            profile: profile.map(str::to_string),
            library: None,
            series: series.map(str::to_string),
        }
    }

    #[test]
    fn falls_back_to_platform_default_then_default() {
        let s = SettingsStore::new();
        let tv = s.resolve(
            "appearance.clock",
            &ScopeContext::default(),
            Platform::WebOs,
        );
        assert_eq!(
            tv.map(|r| r.source),
            Some(Source::PlatformDefault(Platform::WebOs))
        );
        let desk = s.resolve(
            "appearance.clock",
            &ScopeContext::default(),
            Platform::Desktop,
        );
        assert_eq!(
            desk.map(|r| (r.value, r.source)),
            Some((SettingValue::Bool(false), Source::Default))
        );
    }

    #[test]
    fn most_specific_scope_wins() {
        let mut s = SettingsStore::new();
        let accent = |c: &str| SettingValue::Color(c.to_string());
        assert!(
            s.set(Scope::Global, "appearance.accent", accent("#7DB8E8"))
                .is_ok()
        );
        assert!(
            s.set(
                Scope::Profile("kids".into()),
                "appearance.accent",
                accent("#8ED1B4")
            )
            .is_ok()
        );

        let r = s.resolve(
            "appearance.accent",
            &ctx(None, Some("kids"), None),
            Platform::Tizen,
        );
        assert_eq!(r.map(|r| r.value), Some(accent("#8ED1B4")));

        let r = s.resolve(
            "appearance.accent",
            &ctx(None, Some("adult"), None),
            Platform::Tizen,
        );
        assert_eq!(
            r.map(|r| (r.value, r.source)),
            Some((accent("#7DB8E8"), Source::Set(Scope::Global)))
        );
    }

    #[test]
    fn disallowed_scope_is_rejected_and_ignored() {
        let mut s = SettingsStore::new();
        // Accent colour may not be set per series.
        let err = s.set(
            Scope::Series("x".into()),
            "appearance.accent",
            SettingValue::Color("#7DB8E8".into()),
        );
        assert!(err.is_err());
    }

    #[test]
    fn invalid_values_are_rejected() {
        let mut s = SettingsStore::new();
        assert!(
            s.set(
                Scope::Global,
                "appearance.glass_intensity",
                SettingValue::Int(55)
            )
            .is_err()
        );
        assert!(
            s.set(
                Scope::Global,
                "appearance.glass_intensity",
                SettingValue::Int(60)
            )
            .is_ok()
        );
        assert!(
            s.set(
                Scope::Global,
                "appearance.theme",
                SettingValue::Choice("neon".into())
            )
            .is_err()
        );
        assert!(
            s.set(
                Scope::Global,
                "appearance.accent",
                SettingValue::Color("red".into())
            )
            .is_err()
        );
        assert!(
            s.set(Scope::Global, "nope.nope", SettingValue::Bool(true))
                .is_err()
        );
        let dup = SettingValue::List(vec!["next_up".into(), "next_up".into()]);
        assert!(s.set(Scope::Global, "home.rows", dup).is_err());
    }

    #[test]
    fn clear_restores_inheritance() {
        let mut s = SettingsStore::new();
        assert!(
            s.set(
                Scope::Global,
                "appearance.backdrops",
                SettingValue::Bool(false)
            )
            .is_ok()
        );
        assert!(s.clear(&Scope::Global, "appearance.backdrops"));
        let r = s.resolve(
            "appearance.backdrops",
            &ScopeContext::default(),
            Platform::Desktop,
        );
        assert_eq!(r.map(|r| r.source), Some(Source::Default));
    }

    #[test]
    fn round_trips_through_json() {
        let mut s = SettingsStore::new();
        let landscape = SettingValue::Choice("landscape".into());
        assert!(
            s.set(Scope::Global, "home.card_style", landscape.clone())
                .is_ok()
        );
        assert!(
            s.set(
                Scope::Profile("p1".into()),
                "appearance.backdrops",
                SettingValue::Bool(false)
            )
            .is_ok()
        );

        let json = serde_json::to_string(&s).unwrap_or_default();
        let back: SettingsStore = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(back, s);
        assert_eq!(
            back.get_at(&Scope::Global, "home.card_style"),
            Some(&landscape)
        );
    }

    #[test]
    fn unknown_ids_and_scopes_survive_load_but_are_ignored() {
        let json = r#"{"version":1,"layers":{"global":{"future.setting":{"type":"bool","value":true}},"weird:x":{}}}"#;
        let s: SettingsStore = serde_json::from_str(json).unwrap_or_default();
        assert!(
            s.resolve(
                "future.setting",
                &ScopeContext::default(),
                Platform::Desktop
            )
            .is_none()
        );
        // Re-serializing keeps the unknown entry, so a downgrade doesn't lose it.
        let again = serde_json::to_string(&s).unwrap_or_default();
        assert!(again.contains("future.setting"));
    }

    #[test]
    fn default_store_has_current_version() {
        let json = serde_json::to_string(&SettingsStore::default()).unwrap_or_default();
        assert!(json.contains(&format!("\"version\":{}", SettingsStore::VERSION)));
    }

    #[test]
    fn scope_keys_round_trip() {
        for scope in [
            Scope::Global,
            Scope::Server("srv:1".into()),
            Scope::Profile("p".into()),
            Scope::Library("lib".into()),
            Scope::Series("ser".into()),
        ] {
            assert_eq!(Scope::from_key(&scope.key()), Some(scope));
        }
    }
}
