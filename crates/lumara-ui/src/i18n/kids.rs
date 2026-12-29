//! Strings for kid profiles and the device PIN (`crate::kids`,
//! `screens::pin`). Same writing rules as the main catalog (CLAUDE.md §12a).

/// English strings, `(key, text)`.
pub(super) const EN: &[(&str, &str)] = &[
    ("pin.entered", "{n} digits entered"),
    ("pin.keys", "PIN keys"),
    ("pin.delete", "Delete"),
    ("pin.unlock", "Unlock"),
    ("pin.next", "Next"),
    ("pin.save", "Save PIN"),
    ("pin.gate_title", "Enter the PIN"),
    (
        "pin.gate_intro",
        "This is a kid profile. Enter the PIN to open this screen or switch profiles.",
    ),
    (
        "pin.gate_intro_shared",
        "There's a kid profile on this device. Enter the PIN to open this screen.",
    ),
    (
        "pin.profile_intro",
        "There's a kid profile on this device. Enter the PIN to continue as {name}.",
    ),
    (
        "pin.wrong_one",
        "That's not the PIN. 1 more try before a short wait.",
    ),
    (
        "pin.wrong_many",
        "That's not the PIN. {n} more tries before a short wait.",
    ),
    (
        "pin.wait_seconds",
        "Too many tries. Try again in {n} seconds.",
    ),
    ("pin.wait_minute", "Too many tries. Try again in 1 minute."),
    (
        "pin.wait_minutes",
        "Too many tries. Try again in {n} minutes.",
    ),
    ("pin.back_home", "Back to Home"),
    ("pin.other_account", "Sign in with another account"),
    ("pin.set_title", "Set a PIN"),
    ("pin.change_title", "Change the PIN"),
    (
        "pin.set_intro",
        "Choose 4 to 8 digits. The PIN stays on this device.",
    ),
    ("pin.confirm_intro", "Enter the same PIN again."),
    ("pin.mismatch", "Those didn't match. Start again."),
    ("pin.invalid", "Use 4 to 8 digits."),
    (
        "pin.not_saved",
        "This device couldn't save the PIN. Check that the browser allows site storage.",
    ),
    ("kids.profile", "Kid profile on this device"),
    (
        "kids.profile_help",
        "Hides Settings, Discover, Requests and the Server screen, and asks for the PIN before switching profiles or signing out. What can be watched is still set by the parental controls on this account in Jellyfin.",
    ),
    ("kids.change_pin", "Change PIN"),
    ("kids.lock_now", "Lock now"),
    ("kids.not_saved", "Couldn't change that on this device."),
];
