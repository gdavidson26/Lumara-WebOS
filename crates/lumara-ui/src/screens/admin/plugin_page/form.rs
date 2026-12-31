//! A form Lumara builds for a plugin's settings, where the plugin's own page
//! can't run (see `lumara_core::admin::plugin_settings` for how).

use std::collections::BTreeMap;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::admin::plugin_settings::{
    Entry, EntryKind, FormSection, PageOutline, PluginConfig, PluginForm as Form, build_form,
};
use serde_json::Value;

use super::super::use_unsaved;
use crate::components::{Button, EmptyState};
use crate::controls::{ChoiceField, ChoiceOption, NumberField, SaveBar, SwitchRow, TagListField};
use crate::focus::TextField;
use crate::form::FormFactor;
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::{Connection, use_connection};

type Values = BTreeMap<String, Value>;

/// What came of reading a plugin's settings.
#[derive(Clone, PartialEq)]
enum State {
    Loading,
    /// The plugin saves no settings.
    Nothing,
    Failed,
    Loaded(Form),
}

/// Reads the page (as text, never run) and the saved settings.
async fn load(conn: Connection, plugin: &str, page: Option<&str>) -> Option<(Form, PluginConfig)> {
    let server = conn.server()?;
    let admin = server.plugin_settings()?;
    let config = match admin.plugin_config(plugin).await {
        Ok(c) => c,
        Err(CoreError::Unsupported { .. }) => return Some(Default::default()),
        Err(_) => return None,
    };
    let mut outline = PageOutline::default();
    let mut scripts = String::new();
    // Without the page the settings still show, under their own names.
    if let Some(page) = page
        && let Ok(html) = admin.page_text(page).await
        && let Some(read) = lumara_platform::plugin_page::outline(&html)
    {
        outline = serde_json::from_str(&read).unwrap_or_default();
        scripts = outline.script.clone();
        for name in &outline.scripts {
            if let Ok(text) = admin.page_text(name).await {
                scripts.push('\n');
                scripts.push_str(&text);
            }
        }
    }
    Some((build_form(&outline, &scripts, &config), config))
}

