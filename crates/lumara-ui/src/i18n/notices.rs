//! Strings for in-app notifications (`crate::notices`, the bell and its
//! screen, Settings > Notifications). Same writing rules as the main catalog
//! (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    ("notices.title", "Notifications"),
    ("notices.bell_one", "Notifications, 1 new"),
    ("notices.bell_many", "Notifications, {n} new"),
    ("notices.clear", "Clear"),
    ("notices.none", "Nothing new."),
    (
        "notices.none_help",
        "New titles, changes to your requests and messages from your server show up here while Lumara is open. Choose which in Settings > Notifications.",
    ),
    ("notices.updated", "Lumara was updated to {v}"),
    (
        "notices.updated_build",
        "Lumara was updated to test build {n}",
    ),
    (
        "notices.updated_test",
        "Lumara was updated to a new test build",
    ),
    (
        "notices.update_available",
        "Lumara Companion {v} is available",
    ),
    ("notices.app_update", "Lumara {v} is available"),
    ("notices.new_title", "New: {title}"),
    ("notices.new_episode", "New episode of {show}"),
    ("notices.new_episodes", "{n} new episodes of {show}"),
    ("notices.request_approved", "{title} was approved"),
    ("notices.request_declined", "{title} was declined"),
    ("notices.request_available", "{title} is ready to watch"),
    (
        "notices.request_failed",
        "{title} couldn't be sent for download",
    ),
    (
        "notices.pending_one",
        "1 new request is waiting for approval",
    ),
    (
        "notices.pending_many",
        "{n} new requests are waiting for approval",
    ),
    ("notices.task_failed", "Scheduled task failed: {name}"),
    ("settings.section.notifications", "Notifications"),
    ("settings.notifications.new_media", "New in your libraries"),
    (
        "settings.notifications.new_media.help",
        "Tells you when films, shows and episodes are added to libraries you can see.",
    ),
    ("settings.notifications.requests", "Your requests"),
    (
        "settings.notifications.requests.help",
        "Tells you when a request of yours is approved, declined or ready to watch. Checked every few minutes while Lumara is open.",
    ),
    ("settings.notifications.messages", "Server messages"),
    (
        "settings.notifications.messages.help",
        "Shows messages an admin sends and maintenance notices.",
    ),
    ("settings.notifications.updates", "Lumara updates"),
    (
        "settings.notifications.updates.help",
        "Says when Lumara was updated, and opens the patch notes. Newer versions show up here too if Settings > About checks for them.",
    ),
    ("settings.notifications.admin", "Admin alerts"),
    (
        "settings.notifications.admin.help",
        "Tells you when new requests are waiting for approval and when a scheduled task fails.",
    ),
];
