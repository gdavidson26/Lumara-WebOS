//! # Settings of other plugins (admins)
//!
//! Jellyfin plugins bring their settings as a web page for the standard
//! dashboard. In a browser that Lumara is hosted in, the Companion plugin runs
//! that page inside Lumara. Everywhere else (TVs, or a server without a recent
//! Companion plugin) no page of someone else's may run, so Lumara builds its own
//! form instead, from two things it can read safely:
//!
//! - the plugin's saved configuration (`/Plugins/{id}/Configuration`), a JSON
//!   object: its keys, types and values are what can be set;
//! - the page's HTML, read without running it ([`PageField`]): labels, help
//!   texts, sections, the options of lists, number ranges.
//!
//! [`build_form`] matches one to the other. Pages don't say which input belongs
//! to which key, so it follows what they have in common: the page's script
//! usually has both on one line (`config.MaxItems = view.querySelector('#txtMaxItems').value`),
//! and the names are nearly always the same apart from a prefix. A key that
//! matches nothing still shows, under its own name ([`PluginForm::other`]);
//! what a simple form can't edit (lists of objects, lists the page fills in
//! itself) is named in [`PluginForm::left_out`] so nobody wonders where it is.
//!
//! **Saving changes only what was edited.** The configuration is read again
//! right before saving and the edited keys are set in it ([`PluginConfig::with`]),
//! because the server replaces the whole document.
//!
//! **Secrets stay hidden.** Passwords and keys show as set or not, never their
//! value, and `Debug` of the configuration prints key names only.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::http::BoxFuture;
use crate::{CoreError, CoreResult};

/// Longest help text shown (some pages put whole manuals there).
const MAX_HELP: usize = 320;
/// Whole numbers without a range: what the plugins' `int` can hold.
const INT_RANGE: (f64, f64) = (i32::MIN as f64, i32::MAX as f64);

/// What the plugin settings screen needs from a server.
pub trait PluginSettingsAdmin {
    /// A page or script a plugin added to the dashboard, as text.
    fn page_text<'a>(&'a self, name: &'a str) -> BoxFuture<'a, CoreResult<String>>;
    /// A plugin's saved configuration.
    fn plugin_config<'a>(&'a self, plugin_id: &'a str) -> BoxFuture<'a, CoreResult<PluginConfig>>;
    /// Replaces a plugin's configuration.
    fn save_plugin_config<'a>(
        &'a self,
        plugin_id: &'a str,
        config: &'a PluginConfig,
    ) -> BoxFuture<'a, CoreResult<()>>;
    /// The sign-in a plugin's own page works with, `None` when signed out.
    fn page_session(&self) -> Option<PageSession>;
}

/// What a plugin's page gets to talk to the server with: the same things the
/// standard dashboard gives it. Only ever handed to the frame that Lumara
/// opened on its own origin.
#[derive(Clone, PartialEq, Eq)]
pub struct PageSession {
    /// Access token (secret).
    pub token: String,
    /// The signed-in admin.
    pub user_id: String,
    /// Server id.
    pub server_id: String,
    /// App name sent with every request.
    pub client: String,
    /// Device name sent with every request.
    pub device: String,
    /// Device id the token was issued to.
    pub device_id: String,
    /// App version.
    pub version: String,
}

impl fmt::Debug for PageSession {
    /// Never prints the token.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PageSession")
            .field("user_id", &self.user_id)
            .field("token", &"[redacted]")
            .finish_non_exhaustive()
    }
}

/// A plugin's configuration: a JSON object with whatever keys it likes.
#[derive(Clone, Default, PartialEq)]
pub struct PluginConfig(Map<String, Value>);

impl fmt::Debug for PluginConfig {
    /// Key names only: any value can be a password.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl PluginConfig {
    /// From the server's answer.
    pub fn parse(text: &str) -> CoreResult<Self> {
        serde_json::from_str(text)
            .map(Self)
            // The parser's message can quote the document; leave it out.
            .map_err(|_| CoreError::Decode("plugin configuration".into()))
    }

    /// The document to send.
    pub fn to_json(&self) -> String {
        Value::Object(self.0.clone()).to_string()
    }

