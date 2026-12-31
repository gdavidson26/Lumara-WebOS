//! Strings for the app chrome, connecting to a server and signing in. Same writing rules as the main
//! catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    // App chrome
    ("app.name", "Lumara"),
    ("nav.home", "Home"),
    ("nav.settings", "Settings"),
    ("nav.search", "Search"),
    ("nav.main", "Main"),
    ("nav.library", "Library"),
    ("nav.random", "Random"),
    ("nav.library.none", "This profile has no libraries."),
    (
        "nav.library.failed",
        "The libraries didn't load. Close this and try again.",
    ),
    ("nav.admin", "Server"),
    ("common.loading", "Loading"),
    ("common.back", "Back"),
    ("common.unavailable", "not available yet"),
    // Home
    ("home.restoring", "Signing you back in"),
    ("home.more_info", "More info"),
    // Connect
    ("connect.title", "Connect to your server"),
    ("connect.body", "Enter the address of your Jellyfin server."),
    ("connect.address", "Server address"),
    (
        "connect.hint",
        "Usually an IP address and port at home, or an https address.",
    ),
    ("connect.continue", "Continue"),
    ("connect.checking", "Checking"),
    ("connect.hosted_title", "Connecting to your server"),
    ("connect.retry", "Try again"),
    ("hosted.standard_app", "Use the standard Jellyfin app"),
    // Choosing a server and a person
    ("entry.servers_title", "Choose a server"),
    ("entry.connecting", "Connecting to {server}"),
    ("entry.remove_server", "Remove {server}"),
    ("entry.remove_title", "Remove {server}?"),
    (
        "entry.remove_body",
        "This device forgets the address and every sign-in saved for it, with their recommendations. Nothing changes on the server.",
    ),
    ("entry.remove", "Remove"),
    ("entry.who_title", "Who's watching?"),
    ("entry.someone_else", "Someone else"),
    ("entry.change_server", "Change server"),
    ("entry.edit_profiles", "Hide or show profiles"),
    ("entry.edit_title", "Choose who's shown here"),
    (
        "entry.edit_help",
        "Select a profile to hide it on this device, or to show it again. Anyone hidden can still sign in with Someone else.",
    ),
    ("entry.hidden", "Hidden"),
    ("entry.hidden_label", "{name}, hidden"),
    ("entry.edit_done", "Done"),
    (
        "entry.edit_not_saved",
        "This device couldn't save that. The profiles will be back next time.",
    ),
    ("entry.signin_as", "Sign in as {name}"),
    ("entry.use_password", "Use password"),
    ("entry.use_quick_connect", "Use Quick Connect"),
    // Sign in
    ("signin.title", "Sign in"),
    ("signin.quick_connect", "Quick Connect"),
    ("signin.password_method", "Password"),
    (
        "signin.qc_body",
        "On a phone or computer that's signed in to Jellyfin, open Quick Connect in your user settings and enter this code.",
    ),
    (
        "signin.qc_as",
        "On a phone or computer that's signed in to Jellyfin as {name}, open Quick Connect in the user settings and enter this code.",
    ),
    (
        "signin.qc_waiting",
        "Waiting for approval. This screen moves on by itself.",
    ),
    ("signin.new_code", "New code"),
    ("signin.scan_title", "Scan with your phone"),
    (
        "signin.scan_body",
        "It opens your server's web page with the code filled in. This device signs in as whoever approves it there.",
    ),
    (
        "signin.scan_as",
        "It opens your server's web page with the code filled in. Approve it there as {name}.",
    ),
    ("signin.other_title", "{actual} approved the code"),
    (
        "signin.other_body",
        "The phone or computer you used is signed in as {actual}. To sign in as {name} here, switch to {name} on it first, then use a new code.",
    ),
    ("signin.other_continue", "Continue as {actual}"),
    (
        "signin.qr_label",
        "QR code that opens Quick Connect in Jellyfin",
    ),
    ("signin.or_code", "Or enter this code"),
    (
        "signin.where_code",
        "In Lumara it's under Accounts. In Jellyfin, open Quick Connect in your user settings.",
    ),
    ("signin.user", "User name"),
    ("signin.password", "Password"),
    ("signin.submit", "Sign in"),
    ("signin.signing_in", "Signing in"),
    ("signin.remember", "Keep me signed in on this device"),
    ("privacy.saved_signins_title", "Saved sign-ins"),
    (
        "privacy.saved_signins_one",
        "1 sign-in is saved unencrypted in this browser, because this page doesn't use HTTPS.",
    ),
    (
        "privacy.saved_signins_many",
        "{n} sign-ins are saved unencrypted in this browser, because this page doesn't use HTTPS.",
    ),
    ("privacy.forget_signins", "Forget saved sign-ins"),
    (
        "privacy.forget_signins_done",
        "Saved sign-ins forgotten. You'll sign in again next time.",
    ),
    (
        "signin.remember_help",
        "Your sign-in is saved unencrypted in this browser, because this page doesn't use HTTPS.",
    ),
    (
        "signin.not_persistent",
        "This page isn't using a secure connection, so Lumara won't keep you signed in after you close it.",
    ),
];
