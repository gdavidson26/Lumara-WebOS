//! Keyboard shortcut bindings: how a key press is written down and checked.
//!
//! A binding is a string like `k`, `?`, `Shift+n`, `Ctrl+Alt+p` or `F5`:
//! optional modifiers in a fixed order (`Ctrl+Alt+Meta+Shift+`), then a key.
//! The empty string means "not assigned".
//!
//! Rules that keep shortcuts from fighting the app's own navigation:
//! - Arrow keys, Enter, Escape, Tab and Backspace are never bindable: they move
//!   focus, activate, go back or edit text everywhere in Lumara.
//! - Letters are stored lower case. Shift is written out for letters and named
//!   keys (`Shift+n`), but not for symbols, whose shifted form is already the
//!   key itself (`?` is Shift+/ on most layouts and is stored as `?`).

/// Named keys that may be bound (besides single printable characters).
const NAMED: &[&str] = &[
    "Space", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Home",
    "End", "PageUp", "PageDown", "Insert", "Delete",
];

/// Keys reserved for navigation and editing.
const RESERVED: &[&str] = &[
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Enter",
    "Escape",
    "Tab",
    "Backspace",
];

/// Modifiers in the order they're written.
const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Meta", "Shift"];

/// The key part of a binding for a DOM `KeyboardEvent.key`, or `None` if it
/// can't be bound (a modifier on its own, a reserved key, an unknown name).
fn key_part(key: &str) -> Option<String> {
    if key == " " || key == "Spacebar" {
        return Some("Space".into());
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() && !c.is_control() => {
            Some(c.to_lowercase().collect())
        }
        _ if RESERVED.contains(&key) => None,
        _ => NAMED
            .iter()
            .find(|n| n.eq_ignore_ascii_case(key))
            .map(|n| n.to_string()),
    }
}

/// Builds the binding for a key press, or `None` if the press can't be a
/// shortcut. `key` is the DOM `KeyboardEvent.key` value.
pub fn from_press(key: &str, ctrl: bool, alt: bool, meta: bool, shift: bool) -> Option<String> {
    let part = key_part(key)?;
    // Shift only counts where it isn't already part of the character.
    let letter = part.len() == 1 && part.chars().all(|c| c.is_ascii_alphabetic());
    let named = part.len() > 1;
    let shift = shift && (letter || named);
    let mut out = String::new();
    for (on, name) in [
        (ctrl, "Ctrl"),
        (alt, "Alt"),
        (meta, "Meta"),
        (shift, "Shift"),
    ] {
        if on {
            out.push_str(name);
            out.push('+');
        }
    }
    out.push_str(&part);
    Some(out)
}

/// Whether a stored binding is well formed (empty = unassigned is valid).
pub fn is_valid(binding: &str) -> bool {
    if binding.is_empty() {
        return true;
    }
    if binding.len() > 24 {
        return false;
    }
    let (mods, key) = split(binding);
    let mut last = 0;
    if !mods.is_empty() {
        for m in mods.split('+') {
            let Some(pos) = MODIFIERS.iter().position(|x| *x == m) else {
                return false;
            };
            // Strictly increasing: fixed order, no repeats.
            if pos < last {
                return false;
            }
            last = pos + 1;
        }
    }
    key_part(key).is_some_and(|k| k == key)
}

/// Splits a binding into its modifiers and key. "+" can itself be the key
/// (`+`, `Ctrl++`), so it's split from the right with that case first.
fn split(binding: &str) -> (&str, &str) {
    if binding == "+" {
        return ("", "+");
    }
    if let Some(mods) = binding.strip_suffix("++") {
        return (mods, "+");
    }
    binding.rsplit_once('+').unwrap_or(("", binding))
}

/// How a binding is shown to people: `Shift+N`, `Ctrl+K`, `?`, `Space`.
pub fn display(binding: &str) -> String {
    let (mods, key) = split(binding);
    let key = if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        key.to_string()
    };
    if mods.is_empty() {
        key
    } else {
        format!("{mods}+{key}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_become_bindings() {
        assert_eq!(
            from_press("k", false, false, false, false).as_deref(),
            Some("k")
        );
        assert_eq!(
            from_press("K", false, false, false, true).as_deref(),
            Some("Shift+k")
        );
        assert_eq!(
            from_press("?", false, false, false, true).as_deref(),
            Some("?"),
            "symbols carry their shift"
        );
        assert_eq!(
            from_press("+", false, false, false, true).as_deref(),
            Some("+")
        );
        assert_eq!(
            from_press(" ", false, false, false, false).as_deref(),
            Some("Space")
        );
        assert_eq!(
            from_press("p", true, true, false, false).as_deref(),
            Some("Ctrl+Alt+p")
        );
        assert_eq!(
            from_press("F5", false, false, false, true).as_deref(),
            Some("Shift+F5")
        );
    }

    #[test]
    fn reserved_and_bare_modifiers_are_refused() {
        for k in [
            "ArrowLeft",
            "Enter",
            "Escape",
            "Tab",
            "Backspace",
            "Shift",
            "Control",
            "Alt",
            "Meta",
            "Unidentified",
            "Dead",
        ] {
            assert_eq!(from_press(k, false, false, false, false), None, "{k}");
        }
    }

    #[test]
    fn validation() {
        for ok in [
            "",
            "k",
            "?",
            "+",
            "Space",
            "Shift+n",
            "Ctrl+Alt+p",
            "Ctrl++",
            "F12",
            "Shift+F5",
        ] {
            assert!(is_valid(ok), "{ok}");
        }
        for bad in [
            "K",
            "Shift+Ctrl+k",
            "Ctrl+Ctrl+k",
            "Hyper+k",
            "Escape",
            "Ctrl+Enter",
            "space",
            "ab",
            "Shift+",
        ] {
            assert!(!is_valid(bad), "{bad}");
        }
    }

    #[test]
    fn round_trip_through_validation() {
        let combos = [
            ("x", false, true),
            ("/", true, false),
            (" ", false, true),
            ("F2", true, true),
        ];
        for (k, ctrl, shift) in combos {
            let b = from_press(k, ctrl, false, false, shift).unwrap();
            assert!(is_valid(&b), "{b}");
        }
    }

    #[test]
    fn display_labels() {
        assert_eq!(display("Shift+n"), "Shift+N");
        assert_eq!(display("k"), "K");
        assert_eq!(display("Space"), "Space");
        assert_eq!(display("Ctrl++"), "Ctrl++");
        assert_eq!(display("?"), "?");
    }
}
