//! # Lumara Glass: design tokens and glass tiers
//!
//! The visual system has two halves:
//! - **Tokens** (this module): values that can change at runtime because they
//!   come from settings (theme, accent, glass intensity, text size, motion).
//!   They're emitted as CSS custom properties on the app root.
//! - **The stylesheet** (`assets/lumara.css`): every component's styling,
//!   written only in terms of those custom properties. Screens never set
//!   colours, sizes or durations themselves (CLAUDE.md §12).
//!
//! ## Glass tiers
//! Live blur behind translucent panels (`backdrop-filter`) is what makes glass
//! look like glass, but 2020 TVs (Chromium 68/69) don't support it and weak
//! TV GPUs can drop frames with it. So the same components render in three tiers:
//!
//! | Tier | Technique | Used on |
//! |---|---|---|
//! | A | live `backdrop-filter` blur + translucency | 2021+ TVs, Android, desktop |
//! | B | a pre-blurred copy of the artwork behind translucent panels | 2020 TVs, or when blur is unsupported |
//! | C | tinted, nearly opaque surfaces | manual choice for very slow devices |
//!
//! Tier B's backdrop will come from the server's image API (`blur` parameter)
//! from Phase 2; until then the static backdrop layer is blurred once in CSS.

use lumara_core::Platform;
use lumara_core::settings::{Capability, CapabilitySet, ScopeContext, SettingsStore};
use lumara_platform::EngineInfo;

/// Which glass rendering technique to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassTier {
    /// Live backdrop blur.
    A,
    /// Pre-blurred backdrop.
    B,
    /// Solid tinted surfaces.
    C,
}

impl GlassTier {
    /// Picks a tier automatically for this device.
    ///
    /// Tier C is never chosen automatically yet; a first-launch frame-time
    /// benchmark will add that in a later phase, once real TV numbers exist.
    pub fn auto(engine: Option<&EngineInfo>, caps: &CapabilitySet) -> GlassTier {
        let legacy = engine.is_some_and(EngineInfo::is_legacy);
        if caps.has(Capability::BackdropFilter) && !legacy {
            GlassTier::A
        } else {
            GlassTier::B
        }
    }

    /// This tier, or the one without live blur where `motion` (what the
    /// device can keep up with) is the simplest.
    pub fn for_motion(self, motion: crate::motion::MotionTier) -> GlassTier {
        match self {
            GlassTier::A if motion <= crate::motion::MotionTier::Lite => GlassTier::B,
            tier => tier,
        }
    }

    /// Value of the `data-tier` attribute the stylesheet keys off.
    pub const fn attr(self) -> &'static str {
        match self {
            GlassTier::A => "a",
            GlassTier::B => "b",
            GlassTier::C => "c",
        }
    }
}

/// The theme to draw for a theme setting: `auto` follows the system's light
/// or dark, and is Dark where the system doesn't say (TV apps, see
/// `DeviceSignals::prefers_light`). A manual choice is kept as is.
pub fn resolve_theme(choice: &str, prefers_light: Option<bool>) -> &str {
    match (choice, prefers_light) {
        ("auto", Some(true)) => "light",
        ("auto", _) => "dark",
        (other, _) => other,
    }
}

/// A switch that follows the system until someone sets it: the system's
/// preference while the setting is only a default, the setting once a
/// person (or their synced settings, or the server's defaults) chose.
pub fn follow_system(resolved: Option<lumara_core::settings::Resolved>, system: bool) -> bool {
    use lumara_core::settings::Source;
    match resolved {
        Some(r) if !matches!(r.source, Source::Default | Source::PlatformDefault(_)) => {
            r.value.as_bool().unwrap_or(system)
        }
        Some(r) => r.value.as_bool().unwrap_or(false) || system,
        None => system,
    }
}

/// The resolved appearance for the current device and profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    /// `dark`, `oled` or `light` (Automatic already resolved).
    pub theme: String,
    /// Accent colour as `#rrggbb`.
    pub accent: String,
    /// Glass intensity, 0–100.
    pub glass_intensity: i64,
    /// Effective glass tier (after resolving "auto").
    pub tier: GlassTier,
    /// Root text scale multiplier.
    pub text_scale: f64,
    /// `comfortable` or `compact`.
    pub density: String,
    /// Image quality: `auto`, `saver`, `high` or `original`.
    pub image_quality: String,
    /// Show blurred backdrop art behind screens.
    pub backdrops: bool,
    /// Show the clock overlay.
    pub clock: bool,
    /// High-contrast mode.
    pub high_contrast: bool,
    /// `glow` or `outline`.
    pub focus_style: String,
    /// The space at a TV's edges: `small`, `standard` or `large`.
    pub screen_edge: String,
    /// The person's own clock: 12-hour, 24-hour, or `None` for the device's.
    pub hour12: Option<bool>,
}