    /// A key's value.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// The same configuration with `edits` in place. Keys the plugin doesn't
    /// have (any more) are left alone.
    pub fn with(&self, edits: &BTreeMap<String, Value>) -> Self {
        let mut next = self.0.clone();
        for (key, value) in edits {
            if let Some(slot) = next.get_mut(key) {
                *slot = value.clone();
            }
        }
        Self(next)
    }
}

/// An input on a plugin's page, as `lumara_platform::plugin_page` reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PageField {
    /// The heading it's under.
    pub section: String,
    /// Its `id`.
    pub id: String,
    /// Its `name`.
    pub name: String,
    /// The input's type ("checkbox", "number", "password"), "select" or "textarea".
    pub kind: String,
    /// Its label.
    pub label: String,
    /// The text under it.
    pub help: String,
    /// `min`, as written.
    pub min: String,
    /// `max`, as written.
    pub max: String,
    /// `step`, as written.
    pub step: String,
    /// A select's options: value and text.
    pub options: Vec<(String, String)>,
}

/// Everything read from a plugin's page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PageOutline {
    /// Its inputs, in order.
    pub fields: Vec<PageField>,
    /// The scripts written in the page itself.
    pub script: String,
    /// Names of the script pages it loads (see [`PluginSettingsAdmin::page_text`]).
    pub scripts: Vec<String>,
}

/// How a setting is edited.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryKind {
    /// On or off.
    Switch,
    /// A number in a range.
    Number {
        /// Smallest allowed.
        min: f64,
        /// Largest allowed.
        max: f64,
        /// Fractions are fine.
        decimals: bool,
    },
    /// One line of text.
    Text,
    /// A password or key: written, never shown.
    Secret,
    /// One of these (value, text).
    Choice(Vec<(String, String)>),
    /// A list of words.
    List,
}

/// One setting of the generated form.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The configuration key.
    pub key: String,
    /// What it's called.
    pub label: String,
    /// What the page says about it ("" = nothing).
    pub help: String,
    /// How it's edited.
    pub kind: EntryKind,
}

/// The settings under one heading.
#[derive(Debug, Clone, PartialEq)]
pub struct FormSection {
    /// The heading ("" = the settings before any heading).
    pub title: String,
    /// Its settings, in the page's order.
    pub entries: Vec<Entry>,
}

/// A form for a plugin's configuration.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginForm {
    /// The settings its page has too.
    pub sections: Vec<FormSection>,
    /// Simple settings the page doesn't have, or not under a name that matches.
    pub other: Vec<Entry>,
    /// What only the plugin's own page can edit, by name.
    pub left_out: Vec<String>,
}

impl PluginForm {
    /// Nothing here can be edited.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.other.is_empty()
    }

    /// Every setting.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.sections
            .iter()
            .flat_map(|s| s.entries.iter())
            .chain(self.other.iter())
    }

    /// The values the form starts from. Secrets are left out, so an untouched
    /// one is never sent back.
    pub fn values(&self, config: &PluginConfig) -> BTreeMap<String, Value> {
        self.entries()
            .filter(|e| e.kind != EntryKind::Secret)
            .filter_map(|e| Some((e.key.clone(), config.get(&e.key)?.clone())))
            .collect()
    }
}

