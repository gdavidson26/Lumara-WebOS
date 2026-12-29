//! Strings for errors (`CoreError::message_key`) and the failure screens:
//! the connection banner, "can't reach the server", "sign in again" and the
//! slow-server line. Same writing rules as the main catalog (CLAUDE.md §12a):
//! say what happened and what to do, never blame the person.

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    // Errors (one per CoreError variant)
    (
        "error.egress_blocked",
        "Lumara blocked a request to an address that isn't one of your servers.",
    ),
    (
        "error.invalid_address",
        "That doesn't look like a server address. Try something like 192.168.1.20:8096 or jellyfin.example.com.",
    ),
    (
        "error.insecure_transport",
        "This server isn't on your home network, so it needs an https:// address to keep your sign-in private.",
    ),
    (
        "error.network",
        "Couldn't reach the server. Check the address and that the server is running.",
    ),
    (
        "error.http",
        "The server answered with an error ({status}).",
    ),
    ("error.unauthorized", "Wrong user name or password."),
    (
        "error.session_expired",
        "Your sign-in on this server has ended. Sign in again to carry on.",
    ),
    (
        "error.forbidden",
        "Your account isn't allowed to do that on this server.",
    ),
    (
        "error.decode",
        "The server sent a reply Lumara couldn't read.",
    ),
    (
        "error.unsupported_server",
        "This server isn't a supported Jellyfin version (10.11 or newer).",
    ),
    (
        "error.quick_connect_disabled",
        "Quick Connect is turned off on this server. Ask the admin to turn it on, or sign in with a password.",
    ),
    (
        "error.playback_no_stream",
        "The server couldn't find a way to play this on this device.",
    ),
    (
        "error.playback_busy",
        "The server is busy converting other videos. Try again in a minute.",
    ),
    ("error.playback", "The server couldn't start playback."),
    (
        "error.invalid_setting",
        "That value isn't allowed for this setting.",
    ),
    (
        "error.no_companion",
        "This needs the Lumara Companion plugin on your server.",
    ),
    ("error.unsupported", "This isn't available on this device."),
    // Connection banner and full screen
    ("fault.your_server", "your server"),
    ("fault.unreachable_banner", "Can't reach {server}."),
    ("fault.retry_in", "Trying again in {n} s."),
    ("fault.retrying", "Trying again now."),
    (
        "fault.offline_banner",
        "This device is offline. Lumara will carry on when the connection is back.",
    ),
    ("fault.try_now", "Try now"),
    ("fault.try_again", "Try again"),
    ("fault.switch_account", "Switch account"),
    ("fault.down_title", "Can't reach {server}"),
    (
        "fault.down_body",
        "The server isn't answering. It may be restarting, turned off, or on a network this device can't see.",
    ),
    ("fault.offline_title", "This device is offline"),
    (
        "fault.offline_body",
        "Check the network connection. Lumara connects again as soon as it's back.",
    ),
    // Sign in again
    ("fault.expired_title", "Sign in again"),
    (
        "fault.expired_body",
        "The server no longer accepts this device's sign-in. That happens after signing out everywhere, when an admin removes this device, or after a password change. You'll be back where you were.",
    ),
    // Slow server
    ("fault.slow", "Still waiting for the server."),
];