/// The generated form.
#[component]
pub(super) fn PluginForm(
    plugin: String,
    /// The plugin's name: a heading that only repeats it is left out.
    name: String,
    page: Option<String>,
) -> Element {
    let conn = use_connection();
    let app = crate::state::use_app();
    let mut state = use_signal(|| State::Loading);
    // What's saved, and what's on screen. Secrets are only in `draft` once
    // something was typed; `secrets` remembers which ones are set.
    let mut saved = use_signal(Values::new);
    let mut draft = use_signal(Values::new);
    let mut secrets = use_signal(Vec::<String>::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<(&'static str, bool)>);
    let mut save = use_signal(|| false);
    let mut take = move |form: &Form, config: &PluginConfig| {
        let values = form.values(config);
        draft.set(values.clone());
        saved.set(values);
        secrets.set(
            form.entries()
                .filter(|e| e.kind == EntryKind::Secret)
                .filter(|e| {
                    config
                        .get(&e.key)
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty())
                })
                .map(|e| e.key.clone())
                .collect(),
        );
    };
    let (id, from) = (plugin.clone(), page.clone());
    use_hook(move || {
        spawn(async move {
            match load(conn, &id, from.as_deref()).await {
                None => state.set(State::Failed),
                Some((form, _)) if form.is_empty() && form.left_out.is_empty() => {
                    state.set(State::Nothing);
                }
                Some((form, config)) => {
                    take(&form, &config);
                    state.set(State::Loaded(form));
                }
            }
        });
    });
    let id = plugin.clone();
    use_effect(move || {
        if !save() {
            return;
        }
        save.set(false);
        busy.set(true);
        message.set(None);
        let id = id.clone();
        spawn(async move {
            let edits: Values = draft
                .peek()
                .iter()
                .filter(|(k, v)| saved.peek().get(*k) != Some(*v))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let done = async {
                let server = conn.server()?;
                let admin = server.plugin_settings()?;
                // Whatever changed meanwhile stays; only what was edited here
                // is replaced.
                let now = admin.plugin_config(&id).await.ok()?.with(&edits);
                admin.save_plugin_config(&id, &now).await.ok()?;
                Some(now)
            }
            .await;
            match (done, &*state.peek()) {
                (Some(config), State::Loaded(form)) => {
                    take(form, &config);
                    message.set(Some(("plugin.saved", true)));
                }
                _ => message.set(Some(("plugin.save_failed", false))),
            }
            busy.set(false);
        });
    });
    let dirty = *draft.read() != *saved.read();
    use_unsaved(dirty);
    let set = Callback::new(move |(key, value): (String, Value)| {
        message.set(None);
        draft.write().insert(key, value);
    });
    let forget = Callback::new(move |key: String| {
        draft.write().remove(&key);
    });
    let form = match state() {
        State::Loading => return rsx! { crate::fault::screens::Loading {} },
        State::Failed => {
            return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
        }
        State::Nothing => {
            return rsx! {
                EmptyState { icon: Icon::Settings, title: t("plugin.nothing").to_string(), text: t("plugin.nothing_help").to_string() }
            };
        }
        State::Loaded(form) => form,
    };
    let left_out = (!form.left_out.is_empty())
        .then(|| t("plugin.left_out").replace("{list}", &form.left_out.join(", ")));
    let intro = if app.form() == FormFactor::Tv {
        "plugin.form_intro_tv"
    } else {
        "plugin.form_intro"
    };
    let sections: Vec<FormSection> = form
        .sections
        .iter()
        .cloned()
        .chain((!form.other.is_empty()).then(|| FormSection {
            title: if form.sections.is_empty() {
                String::new()
            } else {
                t("plugin.other").to_string()
            },
            entries: form.other.clone(),
        }))
        .collect();
    let plain = |s: &str| {
        s.to_lowercase()
            .replace("settings", "")
            .replace(|c: char| !c.is_alphanumeric(), "")
    };
    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor lm-plugin-form",
            p { class: "lm-setting-help lm-plugin-intro", "{t(intro)}" }
            if let Some((key, ok)) = message() {
                p { class: if ok { "lm-hint" } else { "lm-form-error" }, role: if ok { "status" } else { "alert" }, "{t(key)}" }
            }
            for (i, section) in sections.into_iter().enumerate() {
                section { key: "{i}", class: "lm-admin-user-section",
                    if !section.title.is_empty() && plain(&section.title) != plain(&name) { h2 { class: "lm-row-title", "{section.title}" } }
                    for e in section.entries {
                        EntryField { key: "{e.key}", entry: e.clone(), value: draft.read().get(&e.key).cloned(),
                            is_set: secrets.read().contains(&e.key), onset: set, onforget: forget }
                    }
                }
            }
            if let Some(text) = left_out { p { class: "lm-setting-help lm-plugin-left-out", "{text}" } }
            if dirty {
                SaveBar { id: "plugin-form", busy: busy(), onsave: move |_| save.set(true),
                    ondiscard: move |_| { let back = saved.peek().clone(); draft.set(back); } }
            }
        }
    }
}

