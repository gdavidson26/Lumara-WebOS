//! Strings for settings sync and the server's default settings. Same writing
//! rules as the main catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    (
        "settings.privacy.sync_settings",
        "Same settings on all your devices",
    ),
    (
        "settings.privacy.sync_settings.help",
        "Saves your settings on your server so Lumara on your other devices uses them too. Volume, motion, streaming quality and recommendations stay on this device.",
    ),
    // Server > Defaults (admins)
    ("admin.defaults", "Defaults"),
    (
        "admin.defaults.intro",
        "Settings everyone on this server starts with in Lumara. Set Lumara up the way you want on this device, then choose Use my settings. Each person's own changes still come first.",
    ),
    ("admin.defaults.use_mine", "Use my settings"),
    ("admin.defaults.apply", "Apply to everyone"),
    ("admin.defaults.clear", "Clear all"),
    (
        "admin.defaults.empty",
        "No defaults yet, so everyone starts with Lumara's own settings.",
    ),
    ("admin.defaults.remove", "Remove"),
    (
        "admin.defaults.remove_named",
        "Remove the default for {name}",
    ),
    (
        "admin.defaults.device_only",
        "Volume, motion, streaming quality and recommendations are set on each device, so they can't have a default.",
    ),
    (
        "admin.defaults.apply_title",
        "Apply the defaults to everyone?",
    ),
    (
        "admin.defaults.apply_body",
        "Anyone who changed one of these settings gets the default instead. Their other settings stay as they are. Each device picks this up the next time Lumara starts there.",
    ),
    (
        "admin.defaults.applied_none",
        "Done. Nobody had changed these settings.",
    ),
    (
        "admin.defaults.applied_one",
        "Done. 1 person's settings changed.",
    ),
    (
        "admin.defaults.applied_many",
        "Done. {n} people's settings changed.",
    ),
    (
        "admin.defaults.failed",
        "Couldn't save the defaults. Try again.",
    ),
];
