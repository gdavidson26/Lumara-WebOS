//! # Text catalog (i18n)
//!
//! Every string the UI shows comes from here via [`t`], so translations can be
//! added later without touching screens. English is the only language today.
//!
//! Writing rules for every entry (CLAUDE.md §12a): plain and specific, sentence
//! case, no marketing words, no exclamation marks, no emoji. Help text answers
//! "what happens if I change this?" in one sentence.
//!
//! A missing key renders as "[missing text]", which is ugly on purpose so it
//! gets noticed; unit tests check every settings and row key is present.

use std::sync::OnceLock;

mod accounts;
mod admin;
mod browse;
mod connect;
mod details;
mod errors;
mod home;
mod kids;
mod notices;
mod player;
mod plugin_settings;
#[cfg(feature = "devtools")]
pub mod pseudo;
mod requests;
mod server_config;
mod settings;
mod settings_sync;
mod taste;
mod updates;
mod viewing;

/// Every English catalog, one file per area of the app. Each file's header says
/// what it covers; keep a new string next to the others on its screen.
const CATALOGS: &[&[(&str, &str)]] = &[
    connect::EN,
    details::EN,
    errors::EN,
    player::EN,
    browse::EN,
    home::EN,
    settings::EN,
    requests::EN,
    taste::EN,
    admin::EN,
    accounts::EN,
    server_config::EN,
    plugin_settings::EN,
    settings_sync::EN,
    updates::EN,
    kids::EN,
    notices::EN,
    viewing::EN,
];

/// Every `(key, text)` pair, in catalog order.
fn entries() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    CATALOGS.iter().flat_map(|c| c.iter())
}

/// The catalog as a map, built on first use. A screen looks up dozens of keys
/// per render; searching ~2,000 entries in order for each one is wasted work
/// on a 2020 TV. Keys are unique (tested), so the first entry wins either way.
///
/// Not a `HashMap`: this is built at every start, and std's hash works in 64
/// bits, which LG TVs have to emulate because they run Lumara as JavaScript.
/// The keys are ours, so nobody can pick ones that collide on purpose.
struct Index {
    /// Entries at their hash, or in the next free place after it. The length
    /// is a power of two and at least twice the number of entries.
    slots: Vec<Option<&'static (&'static str, &'static str)>>,
}

impl Index {
    fn new() -> Self {
        let size = (entries().count() * 2).next_power_of_two();
        let mut index = Index {
            slots: vec![None; size],
        };
        for entry in entries() {
            let at = index.place(entry.0);
            index.slots[at].get_or_insert(entry);
        }
        index
    }

    /// Where `name` is, or the free place where it would go.
    fn place(&self, name: &str) -> usize {
        let last = self.slots.len() - 1;
        let mut at = fnv1a(name) as usize & last;
        while self.slots[at].is_some_and(|e| e.0 != name) {
            at = (at + 1) & last;
        }
        at
    }

    fn get(&self, name: &str) -> Option<&'static str> {
        self.slots[self.place(name)].map(|e| e.1)
    }
}

/// 32-bit FNV-1a, <http://www.isthe.com/chongo/tech/comp/fnv/>.
fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(Index::new)
}

/// Looks up `key`. Returns "[missing text]" when the key doesn't exist.
pub fn t(key: &str) -> &'static str {
    let text = index().get(key).unwrap_or("[missing text]");
    // Dev builds only: the pseudo-language for clipping checks (see `pseudo`).
    #[cfg(feature = "devtools")]
    if pseudo::on() {
        return pseudo::of(text);
    }
    text
}

/// `value` with `min` to `max` decimals in the device's number format
/// ("1.5" or "1,5"); English digits off the web. "8", not "8.0", with `min` 0.
pub fn decimal(value: f64, min: u8, max: u8) -> String {
    if let Some(text) = lumara_platform::locale::format_number(value, min, max) {
        return text;
    }
    let mut text = format!("{value:.*}", usize::from(max));
    if text.contains('.') {
        let keep = text.find('.').map_or(0, |dot| dot + 1 + usize::from(min));
        while text.len() > keep && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// A count with the right word: `one` (e.g. "1 title") for exactly one,
/// otherwise `many` with `{n}` replaced ("3 titles", "0 titles").
pub fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        t(one).to_string()
    } else {
        t(many).replace("{n}", &n.to_string())
    }
}

