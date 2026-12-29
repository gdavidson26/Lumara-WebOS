//! Strings for Settings > About > Updates (opt-in update checks, CLAUDE.md
//! §10a). Same writing rules as the main catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    (
        "settings.about.check_updates",
        "Check for updates automatically",
    ),
    (
        "settings.about.check_updates.help",
        "Once a day, and when you open About, Lumara checks whether a newer version is out and tells you in Notifications. In a browser it asks your server, on a TV it asks GitHub. Nothing is checked while this is off.",
    ),
    ("notes.title", "What's new in Lumara"),
    ("notes.version", "Version {v}"),
    ("notes.test_build", "Test build {n}"),
    ("notes.next", "Next version"),
    ("notes.features", "New"),
    ("notes.improvements", "Improvements"),
    ("notes.fixes", "Fixes"),
    ("notes.versions", "Versions"),
    ("notes.label", "What changed in {v}"),
    ("notes.none", "This version has no patch notes."),
    ("notes.update_title", "Lumara Companion {v}"),
    ("notes.installed", "Your server has this version."),
    (
        "notes.auto",
        "Your server installs this version by itself. It takes effect after the next restart.",
    ),
    (
        "notes.can_install",
        "Not installed yet. You can update from Settings > About.",
    ),
    ("notes.open_about", "Open About"),
    ("notes.see_update", "See what's new"),
    (
        "notes.none_sent",
        "Your server didn't send any notes for this version.",
    ),
    ("updates.title", "Updates"),
    ("updates.check", "Check for updates"),
    ("updates.checking", "Checking"),
    ("updates.checked", "Last checked {when}."),
    ("updates.current", "You have the latest version ({v})."),
    ("updates.available", "Version {v} is available."),
    (
        "updates.ask_admin",
        "Your server's administrator can install it.",
    ),
    ("updates.update_now", "Update now"),
    (
        "updates.installed_restart",
        "Downloaded. Restart the server from the Server screen to finish updating.",
    ),
    (
        "updates.install_failed",
        "The server couldn't download the update. Try again from Server > Plugins.",
    ),
    ("updates.auto", "Install updates automatically"),
    (
        "updates.auto_help",
        "The server installs new versions of the Lumara Companion plugin, and with it Lumara Web, by itself once a day. They take effect after the next restart.",
    ),
    (
        "updates.change_failed",
        "The server didn't accept that change. Try again.",
    ),
    (
        "updates.no_plugin",
        "This server doesn't have the Lumara Companion plugin, so there's nothing to check.",
    ),
    (
        "updates.old_plugin",
        "The Lumara Companion plugin on this server is too old to check for updates. Server > Plugins shows whether a newer one is available.",
    ),
    (
        "updates.failed",
        "Couldn't reach your server to check. Try again in a moment.",
    ),
    (
        "updates.catalogue_unreachable",
        "Your server couldn't read the plugin catalog just now. Try again later.",
    ),
    (
        "updates.github_failed",
        "Couldn't reach GitHub to check. Try again in a moment.",
    ),
    (
        "updates.how_lg",
        "To install it, open Homebrew Channel on this TV, choose Lumara and then Update. If you installed Lumara from a computer, install the new version the same way.",
    ),
    ("notes.app_title", "Lumara {v}"),
    ("notes.have", "This TV has this version."),
    (
        "updates.store",
        "This app is updated by your device's app store.",
    ),
    (
        "updates.not_yet",
        "There's no public release of this app yet, so there's nothing to check.",
    ),
];