/// Letters and digits only, lower case: "txt_Max-Items" -> "txtmaxitems".
fn plain(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// What pages put in front of an input's name.
const PREFIXES: &[&str] = &[
    "txt", "chk", "checkbox", "select", "sel", "num", "number", "input", "opt", "option", "cb",
    "text", "ddl", "range",
];

/// The names an id may stand for: itself, and without its prefix.
fn names_of(id: &str) -> Vec<String> {
    let whole = plain(id);
    let mut names = vec![whole.clone()];
    for p in PREFIXES {
        if let Some(rest) = whole.strip_prefix(p)
            && rest.len() >= 2
        {
            names.push(rest.to_string());
        }
    }
    names
}

/// Every name in `statement` that follows one of `openers` (matched without
/// regard to case).
fn names_after(statement: &str, openers: &[&str]) -> BTreeSet<String> {
    let lower = statement.to_ascii_lowercase();
    openers
        .iter()
        .flat_map(|opener| {
            lower
                .match_indices(opener)
                .map(|(at, found)| at + found.len())
        })
        .map(|from| {
            statement[from..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// Pairs of configuration key and input id that a script has in one statement.
/// A statement with more than one of either says nothing certain.
fn script_pairs(script: &str) -> Vec<(String, String)> {
    const HOLDERS: &[&str] = &["config.", "configuration.", "cfg.", "settings.", "options."];
    const LOOKUPS: &[&str] = &["'#", "\"#", "`#", "getelementbyid('", "getelementbyid(\""];
    let only = |mut names: BTreeSet<String>| {
        let first = names.pop_first();
        first.filter(|_| names.is_empty())
    };
    script
        .split(['\n', ';'])
        .filter_map(|statement| {
            let mut keys = names_after(statement, HOLDERS);
            // `config.then(…)` is a call: configuration keys start with a capital.
            keys.retain(|k| k.starts_with(|c: char| c.is_ascii_uppercase()));
            Some((only(keys)?, only(names_after(statement, LOOKUPS))?))
        })
        .collect()
}

/// "MaxCastMembers" -> "Max cast members", "EnableSSL" -> "Enable SSL".
fn readable(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let mut words: Vec<String> = Vec::new();
    for (i, c) in chars.iter().enumerate() {
        if matches!(c, '_' | '-' | ' ') {
            continue;
        }
        let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
        let starts = match i.checked_sub(1).map(|p| chars[p]) {
            None | Some('_' | '-' | ' ') => true,
            Some(p) => {
                (c.is_ascii_uppercase() && (!p.is_ascii_uppercase() || next_lower))
                    || (c.is_ascii_digit() && p.is_ascii_lowercase())
            }
        };
        match words.last_mut() {
            Some(w) if !starts => w.push(*c),
            _ => words.push(c.to_string()),
        }
    }
    let acronym = |w: &str| w.len() > 1 && !w.chars().any(|c| c.is_ascii_lowercase());
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            if i == 0 || acronym(w) {
                w.clone()
            } else {
                w.to_ascii_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A page's text on one line, or nothing when the dashboard would have had to
/// translate it first (`${LabelUser}`).
fn one_line(text: &str) -> String {
    if text.contains("${") {
        return String::new();
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A label or heading: one line without its trailing colon.
fn tidy(text: &str) -> String {
    one_line(text).trim_end_matches(':').trim().to_string()
}

/// A help text: one line, cut at a word when it's very long.
fn help_text(text: &str) -> String {
    let one = one_line(text);
    if one.chars().count() <= MAX_HELP {
        return one;
    }
    let cut: String = one.chars().take(MAX_HELP).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end_matches([',', '.', ';']))
}

/// Whether a key holds something that must not be shown.
fn is_secret(key: &str, field: Option<&PageField>) -> bool {
    const ENDINGS: &[&str] = &[
        "password",
        "passwd",
        "passphrase",
        "secret",
        "apikey",
        "token",
        "webhookurl",
    ];
    let k = plain(key);
    field.is_some_and(|f| f.kind == "password")
        || ENDINGS.iter().any(|s| k.ends_with(s))
        || k.starts_with("protected")
        // "SubscriberPIN", but not "Spin": the word starts with a capital.
        || key.ends_with("PIN")
        || key.ends_with("Pin")
}

/// Jellyfin's ids: 32 hex characters, with or without dashes.
fn looks_like_id(s: &str) -> bool {
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The number field for `now`, inside the page's range if it has one.
fn number_kind(now: &serde_json::Number, field: Option<&PageField>) -> EntryKind {
    let limit = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let step = field.map(|f| f.step.trim()).unwrap_or_default();
    let value = now.as_f64().unwrap_or_default();
    // A saved value outside the page's range stays allowed.
    EntryKind::Number {
        min: field
            .and_then(|f| limit(&f.min))
            .unwrap_or(INT_RANGE.0)
            .min(value),
        max: field
            .and_then(|f| limit(&f.max))
            .unwrap_or(INT_RANGE.1)
            .max(value),
        decimals: now.as_i64().is_none() || step == "any" || step.contains('.'),
    }
}

/// How `value` can be edited, or `None` when a simple form can't.
fn kind_for(key: &str, value: &Value, field: Option<&PageField>) -> Option<EntryKind> {
    // A list the page fills in while it runs (people, libraries): what's saved
    // is an id nobody could type.
    if field.is_some_and(|f| f.kind == "select" && f.options.len() < 2) {
        return None;
    }
    let choices = field.filter(|f| f.kind == "select").map(|f| {
        f.options
            .iter()
            .map(|(v, l)| {
                let label = tidy(l);
                (v.clone(), if label.is_empty() { v.clone() } else { label })
            })
            .collect::<Vec<_>>()
    });
    match value {
        Value::Bool(_) => Some(EntryKind::Switch),
        Value::Number(n) => match choices {
            // Every option has to be a number, or saving would change its type.
            Some(c) => c
                .iter()
                .all(|(v, _)| v.parse::<f64>().is_ok())
                .then_some(EntryKind::Choice(c)),
            None => Some(number_kind(n, field)),
        },
        Value::String(_) | Value::Null if is_secret(key, field) => Some(EntryKind::Secret),
        Value::String(now) => Some(match choices {
            Some(mut c) => {
                if !c.iter().any(|(v, _)| v == now) {
                    c.insert(0, (now.clone(), now.clone()));
                }
                EntryKind::Choice(c)
            }
            None => EntryKind::Text,
        }),
        // Nothing set yet, and only the page says it's text.
        Value::Null => field
            .is_some_and(|f| matches!(f.kind.as_str(), "" | "text" | "url" | "email" | "textarea"))
            .then_some(EntryKind::Text),
        Value::Array(list) => {
            let words = list.iter().all(Value::is_string);
            // Saved ids of people or libraries are no use as words either.
            let ids = list.iter().filter_map(Value::as_str).any(looks_like_id);
            let typed = field.is_none_or(|f| f.kind != "checkbox" && f.kind != "select");
            let known = field.is_some() || !list.is_empty();
            (words && !ids && typed && known && !is_secret(key, field)).then_some(EntryKind::List)
        }
        Value::Object(_) => None,
    }
}

/// Which configuration key `field` edits, if that can be told.
fn key_of(field: &PageField, pairs: &[(String, String)], config: &PluginConfig) -> Option<String> {
    let by_script = pairs
        .iter()
        .find(|(k, id)| !field.id.is_empty() && *id == field.id && config.get(k).is_some())
        .map(|(k, _)| k.clone());
    let by_name = || {
        [&field.id, &field.name]
            .into_iter()
            .filter(|n| !n.is_empty())
            .flat_map(|n| names_of(n))
            .find_map(|n| config.0.keys().find(|k| plain(k) == n))
            .cloned()
    };
    // "myPluginMaxItems" is MaxItems, as long as only one key fits.
    let by_ending = || {
        let id = plain(&field.id);
        let mut fits = config.0.keys().filter(|k| {
            let k = plain(k);
            k.len() >= 6 && id.ends_with(&k)
        });
        fits.next().filter(|_| fits.next().is_none()).cloned()
    };
    by_script.or_else(by_name).or_else(by_ending)
}

/// Builds the form for `config` from what the plugin's page says about it.
/// `scripts` is the text of the page's scripts, wherever they were.
pub fn build_form(outline: &PageOutline, scripts: &str, config: &PluginConfig) -> PluginForm {
    let pairs = script_pairs(scripts);
    let mut taken = BTreeSet::new();
    let mut form = PluginForm::default();
    for field in &outline.fields {
        let Some(key) = key_of(field, &pairs, config) else {
            continue;
        };
        let Some(value) = config.get(&key) else {
            continue;
        };
        if !taken.insert(key.clone()) {
            continue;
        }
        let label = match tidy(&field.label) {
            l if l.is_empty() => readable(&key),
            l => l,
        };
        let Some(kind) = kind_for(&key, value, Some(field)) else {
            form.left_out.push(label);
            continue;
        };
        let entry = Entry {
            key,
            label,
            help: help_text(&field.help),
            kind,
        };
        let title = tidy(&field.section);
        match form.sections.last_mut() {
            Some(s) if s.title == title => s.entries.push(entry),
            _ => form.sections.push(FormSection {
                title,
                entries: vec![entry],
            }),
        }
    }
    for (key, value) in config.0.iter().filter(|(k, _)| !taken.contains(*k)) {
        match kind_for(key, value, None) {
            Some(kind) => form.other.push(Entry {
                key: key.clone(),
                label: readable(key),
                help: String::new(),
                kind,
            }),
            // An empty list or nothing at all isn't worth a mention.
            None if value.is_null() || value.as_array().is_some_and(Vec::is_empty) => {}
            None => form.left_out.push(readable(key)),
        }
    }
    form
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn config(v: Value) -> PluginConfig {
        PluginConfig::parse(&v.to_string()).unwrap()
    }

    fn field(id: &str, kind: &str, label: &str) -> PageField {
        PageField {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            ..PageField::default()
        }
    }

    fn outline(fields: Vec<PageField>) -> PageOutline {
        PageOutline {
            fields,
            ..PageOutline::default()
        }
    }

    fn entry<'a>(form: &'a PluginForm, key: &str) -> &'a Entry {
        form.entries().find(|e| e.key == key).unwrap()
    }

    #[test]
    fn inputs_find_their_keys_by_name_prefix_and_script() {
        let c = config(json!({
            "MaxItems": 5, "UseSsl": true, "ServerHost": "a", "BlastAliveMessages": false, "RefreshHours": 2
        }));
        let form = build_form(
            &outline(vec![
                field("MaxItems", "number", "Most items:"),
                field("chkUseSsl", "checkbox", "Use a secure connection"),
                field("dlnaAlive", "checkbox", "Announce often"),
                field("myPluginRefreshHours", "number", "Refresh"),
                field("txtServerHost", "text", "${LabelHost}"),
                field("unrelated", "text", "Search"),
            ]),
            "config.BlastAliveMessages = view.querySelector('#dlnaAlive').checked;",
            &c,
        );
        assert_eq!(form.sections.len(), 1);
        let labels: Vec<(&str, &str)> = form
            .entries()
            .map(|e| (e.key.as_str(), e.label.as_str()))
            .collect();
        assert_eq!(
            labels,
            [
                ("MaxItems", "Most items"),
                ("UseSsl", "Use a secure connection"),
                ("BlastAliveMessages", "Announce often"),
                ("RefreshHours", "Refresh"),
                // The dashboard's own translation isn't here: the key's name.
                ("ServerHost", "Server host"),
            ]
        );
        assert!(form.other.is_empty() && form.left_out.is_empty());
    }

    #[test]
    fn a_statement_with_two_keys_proves_nothing() {
        assert_eq!(
            script_pairs("a.val(config.One || config.Two); $('#x')\nconfig.Three = $('#y').val()"),
            [("Three".to_string(), "y".to_string())]
        );
        assert_eq!(
            script_pairs("document.getElementById(\"host-name\").value = config.HostName"),
            [("HostName".to_string(), "host-name".to_string())]
        );
        assert!(script_pairs("config.A = q('#a').value + q('#b').value").is_empty());
        assert!(script_pairs("config.then('#a')").is_empty());
    }

    #[test]
    fn sections_follow_the_page() {
        let c = config(json!({ "A1": true, "B1": true, "B2": false }));
        let mut fields = vec![
            field("A1", "checkbox", "One"),
            field("B1", "checkbox", "Two"),
            field("B2", "checkbox", "Three"),
        ];
        for (f, section) in fields.iter_mut().zip(["First", "Second:", "Second:"]) {
            f.section = section.into();
        }
        let form = build_form(&outline(fields), "", &c);
        let shape: Vec<(&str, usize)> = form
            .sections
            .iter()
            .map(|s| (s.title.as_str(), s.entries.len()))
            .collect();
        assert_eq!(shape, [("First", 1), ("Second", 2)]);
    }

    #[test]
    fn what_a_form_cant_edit_is_named() {
        let c = config(json!({
            "Users": [{ "Id": 1 }], "Library": "f137a2dd21bbc1b99aa5c0f6bf02a805", "Nothing": null,
            "Empty": [], "Folders": ["a", "b"], "PickedIds": ["f137a2dd21bbc1b99aa5c0f6bf02a805"]
        }));
        let form = build_form(
            &outline(vec![field("selectLibrary", "select", "Library to use")]),
            "",
            &c,
        );
        assert_eq!(form.left_out, ["Library to use", "Picked ids", "Users"]);
        assert_eq!(form.other.len(), 1);
        assert_eq!(entry(&form, "Folders").kind, EntryKind::List);
    }

    #[test]
    fn secrets_never_leave_the_configuration() {
        let c = config(json!({ "ApiKey": "hunter2", "Pin": "1234", "User": "sam" }));
        let form = build_form(&outline(vec![field("Pin", "password", "Pin")]), "", &c);
        assert_eq!(entry(&form, "ApiKey").kind, EntryKind::Secret);
        assert_eq!(entry(&form, "Pin").kind, EntryKind::Secret);
        let values = form.values(&c);
        assert_eq!(values.keys().collect::<Vec<_>>(), ["User"]);
        let shown = format!("{c:?} {form:?} {values:?}");
        assert!(!shown.contains("hunter2") && !shown.contains("1234"));
        let broken = PluginConfig::parse("{\"ApiKey\":\"hunter2\"").unwrap_err();
        assert!(!format!("{broken:?}").contains("hunter2"));
    }

    #[test]
    fn numbers_keep_to_the_range_on_the_page() {
        let c = config(json!({ "Days": 40, "Ratio": 0.5, "Free": -1 }));
        let mut days = field("Days", "number", "Days");
        (days.min, days.max) = ("1".into(), "30".into());
        let form = build_form(&outline(vec![days]), "", &c);
        assert_eq!(
            entry(&form, "Days").kind,
            EntryKind::Number {
                min: 1.0,
                max: 40.0,
                decimals: false
            }
        );
        assert!(matches!(
            entry(&form, "Ratio").kind,
            EntryKind::Number { decimals: true, .. }
        ));
        assert!(matches!(entry(&form, "Free").kind, EntryKind::Number { min, .. } if min < -1.0));
    }

    #[test]
    fn a_choice_keeps_a_value_the_page_doesnt_list() {
        let c = config(json!({ "Size": "w92", "Level": 2 }));
        let mut size = field("Size", "select", "Size");
        size.options = vec![
            ("original".into(), "Original".into()),
            ("w45".into(), String::new()),
        ];
        let mut level = field("Level", "select", "Level");
        level.options = vec![("1".into(), "Low".into()), ("2".into(), "High".into())];
        let form = build_form(&outline(vec![size, level]), "", &c);
        let EntryKind::Choice(sizes) = &entry(&form, "Size").kind else {
            panic!("a choice")
        };
        assert_eq!(
            sizes.iter().map(|(v, _)| v.as_str()).collect::<Vec<_>>(),
            ["w92", "original", "w45"]
        );
        assert_eq!(sizes[2].1, "w45");
        assert!(matches!(entry(&form, "Level").kind, EntryKind::Choice(_)));
    }

    #[test]
    fn saving_changes_only_what_was_edited() {
        let c = config(json!({ "A": 1, "Deep": { "x": [1, 2] }, "B": "old" }));
        let edits = BTreeMap::from([
            ("B".to_string(), json!("new")),
            ("Gone".to_string(), json!(true)),
        ]);
        let next: Value = serde_json::from_str(&c.with(&edits).to_json()).unwrap();
        assert_eq!(next, json!({ "A": 1, "Deep": { "x": [1, 2] }, "B": "new" }));
    }

    #[test]
    fn keys_read_as_words() {
        for (key, want) in [
            ("MaxCastMembers", "Max cast members"),
            ("EnableSSL", "Enable SSL"),
            ("LDAPServer", "LDAP server"),
            ("api_key", "api key"),
            ("Top10", "Top 10"),
        ] {
            assert_eq!(readable(key), want);
        }
    }

    #[test]
    fn long_help_ends_at_a_word() {
        let h = help_text(&"many words here, ".repeat(60));
        assert!(h.ends_with('…') && h.chars().count() <= MAX_HELP + 1, "{h}");
        assert_eq!(help_text("  One\n  line. "), "One line.");
    }
}
