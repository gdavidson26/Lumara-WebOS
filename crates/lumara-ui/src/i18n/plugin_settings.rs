//! Strings for a plugin's settings opened inside Lumara, and for the Companion
//! plugin's own settings. Same writing rules as the main catalog (CLAUDE.md
//! §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    // Any plugin's settings
    ("plugin.settings", "Plugin settings"),
    ("plugin.open_dashboard", "Open in Jellyfin"),
    ("plugin.not_found", "This plugin has no settings"),
    (
        "plugin.not_found_help",
        "It may have been removed or turned off, or the server hasn't restarted since it was installed.",
    ),
    ("plugin.frame_title", "{name} settings"),
    ("plugin.saved", "Saved"),
    (
        "plugin.save_failed",
        "The server didn't save this. Check what you typed and try again.",
    ),
    ("plugin.nothing", "No settings to show here"),
    (
        "plugin.nothing_help",
        "This plugin draws its own settings page. Open it from a computer or phone, in Lumara Web or the Jellyfin dashboard.",
    ),
    (
        "plugin.left_out",
        "Only on the plugin's own page: {list}. Open it from a computer or phone.",
    ),
    (
        "plugin.form_intro",
        "The settings this plugin keeps on the server.",
    ),
    (
        "plugin.form_intro_tv",
        "The settings this plugin keeps on the server, laid out for a remote.",
    ),
    ("plugin.other", "Other settings"),
    ("plugin.secret_set", "Saved. Type to replace it"),
    ("plugin.secret_none", "Not set"),
    ("plugin.secret_clear", "Clear"),
    ("plugin.secret_clear_named", "Clear {name}"),
    // The Companion plugin: its menu
    ("companion.web", "Web app"),
    ("companion.look", "Sign-in look"),
    ("companion.services", "Linked services"),
    ("companion.rules", "Requests and calendar"),
    ("companion.maintenance", "Maintenance"),
    // Web app
    (
        "companion.web_intro",
        "What people see when they open the server's address in a browser. The standard app always stays at /web/?stock=1.",
    ),
    ("companion.mode_off", "Standard app only"),
    ("companion.mode_off_help", "Nothing changes for anyone."),
    ("companion.mode_side", "Side by side"),
    (
        "companion.mode_side_help",
        "The standard app opens first. Lumara is at /Lumara/Web/.",
    ),
    ("companion.mode_replace", "Lumara first"),
    (
        "companion.mode_replace_help",
        "Lumara opens first, and anyone can switch back to the standard app.",
    ),
    (
        "companion.stock_button",
        "Lumara button in the standard app",
    ),
    (
        "companion.stock_button_help",
        "Adds a button to the standard app's header that opens Lumara.",
    ),
    // Sign-in look
    (
        "companion.look_intro",
        "How this server appears on Lumara's sign-in screens.",
    ),
    ("companion.preview", "Preview of the sign-in screen"),
    ("companion.brand_name", "Server name"),
    ("companion.brand_message", "Message"),
    ("companion.brand_message_example", "Ask Sam for an account."),
    ("companion.brand_color", "Accent color"),
    (
        "companion.brand_color_help",
        "For people who haven't picked a color of their own.",
    ),
    ("companion.logo", "Logo"),
    ("companion.logo_help", "PNG, JPEG or WebP, up to 512 KB."),
    ("companion.banner", "Background picture"),
    (
        "companion.banner_help",
        "PNG, JPEG or WebP, up to 2 MB. 1920 by 1080 works best.",
    ),
    ("companion.picture_choose", "Choose a picture"),
    ("companion.picture_remove", "Remove"),
    (
        "companion.picture_too_big",
        "That picture is too big. Choose a smaller one.",
    ),
    (
        "companion.picture_failed",
        "The picture couldn't be added. Use a PNG, JPEG or WebP file.",
    ),
    (
        "companion.picture_elsewhere",
        "Add one from Lumara Web on a computer or phone.",
    ),
    // Linked services
    (
        "companion.services_intro",
        "The server talks to these for everyone. Addresses and keys are encrypted there and never sent to a TV, phone or browser.",
    ),
    ("companion.group_requests", "Requests and the calendar"),
    ("companion.group_watching", "Viewing statistics"),
    ("companion.group_ratings", "Ratings and awards"),
    ("companion.group_downloads", "Downloads and subtitles"),
    ("companion.group_other", "Other"),
    ("companion.linked", "Linked"),
    ("companion.not_linked", "Not linked"),
    (
        "companion.use.seerr",
        "Requests, discovery, problem reports and the watchlist. Its key is in Seerr under Settings > General.",
    ),
    (
        "companion.use.radarr",
        "Film releases on the calendar, downloads, and tools for admins on each film.",
    ),
    (
        "companion.use.sonarr",
        "Episodes on the calendar, downloads, and tools for admins on each show.",
    ),
    (
        "companion.use.lidarr",
        "Albums on the calendar, and their downloads.",
    ),
    ("companion.use.shoko", "Anime episodes on the calendar."),
    (
        "companion.use.jellystat",
        "Viewing history in Server > Now playing: who watches, what they watch, and how it plays. Create a key in Jellystat under Settings > API Keys.",
    ),
    (
        "companion.use.mdblist",
        "Ratings from IMDb, Rotten Tomatoes, Metacritic and others.",
    ),
    ("companion.use.tmdb", "TMDB ratings, and lists for Home."),
    (
        "companion.use.omdb",
        "Awards, plus ratings when MDBList isn't linked.",
    ),
    (
        "companion.use.qbittorrent",
        "Download speed, and downloads the other apps don't know about. Uses its web login.",
    ),
    (
        "companion.use.sabnzbd",
        "Download speed, and downloads the other apps don't know about.",
    ),
    (
        "companion.use.bazarr",
        "Missing subtitles and subtitle searches on each title, for admins.",
    ),
    (
        "companion.use.prowlarr",
        "Shows in Server > Apps when an indexer stops working.",
    ),
    ("companion.address", "Address"),
    ("companion.user_name", "User name"),
    ("companion.password", "Password"),
    ("companion.api_key", "API key"),
    ("companion.link_address", "Address to open it in a browser"),
    ("companion.optional", "Optional"),
    (
        "companion.key_safe",
        "Kept encrypted on the server. Lumara can't show it again.",
    ),
    (
        "companion.bad_address",
        "Start the address with http:// or https://.",
    ),
    ("companion.link", "Link"),
    ("companion.save_test", "Save and test"),
    ("companion.test", "Test"),
    ("companion.done", "Done"),
    ("companion.works", "{name} answered. It's ready to use."),
    (
        "companion.no_answer",
        "{name} didn't answer. Check that the address can be reached from the server.",
    ),
    ("companion.unlink", "Unlink"),
    ("companion.unlink_title", "Unlink {name}?"),
    (
        "companion.unlink_body",
        "The server forgets its address and key, and what it provides disappears from Lumara. The service itself doesn't change.",
    ),
    // Requests and the calendar
    ("companion.auto_requests", "Automatic requests"),
    (
        "companion.auto_requests_help",
        "Made in Seerr as the person who watched, so their own limits apply. Anyone can turn this off for themselves.",
    ),
    (
        "companion.auto_season",
        "Request the next season when someone finishes a show",
    ),
    (
        "companion.auto_film",
        "Request the next film when someone finishes one in a collection",
    ),
    (
        "companion.auto_film_help",
        "Only films that are already out and aren't in the library or requested.",
    ),
    ("companion.calendar", "Calendar"),
    ("companion.calendar_everyone", "Everyone sees the calendar"),
    (
        "companion.calendar_everyone_help",
        "When off, only admins do. Parental limits apply either way.",
    ),
    ("companion.tags", "Tags"),
    (
        "companion.tags_copy",
        "Copy tags from Sonarr, Radarr and Lidarr every night",
    ),
    (
        "companion.tags_copy_help",
        "They're added to the matching titles in Jellyfin. Tags you added yourself aren't touched.",
    ),
    ("companion.tag_prefix", "Start copied tags with"),
    (
        "companion.tag_prefix_help",
        "How Lumara tells the copied tags from yours.",
    ),
    (
        "companion.tag_prefix_empty",
        "Copied tags need something to start with.",
    ),
    // Maintenance
    (
        "companion.maintenance_intro",
        "Lumara apps show the notice as a banner, with a countdown before it starts.",
    ),
    ("companion.maintenance_on", "Show the notice"),
    ("companion.maintenance_message", "Message"),
    (
        "companion.maintenance_example",
        "Updating the server, back by 11 pm.",
    ),
    ("companion.starts", "Starts"),
    ("companion.starts_now", "Right away"),
    ("companion.ends", "Ends"),
    ("companion.ends_never", "When you turn it off"),
    (
        "companion.maintenance_backwards",
        "It has to end after it starts.",
    ),
    ("companion.announce", "Countdown starts"),
    ("companion.announce_none", "No countdown"),
    ("companion.minutes_15", "15 minutes before"),
    ("companion.hours_1", "1 hour before"),
    ("companion.hours_3", "3 hours before"),
    ("companion.days_1", "1 day before"),
    ("companion.days_3", "3 days before"),
    ("companion.in_15", "In 15 minutes"),
    ("companion.in_30", "In 30 minutes"),
    ("companion.in_60", "In 1 hour"),
    ("companion.in_120", "In 2 hours"),
    ("companion.in_240", "In 4 hours"),
    ("companion.in_480", "In 8 hours"),
    ("companion.lock_out", "Only admins can watch while it's on"),
    (
        "companion.lock_out_help",
        "Everyone else can sign in and read the notice, but not browse or play.",
    ),
];