impl Appearance {
    /// Resolves the appearance from settings.
    ///
    /// `auto_tier` is the tier [`GlassTier::auto`] picked for this device; it's
    /// used unless the user forced a tier in Settings → Appearance. `sync` is
    /// the Companion plugin's synced settings, while sync is on. `system` is
    /// the device's own preferences: Automatic theme follows its light/dark,
    /// and high contrast follows it until someone sets that switch.
    pub fn resolve(
        store: &SettingsStore,
        ctx: &ScopeContext,
        platform: Platform,
        auto_tier: GlassTier,
        sync: Option<&lumara_core::settings::sync::SyncLayers>,
        system: &lumara_platform::perf::DeviceSignals,
    ) -> Self {
        let get = |id: &str| store.resolve_with(id, ctx, platform, sync).map(|r| r.value);
        let text = |id: &str, fallback: &str| {
            get(id)
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| fallback.to_string())
        };
        let flag = |id: &str, fallback: bool| get(id).and_then(|v| v.as_bool()).unwrap_or(fallback);

        let tier = match text("appearance.glass_tier", "auto").as_str() {
            "a" => GlassTier::A,
            "b" => GlassTier::B,
            "c" => GlassTier::C,
            _ => auto_tier,
        };
        let text_scale = match text("appearance.text_size", "standard").as_str() {
            "small" => 0.9,
            "large" => 1.12,
            "largest" => 1.25,
            _ => 1.0,
        };

        Self {
            theme: resolve_theme(&text("appearance.theme", "auto"), system.prefers_light)
                .to_string(),
            accent: text("appearance.accent", "#F2B66D"),
            glass_intensity: get("appearance.glass_intensity")
                .and_then(|v| v.as_int())
                .unwrap_or(70),
            tier,
            text_scale,
            density: text("appearance.density", "comfortable"),
            image_quality: text("appearance.image_quality", "auto"),
            backdrops: flag("appearance.backdrops", true),
            clock: flag("appearance.clock", false),
            high_contrast: follow_system(
                store.resolve_with("accessibility.high_contrast", ctx, platform, sync),
                system.prefers_more_contrast,
            ),
            focus_style: text("accessibility.focus_style", "glow"),
            screen_edge: text("tv.screen_edge", "standard"),
            hour12: match text("appearance.clock_format", "auto").as_str() {
                "12" => Some(true),
                "24" => Some(false),
                _ => None,
            },
        }
    }

    /// CSS custom properties for the app root's `style` attribute.
    ///
    /// Only values that come from settings live here; fixed tokens (spacing,
    /// radii, type scale, easing curves) are in the stylesheet's `:root`.
    pub fn css_vars(&self) -> String {
        let (r, g, b) = hex_rgb(&self.accent).unwrap_or((242, 182, 109));
        // Glass intensity maps to how much the surface hides what's behind it.
        // 0 = nearly clear, 100 = nearly opaque. Tier C is always opaque.
        let t = self.glass_intensity.clamp(0, 100) as f64 / 100.0;
        let alpha = match self.tier {
            _ if self.high_contrast => 0.94,
            GlassTier::A => 0.18 + 0.42 * t,
            GlassTier::B => 0.40 + 0.40 * t,
            GlassTier::C => 0.94,
        };
        format!(
            "--lm-accent: {}; --lm-accent-rgb: {r}, {g}, {b}; --lm-glass-alpha: {alpha:.2}; --lm-text-scale: {}; {}",
            self.accent,
            self.text_scale,
            edge_vars(&self.screen_edge)
        )
    }
}

/// The empty space kept at a TV's edges, for `tv.screen_edge`: 5% is what TV
/// makers call safe. As style variables for the app's root.
pub fn edge_vars(choice: &str) -> &'static str {
    match choice {
        "small" => "--lm-safe-x: 3vw; --lm-safe-y: 3vh;",
        "large" => "--lm-safe-x: 7vw; --lm-safe-y: 7vh;",
        _ => "",
    }
}

