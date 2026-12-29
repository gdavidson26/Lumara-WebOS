//! Strings for the on-device taste engine: its Home rows, the reasons on
//! recommended cards, and Settings > Privacy. Same writing rules as the main
//! catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    // Home rows (labels as listed in Settings > Home screen)
    ("home.row.taste_for_you", "Recommended for you"),
    ("home.row.taste_because", "Because you watched..."),
    ("home.row.taste_daypart", "Picks for this time of day"),
    // Row titles on Home
    ("taste.because", "Because you watched {title}"),
    ("taste.daypart.morning", "Your kind of morning"),
    ("taste.daypart.afternoon", "Your kind of afternoon"),
    ("taste.daypart.evening", "Your kind of evening"),
    ("taste.daypart.late_night", "Your kind of late night"),
    // Second line of a recommended card: why it's there
    ("taste.reason.tag", "Similar themes: {x}"),
    ("taste.reason.person", "With {x}"),
    ("taste.reason.studio", "From {x}"),
    // Settings > Privacy
    ("settings.section.privacy", "Privacy"),
    (
        "settings.privacy.taste",
        "Recommendations from what you watch",
    ),
    (
        "settings.privacy.taste.help",
        "Learns from what you play on this device to fill the recommendation rows on Home. It stays on this device and is never sent to your server or anyone else.",
    ),
    ("settings.privacy.taste_paused", "Pause learning"),
    (
        "settings.privacy.taste_paused.help",
        "Keeps your recommendations as they are, but nothing new is recorded until you turn this off.",
    ),
    ("settings.privacy.taste_keep", "Remember for"),
    (
        "settings.privacy.taste_keep.help",
        "Anything older is forgotten and stops shaping your recommendations.",
    ),
    ("settings.privacy.taste_keep.90", "3 months"),
    ("settings.privacy.taste_keep.180", "6 months"),
    ("settings.privacy.taste_keep.365", "1 year"),
    ("settings.privacy.taste_keep.forever", "Until erased"),
    // What it has learned
    ("taste.learned.title", "What Lumara has learned"),
    (
        "taste.learned.summary_one",
        "From 1 title you've watched or rated on this device.",
    ),
    (
        "taste.learned.summary_many",
        "From {n} titles you've watched or rated on this device.",
    ),
    ("taste.learned.since", "Recorded since {date}."),
    (
        "taste.learned.empty",
        "Nothing recorded yet. Films and shows you watch on this device will show up here.",
    ),
    (
        "taste.learned.off",
        "Recommendations are off: nothing is recorded and the rows are hidden. What was recorded before stays until you erase it.",
    ),
    (
        "taste.learned.paused",
        "Learning is paused. Your recommendations use what was recorded before.",
    ),
    ("taste.learned.skip", "You tend to skip"),
    ("taste.facet.genre", "Genres"),
    ("taste.facet.tag", "Themes"),
    ("taste.facet.person", "People"),
    ("taste.facet.studio", "Studios and networks"),
    ("taste.facet.decade", "Decades"),
    // Recorded titles
    ("taste.history.title", "Recorded titles"),
    (
        "taste.history.help",
        "Forget a title to remove it and everything recorded about it.",
    ),
    ("taste.history.more", "Show all {n}"),
    ("taste.history.forget", "Forget"),
    ("taste.history.forget_label", "Forget {title}"),
    ("taste.event.finished", "Finished"),
    ("taste.event.watched", "Watched part"),
    ("taste.event.abandoned", "Stopped early"),
    ("taste.event.favorited", "Favorite"),
    ("taste.event.rated", "Rated {n}/10"),
    ("taste.event.dwelled", "Looked at it"),
    // Erasing
    ("taste.erase.open", "Erase recommendation data"),
    ("taste.erase.title", "Erase recommendation data?"),
    (
        "taste.erase.text",
        "Your server's watch history and watched marks stay as they are.",
    ),
    ("taste.erase.profile", "Erase for {name}"),
    (
        "taste.erase.profile_detail",
        "Everything recorded for this profile on this device",
    ),
    ("taste.erase.device", "Erase for everyone on this device"),
    (
        "taste.erase.device_detail",
        "Every profile, including ones signed out of",
    ),
    ("taste.erase.cancel", "Cancel"),
    ("taste.erase.done", "Recommendation data erased"),
];