/// Label of a settings section.
pub fn section_label(id: &str) -> &'static str {
    t(&format!("settings.section.{id}"))
}

/// Label of a home row.
pub fn row_label(id: &str) -> &'static str {
    t(&format!("home.row.{id}"))
}

/// Label of an item in the ordered list setting `setting`: a row of Home or a
/// place in the top bar.
pub fn list_label(setting: &str, item: &str) -> &'static str {
    match setting {
        "navigation.places" => t(&format!("nav.{item}")),
        _ => row_label(item),
    }
}

/// Whether `key` exists in the catalog (used by tests and the dev panel).
pub fn has(key: &str) -> bool {
    index().get(key).is_some()
}

#[cfg(test)]
mod tests {
    #[test]
    fn decimals_off_the_web() {
        assert_eq!(super::decimal(8.0, 0, 1), "8");
        assert_eq!(super::decimal(7.46, 0, 1), "7.5");
        assert_eq!(super::decimal(12.0, 1, 1), "12.0");
        assert_eq!(super::decimal(0.94, 1, 1), "0.9");
        assert_eq!(super::decimal(3.0, 0, 2), "3");
    }

    use super::*;
    use lumara_core::settings::{self, SettingKind};

    #[test]
    fn the_index_finds_every_entry_and_nothing_else() {
        for (name, text) in entries() {
            assert_eq!(index().get(name), Some(*text), "{name}");
        }
        for name in ["", "home", "home.row.", "no.such.entry"] {
            assert_eq!(index().get(name), None, "{name}");
        }
    }

    #[test]
    fn every_setting_has_label_help_and_option_text() {
        for d in settings::all() {
            assert!(has(d.label_key), "missing label {}", d.label_key);
            assert!(has(d.help_key), "missing help {}", d.help_key);
            if let SettingKind::Choice(opts) = d.kind {
                for o in opts {
                    assert!(has(o.label_key), "missing option {}", o.label_key);
                }
            }
            if let SettingKind::OrderedList(items) = d.kind {
                for it in items {
                    let prefix = if d.id == "home.rows" {
                        "home.row"
                    } else {
                        "nav"
                    };
                    assert!(
                        has(&format!("{prefix}.{it}")),
                        "missing label {prefix}.{it}"
                    );
                }
            }
        }
        for s in settings::Section::ALL {
            assert!(has(&format!("settings.section.{}", s.id())));
            assert!(has(&format!("settings.section.{}.help", s.id())));
            for g in settings::groups(s) {
                assert!(has(g.label_key), "missing heading {}", g.label_key);
            }
        }
    }

    /// Every `t("...")` key written literally in the UI source exists, so no
    /// screen ever shows "[missing text]".
    #[test]
    fn every_used_key_exists() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut missing = Vec::new();
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap_or_default();
            // Matches t("key") and t(\"key\") (inside rsx strings).
            for (i, _) in src.match_indices("t(") {
                // Only the function `t`, not names ending in t (`text(`).
                let before = src[..i].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &src[i + 2..];
                let rest = rest.strip_prefix('\\').unwrap_or(rest);
                let Some(rest) = rest.strip_prefix('"') else {
                    continue;
                };
                let Some(end) = rest.find(['"', '\\']) else {
                    continue;
                };
                let key = &rest[..end];
                let looks_like_key = key.contains('.')
                    && key.chars().any(|c| c.is_ascii_lowercase())
                    && key.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'
                    });
                if looks_like_key && !has(key) {
                    missing.push(format!("{key} ({})", f.display()));
                }
            }
        }
        assert!(missing.is_empty(), "missing text: {missing:?}");
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<_> = entries().map(|(k, _)| *k).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(n, keys.len());
    }

    /// Guards the writing rules: no AI-sounding filler and no exclamation marks.
    #[test]
    fn copy_follows_writing_rules() {
        let banned = [
            "seamless",
            "elevate",
            "unleash",
            "dive into",
            "delve",
            "robust",
            "cutting-edge",
            "effortless",
            "empower",
            "supercharge",
            "next-level",
            "revolutionize",
            "journey",
            "experience the",
            "!",
            "—",
        ];
        for (k, v) in entries() {
            let lower = v.to_lowercase();
            for b in banned {
                assert!(!lower.contains(b), "{k} contains banned phrase {b:?}");
            }
        }
    }
}