/// One setting. Values keep the JSON type the plugin saved them with.
#[component]
fn EntryField(
    entry: Entry,
    /// What's on screen; `None` for a secret nobody typed into.
    value: Option<Value>,
    /// A secret has a value on the server.
    is_set: bool,
    onset: Callback<(String, Value)>,
    onforget: Callback<String>,
) -> Element {
    let Entry {
        key,
        label,
        help,
        kind,
    } = entry;
    let id = format!("plugin-set-{key}");
    let help = (!help.is_empty()).then_some(help);
    let text = value.as_ref().map(as_text).unwrap_or_default();
    let k = key.clone();
    match kind {
        EntryKind::Switch => rsx! {
            SwitchRow { id, label, help, on: value == Some(Value::Bool(true)),
                onchange: move |on| onset.call((k.clone(), Value::Bool(on))) }
        },
        EntryKind::Number { min, max, decimals } => rsx! {
            NumberField { id, label, help, min, max, decimals, value: value.as_ref().and_then(Value::as_f64).unwrap_or_default(),
                onchange: move |n: f64| onset.call((k.clone(), number(n, decimals))) }
        },
        EntryKind::Choice(options) => {
            let was = value.clone();
            rsx! {
                ChoiceField { id, label, help, fallback: text.clone(), value: text,
                    options: options.into_iter().map(|(v, l)| ChoiceOption::new(v, l)).collect::<Vec<_>>(),
                    onchange: move |v: String| onset.call((k.clone(), like(was.as_ref(), v))) }
            }
        }
        EntryKind::List => {
            let tags: Vec<String> = value
                .as_ref()
                .and_then(Value::as_array)
                .map(|a| a.iter().map(as_text).collect())
                .unwrap_or_default();
            rsx! {
                TagListField { id, label, help, tags,
                    onchange: move |l: Vec<String>| onset.call((k.clone(), Value::from(l))) }
            }
        }
        EntryKind::Text => rsx! {
            div { class: "lm-setting lm-setting-static lm-plugin-text",
                TextField { id, label, value: text, oninput: move |v: String| onset.call((k.clone(), Value::String(v))) }
                if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
            }
        },
        EntryKind::Secret => {
            let (clear, undo) = (key.clone(), key);
            let cleared = value == Some(Value::String(String::new()));
            let hint = if is_set && !cleared {
                "plugin.secret_set"
            } else {
                "plugin.secret_none"
            };
            rsx! {
                div { class: "lm-setting lm-setting-static lm-plugin-text",
                    TextField { id: id.clone(), label: label.clone(), kind: "password".to_string(), autocomplete: "new-password".to_string(),
                        value: text, placeholder: t(hint).to_string(),
                        // Emptied again: back to what's saved, not to nothing.
                        oninput: move |v: String| if v.is_empty() { onforget.call(undo.clone()) } else { onset.call((k.clone(), Value::String(v))) } }
                    if is_set && !cleared {
                        Button { id: format!("{id}-clear"), label: t("plugin.secret_clear").to_string(),
                            aria_label: t("plugin.secret_clear_named").replace("{name}", &label),
                            onactivate: move |_| onset.call((clear.clone(), Value::String(String::new()))) }
                    }
                    if let Some(h) = help { div { class: "lm-setting-help", "{h}" } }
                }
            }
        }
    }
}

/// A value as a field shows it.
fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Whole numbers stay whole: a plugin's `int` refuses "5.0".
fn number(n: f64, decimals: bool) -> Value {
    if decimals && n.fract() != 0.0 {
        Value::from(n)
    } else {
        Value::from(n as i64)
    }
}

/// A picked option in the type the plugin saved the last one with: lists give
/// text, but some plugins keep numbers behind them.
fn like(was: Option<&Value>, picked: String) -> Value {
    match was {
        Some(Value::Number(_)) => picked
            .parse::<f64>()
            .map_or(Value::String(picked), |n| number(n, true)),
        Some(Value::Bool(_)) => Value::Bool(picked.eq_ignore_ascii_case("true")),
        _ => Value::String(picked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_keep_their_type() {
        assert_eq!(number(5.0, true), json!(5));
        assert_eq!(number(0.5, true), json!(0.5));
        assert_eq!(like(Some(&json!(3)), "4".into()), json!(4));
        assert_eq!(like(Some(&json!(false)), "true".into()), json!(true));
        assert_eq!(like(Some(&json!("a")), "4".into()), json!("4"));
    }
}
