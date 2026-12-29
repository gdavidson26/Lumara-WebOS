//! # Settings: the schema, the registry and scope resolution
//!
//! Every user-adjustable behaviour in Lumara is a [`SettingDef`] in the
//! [`registry`]. Nothing in the UI hard-codes a preference (CLAUDE.md §13).
//! That one rule buys three things:
//!
//! 1. **Consistency across OSes.** The Settings screens are *generated* from the
//!    schema, so a setting looks and behaves the same on every platform.
//! 2. **Per-OS depth without per-OS forks.** A definition carries per-platform
//!    default overrides, a platform filter and an optional device capability,
//!    so a webOS-only option simply never appears on Android, and a TrueHD
//!    passthrough toggle never appears on a TV that cannot pass TrueHD through.
//! 3. **Scoped customization.** Values can be set at several [`Scope`]s
//!    (whole device, one server, one profile, one library, one series). The
//!    most specific value wins, and [`SettingsStore::resolve`] reports *where*
//!    the value came from so the UI can say "Inherited from: this device".
//!
//! Settings are not secrets and are stored with the platform's plain key-value
//! storage. Anything sensitive (tokens) goes through `lumara-secure` instead.

mod groups;
pub mod keys;
mod registry;
mod schema;
mod store;
pub mod sync;

pub use groups::{Group, grouped, groups};
pub use registry::{ACCENT_SWATCHES, all, always_shown, find};
pub use schema::{
    Capability, CapabilitySet, ChoiceOption, DefaultValue, PlatformFilter, ScopeKind, ScopeMask,
    Section, SettingDef, SettingKind, SettingValue, is_hex_color,
};
pub use store::{Resolved, Scope, ScopeContext, SettingsStore, Source};

use crate::Platform;

/// Settings that should be shown on `platform` given the device's capabilities,
/// in registry order (which is also on-screen order within a section).
pub fn visible(platform: Platform, caps: &CapabilitySet) -> Vec<&'static SettingDef> {
    all()
        .iter()
        .filter(|d| d.is_visible(platform, caps))
        .collect()
}

/// Settings visible on `platform` that belong to `section`.
pub fn visible_in(
    section: Section,
    platform: Platform,
    caps: &CapabilitySet,
) -> Vec<&'static SettingDef> {
    visible(platform, caps)
        .into_iter()
        .filter(|d| d.section == section)
        .collect()
}

/// Sections that have at least one visible setting on this device, in the
/// fixed order the Settings menu shows them.
pub fn sections(platform: Platform, caps: &CapabilitySet) -> Vec<Section> {
    Section::ALL
        .iter()
        .copied()
        // About shows information, not settings, so it's always there.
        .filter(|s| *s == Section::About || !visible_in(*s, platform, caps).is_empty())
        .collect()
}
