//! App-wide state shared through Dioxus context.
//!
//! Holds the settings store (persisted to the platform's key-value storage on
//! every change), what we detected about the device, and the glass tier the
//! device was auto-assigned.

use dioxus::prelude::*;
use lumara_core::Platform;
use lumara_core::settings::sync::{self, SyncLayers};
use lumara_core::settings::{
    CapabilitySet, Resolved, Scope, ScopeContext, SettingValue, SettingsStore,
};
use lumara_platform::DeviceInfo;
use lumara_platform::perf::DeviceSignals;

use crate::motion::{FrameStats, MotionTier, PerfClass};

use crate::theme::{Appearance, GlassTier};

/// Storage key for the settings store. Stays the same across versions: the
/// stored JSON carries its own version and [`SettingsStore::migrate`]
/// upgrades it on load.
const SETTINGS_KEY: &str = "lumara.settings.v1";

/// Shared app state. All fields are `Copy` signals, so this is cheap to pass around.
#[derive(Clone, Copy, PartialEq)]
pub struct AppState {
    /// User settings.
    pub settings: Signal<SettingsStore>,
    /// Detected device (fixed for the session).
    pub device: Signal<DeviceInfo>,
    /// Detected optional capabilities (fixed for the session).
    pub caps: Signal<CapabilitySet>,
    /// Tier picked automatically for this device.
    pub auto_tier: Signal<GlassTier>,
    /// Whether the maintainer dev panel is open (always false in release builds).
    pub dev_open: Signal<bool>,
    /// Device facts for the motion tiers (fixed for the session).
    pub signals: Signal<DeviceSignals>,
    /// Performance class (refined once after a short frame sample).
    pub perf: Signal<PerfClass>,
    /// Times the frame monitor stepped the motion tier down this session.
    pub motion_step_downs: Signal<u32>,
    /// Accent the server's admin chose (Companion branding). Used only while
    /// the viewer hasn't picked an accent of their own, and only when it's one
    /// of Lumara's swatches, so it always stays within the design.
    pub server_accent: Signal<Option<String>>,
    /// The person's settings and the admin's defaults from the Companion
    /// plugin, while settings sync is on for the active account (`None`
    /// otherwise). See `crate::settings_sync`.
    pub synced: Signal<Option<SyncLayers>>,
    /// Bumped whenever the person's synced settings change on this device,
    /// so `crate::settings_sync` saves them to the server.
    pub sync_rev: Signal<u64>,
}

impl AppState {
    /// Detects the device and loads saved settings. Called once by the root.
    pub fn init() -> Self {
        let device = lumara_platform::detect();
        let mut caps = lumara_platform::capabilities(&device);
        if crate::screens::about_updates::update_channel(device.platform).can_check() {
            caps.insert(lumara_core::settings::Capability::UpdateChecks);
        }
        let auto_tier = GlassTier::auto(device.engine.as_ref(), &caps);
        let settings = load_settings();
        let signals = lumara_platform::perf::signals();
        let chromium = device.engine.as_ref().and_then(|e| e.chromium_major);
        // First guess without a frame sample; `refine_perf` improves it.
        let perf = crate::motion::classify(device.platform, chromium, &signals, None);
        Self {
            settings: Signal::new(settings),
            device: Signal::new(device),
            caps: Signal::new(caps),
            auto_tier: Signal::new(auto_tier),
            dev_open: Signal::new(false),
            signals: Signal::new(signals),
            perf: Signal::new(perf),
            motion_step_downs: Signal::new(0),
            server_accent: Signal::new(None),
            synced: Signal::new(None),
            sync_rev: Signal::new(0),
        }
    }

    /// Re-classifies the device with a frame sample.
    pub fn refine_perf(&mut self, frames: Option<FrameStats>) {
        let device = self.device.peek().clone();
        let chromium = device.engine.as_ref().and_then(|e| e.chromium_major);
        let class =
            crate::motion::classify(device.platform, chromium, &self.signals.peek(), frames);
        if class != *self.perf.peek() {
            self.perf.set(class);
        }
    }

    /// TV, desktop or touch layout (fixed for the session).
    pub fn form(&self) -> crate::form::FormFactor {
        crate::form::FormFactor::detect(self.platform(), &self.signals.read())
    }

    /// The motion tier in effect right now.
    pub fn motion_tier(&self) -> MotionTier {
        crate::motion::resolve(
            &self.choice("appearance.motion", "auto"),
            *self.perf.read(),
            self.signals.read().prefers_reduced_motion,
            *self.motion_step_downs.read(),
        )
    }

    /// The glass that Automatic means right now. A device that only gets the
    /// simplest motion doesn't get live blur either: an LG from 2023 drew the
    /// top bar at 31 frames a second with it and at 50 without.
    pub fn automatic_glass(&self) -> GlassTier {
        let motion = crate::motion::resolve(
            "auto",
            *self.perf.read(),
            false,
            *self.motion_step_downs.read(),
        );
        self.auto_tier.read().for_motion(motion)
    }

    /// The current platform.
    pub fn platform(&self) -> Platform {
        self.device.read().platform
    }

    /// Resolves a setting in the current context.
    ///
    /// Profiles and servers arrive in Phase 2; until then the context is empty
    /// and resolution uses device-wide values and defaults.
    pub fn resolve(&self, id: &str) -> Option<Resolved> {
        self.settings.read().resolve_with(
            id,
            &ScopeContext::default(),
            self.platform(),
            self.synced.read().as_ref(),
        )
    }