/// Parses `#rrggbb` into components.
fn hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    if !lumara_core::settings::is_hex_color(hex) {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((p(1)?, p(3)?, p(5)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::settings::{Scope, SettingValue};

    /// A style that uses a value nobody sets is dropped by the browser without
    /// a word: that's how the genre tiles lost their movement.
    #[test]
    fn every_style_value_used_is_set_somewhere() {
        let css = include_str!("../assets/lumara.css");
        // Set from code, on the element that needs them.
        let from_code = [
            include_str!("app.rs"),
            include_str!("theme.rs"),
            include_str!("scene.rs"),
        ]
        .concat();
        let missing: std::collections::BTreeSet<&str> = css
            .split("var(")
            .skip(1)
            .filter_map(|rest| rest.split_once(')'))
            // With a comma there's a second choice for when it isn't set.
            .map(|(name, _)| name.trim())
            .filter(|name| !name.contains(','))
            .filter(|name| {
                let set = format!("{name}:");
                !css.contains(&set) && !from_code.contains(&set)
            })
            .collect();
        assert!(missing.is_empty(), "never set: {missing:?}");
    }

    #[test]
    fn legacy_tv_engines_get_tier_b() {
        let caps = CapabilitySet::from_slice(&[Capability::BackdropFilter]);
        let old = EngineInfo {
            platform: Platform::WebOs,
            chromium_major: Some(68),
        };
        let new = EngineInfo {
            platform: Platform::WebOs,
            chromium_major: Some(94),
        };
        assert_eq!(GlassTier::auto(Some(&old), &caps), GlassTier::B);
        assert_eq!(GlassTier::auto(Some(&new), &caps), GlassTier::A);
        assert_eq!(
            GlassTier::auto(Some(&new), &CapabilitySet::new()),
            GlassTier::B
        );
    }

    #[test]
    fn slow_devices_get_no_live_blur() {
        use crate::motion::MotionTier;
        assert_eq!(GlassTier::A.for_motion(MotionTier::Lite), GlassTier::B);
        assert_eq!(GlassTier::A.for_motion(MotionTier::Standard), GlassTier::A);
        assert_eq!(GlassTier::C.for_motion(MotionTier::Lite), GlassTier::C);
    }

    #[test]
    fn manual_tier_overrides_auto() {
        let mut s = SettingsStore::new();
        assert!(
            s.set(
                Scope::Global,
                "appearance.glass_tier",
                SettingValue::Choice("c".into())
            )
            .is_ok()
        );
        let a = Appearance::resolve(
            &s,
            &ScopeContext::default(),
            Platform::Desktop,
            GlassTier::A,
            None,
            &Default::default(),
        );
        assert_eq!(a.tier, GlassTier::C);
    }

    #[test]
    fn css_vars_include_accent_components() {
        let s = SettingsStore::new();
        let a = Appearance::resolve(
            &s,
            &ScopeContext::default(),
            Platform::Desktop,
            GlassTier::A,
            None,
            &Default::default(),
        );
        assert!(a.css_vars().contains("--lm-accent-rgb: 242, 182, 109"));
    }

    #[test]
    fn automatic_theme_follows_the_system() {
        assert_eq!(resolve_theme("auto", Some(true)), "light");
        assert_eq!(resolve_theme("auto", Some(false)), "dark");
        // No preference (2020 TV engines): Dark.
        assert_eq!(resolve_theme("auto", None), "dark");
        // A manual choice wins over the system.
        assert_eq!(resolve_theme("oled", Some(true)), "oled");
        assert_eq!(resolve_theme("light", Some(false)), "light");

        let mut s = SettingsStore::new();
        let light = lumara_platform::perf::DeviceSignals {
            prefers_light: Some(true),
            prefers_more_contrast: true,
            ..Default::default()
        };
        let resolve = |s: &SettingsStore| {
            Appearance::resolve(
                s,
                &ScopeContext::default(),
                Platform::Desktop,
                GlassTier::A,
                None,
                &light,
            )
        };
        let a = resolve(&s);
        assert_eq!(a.theme, "light");
        assert!(a.high_contrast, "an unset switch follows the system");
        assert!(
            s.set(
                Scope::Global,
                "appearance.theme",
                SettingValue::Choice("dark".into())
            )
            .is_ok()
        );
        assert!(
            s.set(
                Scope::Global,
                "accessibility.high_contrast",
                SettingValue::Bool(false)
            )
            .is_ok()
        );
        let a = resolve(&s);
        assert_eq!(a.theme, "dark");
        assert!(!a.high_contrast, "a switch someone turned off stays off");
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(hex_rgb("#7DB8E8"), Some((0x7d, 0xb8, 0xe8)));
        assert_eq!(hex_rgb("7DB8E8"), None);
    }
}
