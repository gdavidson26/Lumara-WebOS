//! Strings for Home rows and the Companion lists in Settings. Same writing rules as the main
//! catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    // Companion lists in Settings
    ("lists.hidden.title", "Hidden titles"),
    (
        "lists.hidden.help",
        "Films and shows you hid don't appear on Home or in your libraries. Search still finds them.",
    ),
    (
        "lists.hidden.empty",
        "Nothing is hidden. Use Hide on a title's page.",
    ),
    ("lists.hidden.remove", "Unhide"),
    ("lists.hidden.resume_only", "Continue watching only"),
    ("lists.hidden.restore", "Put back"),
    ("lists.spoiler.title", "Spoiler Guard"),
    (
        "lists.spoiler.help",
        "For these shows, episodes you haven't watched keep their pictures blurred and their summaries hidden.",
    ),
    (
        "lists.spoiler.empty",
        "No shows are guarded. Turn on Spoiler Guard from a show's page.",
    ),
    ("lists.spoiler.remove", "Turn off"),
    ("lists.untitled", "Untitled"),
    (
        "playback.reason.container",
        "this device can't open this type of file",
    ),
    (
        "playback.reason.video_codec",
        "this device can't decode the video format",
    ),
    (
        "playback.reason.video_profile",
        "the video uses a profile this device can't decode",
    ),
    (
        "playback.reason.resolution",
        "the picture is larger than this screen",
    ),
    (
        "playback.reason.bit_depth",
        "the video is 10-bit or higher and this device decodes 8-bit only",
    ),
    (
        "playback.reason.dynamic_range",
        "it's HDR or Dolby Vision and this screen shows SDR only",
    ),
    (
        "playback.reason.video_other",
        "of the video's frame rate or interlacing",
    ),
    (
        "playback.reason.bitrate",
        "it's above your streaming quality limit",
    ),
    (
        "playback.reason.subtitles",
        "the chosen subtitles have to be drawn into the picture",
    ),
    (
        "playback.reason.audio_codec",
        "this device can't play the audio format",
    ),
    (
        "playback.reason.audio_channels",
        "it has more audio channels than allowed",
    ),
    (
        "playback.reason.audio_other",
        "of the audio's sample rate or bit depth",
    ),
    (
        "playback.reason.unknown",
        "of something the server didn't explain",
    ),
    // Home rows
    ("home.row.continue_watching", "Continue watching"),
    ("home.row.next_up", "Next up"),
    ("home.row.bookmarks", "Bookmarks"),
    ("home.row.watching_now", "Watching now"),
    ("home.row.server_lists", "Lists from your server"),
    ("household.paused", "{name} \u{00b7} paused"),
    ("household.share", "Show what I'm watching"),
    (
        "household.share_help",
        "People on this server see your name and the title in their Watching now row. Your device and address are never shown.",
    ),
    (
        "household.share_failed",
        "Couldn't change that. Try again in a moment.",
    ),
    ("home.bookmark_at", "Bookmark at {t}"),
    ("home.row.recently_added_movies", "Recently added movies"),
    ("home.row.recently_added_shows", "Recently added shows"),
    ("home.row.recently_added_music", "Recently added music"),
    ("home.row.favorites", "Favorites"),
    ("home.row.libraries", "Your libraries"),
    ("home.row.placeholder", "Placeholder card"),
];