    /// Resolved boolean setting, with a fallback.
    pub fn flag(&self, id: &str, fallback: bool) -> bool {
        self.resolve(id)
            .and_then(|r| r.value.as_bool())
            .unwrap_or(fallback)
    }

    /// Resolved choice setting (the option id), with a fallback.
    pub fn choice(&self, id: &str, fallback: &str) -> String {
        match self.resolve(id).map(|r| r.value) {
            Some(SettingValue::Choice(c)) => c,
            _ => fallback.to_string(),
        }
    }

    /// Sets a value and saves. Invalid values are ignored, since the UI only
    /// ever offers valid ones; the core validates again regardless.
    ///
    /// While settings sync is on, a synced setting also goes into the
    /// person's server document (the device keeps a copy, so turning sync off
    /// or losing the server changes nothing on screen).
    pub fn set(&mut self, id: &str, value: SettingValue) {
        // Picking what would apply anyway (the admin's default, else the
        // device default) clears the stored value, so the row stops saying
        // "Changed" and later default changes reach this person.
        let platform = self.platform();
        let inherited = {
            let synced = self.synced.peek();
            let admin = synced
                .as_ref()
                .filter(|_| sync::syncs(id))
                .and_then(|s| s.defaults.get(id));
            admin.or_else(|| {
                lumara_core::settings::find(id).map(|d| d.default_for(platform).to_value())
            })
        };
        if inherited.as_ref() == Some(&value) {
            self.reset(id);
            return;
        }
        let ok = self
            .settings
            .write()
            .set(Scope::Global, id, value.clone())
            .is_ok();
        if !ok {
            return;
        }
        save_settings(&self.settings.peek());
        if sync::syncs(id) {
            let changed = self.synced.with_mut(|s| {
                s.as_mut()
                    .is_some_and(|s| !s.defaults_only && s.user.set(id, &value))
            });
            if changed {
                self.bump_sync();
            }
        }
    }

    /// Clears a value so it falls back to its default (the admin's, while
    /// sync is on), and saves.
    pub fn reset(&mut self, id: &str) {
        self.settings.write().clear(&Scope::Global, id);
        save_settings(&self.settings.peek());
        if sync::syncs(id) {
            let changed = self.synced.with_mut(|s| {
                s.as_mut()
                    .is_some_and(|s| !s.defaults_only && s.user.remove(id))
            });
            if changed {
                self.bump_sync();
            }
        }
    }

    /// Tells `crate::settings_sync` the person's synced settings changed.
    fn bump_sync(&mut self) {
        let next = *self.sync_rev.peek() + 1;
        self.sync_rev.set(next);
    }

    /// Replaces this device's copy of the synced settings with `layers.user`
    /// (unless only the admin's defaults apply) and starts resolving through
    /// `layers` (or stops, with `None`).
    pub fn apply_synced(&mut self, layers: Option<SyncLayers>) {
        if let Some(l) = layers.as_ref().filter(|l| !l.defaults_only) {
            let mut store = self.settings.peek().clone();
            store.adopt(&l.user);
            if store != *self.settings.peek() {
                save_settings(&store);
                self.settings.set(store);
            }
        }
        if *self.synced.peek() != layers {
            self.synced.set(layers);
        }
    }

    /// The resolved appearance for rendering.
    pub fn appearance(&self) -> Appearance {
        let mut a = Appearance::resolve(
            &self.settings.read(),
            &ScopeContext::default(),
            self.platform(),
            self.automatic_glass(),
            self.synced.read().as_ref(),
            &self.signals.read(),
        );
        if let Some(accent) = self.server_accent.read().as_deref() {
            let chosen = self
                .resolve("appearance.accent")
                // The person's own accent, or one the admin set as a default.
                .is_some_and(|r| {
                    !matches!(
                        r.source,
                        lumara_core::settings::Source::Default
                            | lumara_core::settings::Source::PlatformDefault(_)
                    )
                });
            if !chosen && let Some(swatch) = branding_swatch(accent) {
                a.accent = swatch.to_string();
            }
        }
        a
    }
}

/// The Lumara swatch matching a server's branding accent, ignoring case.
/// Anything else is ignored, so a server can't push an off-palette colour.
pub fn branding_swatch(accent: &str) -> Option<&'static str> {
    lumara_core::settings::ACCENT_SWATCHES
        .iter()
        .copied()
        .find(|s| s.eq_ignore_ascii_case(accent.trim()))
}

/// Reads saved settings. Corrupt or missing data yields defaults instead of an
/// error: a broken settings blob must never stop the app from starting.
fn load_settings() -> SettingsStore {
    lumara_platform::storage::default_store()
        .get(SETTINGS_KEY)
        .and_then(|json| serde_json::from_str::<SettingsStore>(&json).ok())
        .map(|mut s| {
            s.migrate();
            s
        })
        .unwrap_or_default()
}

pub(crate) fn save_settings(store: &SettingsStore) {
    if let Ok(json) = serde_json::to_string(store) {
        let _ = lumara_platform::storage::default_store().set(SETTINGS_KEY, &json);
    }
}

/// Returns the app state from context.
pub fn use_app() -> AppState {
    use_context::<AppState>()
}

#[cfg(test)]
mod branding_tests {
    use super::branding_swatch;

    #[test]
    fn only_lumara_swatches_are_accepted() {
        assert_eq!(branding_swatch("#7db8e8"), Some("#7DB8E8"));
        assert_eq!(branding_swatch("#123456"), None);
        assert_eq!(branding_swatch(""), None);
    }
}
