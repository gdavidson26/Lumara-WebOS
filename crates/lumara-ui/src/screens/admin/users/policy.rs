//! The user editor's permission sections, all editing one draft
//! [`AccountPolicy`]: account, libraries, playback, features, parental
//! controls and sign-in. Nothing is saved here; the editor's Save button
//! sends the whole draft (see `editor.rs`).
//!
//! Choices whose stored value isn't one of the offered options (set in the
//! standard dashboard, say) show as "Custom" until changed.

use dioxus::prelude::*;
use lumara_core::admin::accounts::{
    AccessSchedule, AccountPolicy, LibraryRef, RatingLevel, Refusal, SYNC_PLAY_LEVELS,
    UNRATED_KINDS,
};

use crate::components::Button;
use crate::controls::{ChoiceField, ChoiceOption, SwitchRow, TagListField};
use crate::i18n::t;

/// Streaming limits offered outside the home network, in Mbit/s (0 = none).
const BITRATES: [i64; 15] = [0, 1, 2, 3, 4, 5, 8, 10, 15, 20, 30, 40, 60, 80, 120];
/// "Devices playing at once" choices (0 = no limit).
const SESSIONS: [i32; 8] = [0, 1, 2, 3, 4, 5, 6, 10];
/// Failed sign-ins before the account locks (-1 = server default, 0 = never).
const LOCKOUTS: [i32; 5] = [-1, 0, 3, 5, 10];

/// What the editor knows about the account being edited, for the switches
/// that could lock people out.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Guards {
    /// Why taking admin away is refused, if it is.
    pub demote: Option<Refusal>,
    /// Why disabling is refused, if it is.
    pub disable: Option<Refusal>,
}

/// Why a risky switch is off-limits, in words.
pub(super) fn refusal_text(r: Refusal) -> &'static str {
    match r {
        Refusal::Yourself => t("admin.user_not_yourself"),
        Refusal::LastAdmin => t("admin.user_last_admin"),
    }
}

/// Every permission section for `draft`.
#[component]
pub(super) fn PolicyForm(
    draft: Signal<Option<AccountPolicy>>,
    libraries: Vec<LibraryRef>,
    levels: Vec<RatingLevel>,
    guards: Guards,
) -> Element {
    let Some(p) = draft() else {
        return rsx! {};
    };
    // Applies `f` to the draft. Copy, so every control can use it.
    let edit = Callback::new(move |f: Box<dyn FnOnce(&mut AccountPolicy)>| {
        draft.with_mut(|d| {
            if let Some(d) = d.as_mut() {
                f(d);
            }
        });
    });
    macro_rules! switch {
        ($id:literal, $label:literal, $help:expr, $field:ident) => {
            rsx! {
                SwitchRow { id: $id, label: t($label).to_string(), on: p.$field, help: $help,
                    onchange: move |v: bool| edit.call(Box::new(move |d| d.$field = v)) }
            }
        };
    }
    let rating_options: Vec<ChoiceOption> =
        std::iter::once(ChoiceOption::new("none", t("admin.no_limit")))
            .chain(
                levels
                    .iter()
                    .map(|l| ChoiceOption::new(l.score.to_string(), level_label(l))),
            )
            .collect();
    let rating_value = p
        .max_parental_rating
        .map(|r| r.to_string())
        .unwrap_or_else(|| "none".into());
    rsx! {
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_account\")}" }
            SwitchRow { id: "user-admin", label: t("admin.user_admin").to_string(), on: p.is_administrator,
                help: t("admin.user_admin_help").to_string(),
                disabled: p.is_administrator && guards.demote.is_some(),
                note: guards.demote.filter(|_| p.is_administrator).map(|r| refusal_text(r).to_string()),
                onchange: move |v: bool| edit.call(Box::new(move |d| d.is_administrator = v)) }
            SwitchRow { id: "user-disabled", label: t("admin.user_disabled").to_string(), on: p.is_disabled,
                help: t("admin.user_disabled_help").to_string(),
                disabled: !p.is_disabled && guards.disable.is_some(),
                note: guards.disable.filter(|_| !p.is_disabled).map(|r| refusal_text(r).to_string()),
                onchange: move |v: bool| edit.call(Box::new(move |d| d.is_disabled = v)) }
            {switch!("user-hidden", "admin.user_hidden", Some(t("admin.user_hidden_help").to_string()), is_hidden)}
            {switch!("user-remote", "admin.user_remote", Some(t("admin.user_remote_help").to_string()), enable_remote_access)}
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_libraries\")}" }
            {switch!("user-all-libraries", "admin.user_all_libraries", Some(t("admin.user_all_libraries_help").to_string()), enable_all_folders)}
            if !p.enable_all_folders {
                if libraries.is_empty() { p { class: "lm-hint", "{t(\"admin.no_libraries\")}" } }
                for lib in libraries.iter().cloned() {
                    SwitchRow { key: "{lib.id}", id: format!("user-library-{}", lib.id), label: lib.name.clone(),
                        on: p.enabled_folders.contains(&lib.id),
                        onchange: move |v: bool| {
                            let id = lib.id.clone();
                            edit.call(Box::new(move |d| {
                                d.enabled_folders.retain(|f| *f != id);
                                if v { d.enabled_folders.push(id); }
                            }))
                        } }
                }
            }
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_playback\")}" }
            {switch!("user-play", "admin.user_play", None::<String>, enable_media_playback)}
            {switch!("user-video-convert", "admin.user_video_convert", Some(t("admin.user_video_convert_help").to_string()), enable_video_playback_transcoding)}
            {switch!("user-audio-convert", "admin.user_audio_convert", None::<String>, enable_audio_playback_transcoding)}
            {switch!("user-remux", "admin.user_remux", Some(t("admin.user_remux_help").to_string()), enable_playback_remuxing)}
            ChoiceField { id: "user-bitrate", label: t("admin.user_bitrate").to_string(), help: t("admin.user_bitrate_help").to_string(),
                options: BITRATES.iter().map(|m| ChoiceOption::new(m.to_string(), bitrate_label(*m))).collect::<Vec<_>>(),
                value: (p.remote_client_bitrate_limit / 1_000_000).to_string(),
                fallback: custom_bitrate(p.remote_client_bitrate_limit),
                onchange: move |v: String| {
                    let mbps: i64 = v.parse().unwrap_or(0);
                    edit.call(Box::new(move |d| d.remote_client_bitrate_limit = mbps * 1_000_000))
                } }
            ChoiceField { id: "user-sessions", label: t("admin.user_sessions").to_string(),
                options: SESSIONS.iter().map(|n| ChoiceOption::new(n.to_string(), sessions_label(*n))).collect::<Vec<_>>(),
                value: p.max_active_sessions.to_string(), fallback: p.max_active_sessions.to_string(),
                onchange: move |v: String| {
                    let n: i32 = v.parse().unwrap_or(0);
                    edit.call(Box::new(move |d| d.max_active_sessions = n))
                } }
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_features\")}" }
            {switch!("user-download", "admin.user_download", None::<String>, enable_content_downloading)}
            {switch!("user-delete-media", "admin.user_delete_media", Some(t("admin.user_delete_media_help").to_string()), enable_content_deletion)}
            {switch!("user-collections", "admin.user_collections", None::<String>, enable_collection_management)}
            {switch!("user-subtitles", "admin.user_subtitles", None::<String>, enable_subtitle_management)}
            {switch!("user-livetv", "admin.user_livetv", None::<String>, enable_live_tv_access)}
            {switch!("user-livetv-manage", "admin.user_livetv_manage", None::<String>, enable_live_tv_management)}
            {switch!("user-control-others", "admin.user_control_others", None::<String>, enable_remote_control_of_other_users)}
            {switch!("user-control-shared", "admin.user_control_shared", None::<String>, enable_shared_device_control)}
            ChoiceField { id: "user-syncplay", label: t("admin.user_syncplay").to_string(),
                options: SYNC_PLAY_LEVELS.iter().map(|l| ChoiceOption::new(*l, t(&format!("admin.syncplay.{l}")))).collect::<Vec<_>>(),
                value: p.sync_play_access.clone(), fallback: t("admin.custom").to_string(),
                onchange: move |v: String| edit.call(Box::new(move |d| d.sync_play_access = v)) }
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_parental\")}" }
            ChoiceField { id: "user-rating", label: t("admin.user_max_rating").to_string(), help: t("admin.user_max_rating_help").to_string(),
                options: rating_options, value: rating_value, fallback: t("admin.custom").to_string(),
                onchange: move |v: String| {
                    let score = v.parse::<i32>().ok();
                    edit.call(Box::new(move |d| d.max_parental_rating = score))
                } }
            div { class: "lm-setting lm-setting-static",
                div { class: "lm-setting-label", "{t(\"admin.user_block_unrated\")}" }
                div { class: "lm-setting-help", "{t(\"admin.user_block_unrated_help\")}" }
                div { class: "lm-choice-pills lm-admin-chips",
                    for kind in UNRATED_KINDS {
                        crate::components::ToggleChip { key: "{kind}", id: format!("user-unrated-{kind}"),
                            label: t(&format!("admin.unrated.{kind}")).to_string(),
                            on: p.block_unrated_items.iter().any(|k| k == kind),
                            onchange: move |v: bool| edit.call(Box::new(move |d| {
                                d.block_unrated_items.retain(|k| k != kind);
                                if v { d.block_unrated_items.push(kind.to_string()); }
                            })) }
                    }
                }
            }
            TagListField { id: "user-blocked-tags", label: t("admin.user_blocked_tags").to_string(),
                help: t("admin.user_blocked_tags_help").to_string(), tags: p.blocked_tags.clone(),
                onchange: move |tags: Vec<String>| edit.call(Box::new(move |d| d.blocked_tags = tags)) }
            TagListField { id: "user-allowed-tags", label: t("admin.user_allowed_tags").to_string(),
                help: t("admin.user_allowed_tags_help").to_string(), tags: p.allowed_tags.clone(),
                onchange: move |tags: Vec<String>| edit.call(Box::new(move |d| d.allowed_tags = tags)) }
            Schedules { list: p.access_schedules.clone(),
                onchange: move |list: Vec<AccessSchedule>| edit.call(Box::new(move |d| d.access_schedules = list)) }
        }
        section { class: "lm-admin-user-section",
            h2 { class: "lm-row-title", "{t(\"admin.user_signin\")}" }
            ChoiceField { id: "user-lockout", label: t("admin.user_lockout").to_string(), help: t("admin.user_lockout_help").to_string(),
                options: LOCKOUTS.iter().map(|n| ChoiceOption::new(n.to_string(), lockout_label(*n))).collect::<Vec<_>>(),
                value: p.login_attempts_before_lockout.to_string(), fallback: p.login_attempts_before_lockout.to_string(),
                onchange: move |v: String| {
                    let n: i32 = v.parse().unwrap_or(-1);
                    edit.call(Box::new(move |d| d.login_attempts_before_lockout = n))
                } }
        }
    }
}

/// When the person may use the server: one line per rule, Remove on each,
/// and a row to add one (day, from, to).
#[component]
fn Schedules(list: Vec<AccessSchedule>, onchange: EventHandler<Vec<AccessSchedule>>) -> Element {
    let mut day = use_signal(|| "Everyday".to_string());
    let mut from = use_signal(|| 7.0f64);
    let mut to = use_signal(|| 21.0f64);
    let hours: Vec<ChoiceOption> = (0..=48)
        .map(|h| ChoiceOption::new(h.to_string(), hour_label(h as f64 / 2.0)))
        .collect();
    let days: Vec<ChoiceOption> = AccessSchedule::DAYS
        .iter()
        .map(|d| ChoiceOption::new(*d, t(&format!("admin.day.{d}"))))
        .collect();
    let add_list = list.clone();
    rsx! {
        div { class: "lm-setting lm-setting-static lm-admin-schedules",
            div { class: "lm-setting-label", "{t(\"admin.user_schedule\")}" }
            div { class: "lm-setting-help", "{t(\"admin.user_schedule_help\")}" }
            for (i, s) in list.iter().enumerate() {
                {
                    let rest: Vec<AccessSchedule> = list.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| x.clone()).collect();
                    let text = format!("{} {}–{}", t(&format!("admin.day.{}", s.day_of_week)), hour_label(s.start_hour), hour_label(s.end_hour));
                    rsx! {
                        div { key: "{i}", class: "lm-admin-schedule-row",
                            span { "{text}" }
                            Button { id: "user-schedule-remove-{i}", label: t("admin.defaults.remove").to_string(),
                                aria_label: t("admin.user_schedule_remove").replace("{rule}", &text),
                                onactivate: move |_| onchange.call(rest.clone()) }
                        }
                    }
                }
            }
        }
        ChoiceField { id: "user-schedule-day", label: t("admin.user_schedule_day").to_string(), options: days,
            value: day(), onchange: move |v: String| day.set(v) }
        ChoiceField { id: "user-schedule-from", label: t("admin.user_schedule_from").to_string(), options: hours.clone(),
            value: ((from() * 2.0) as i32).to_string(), onchange: move |v: String| from.set(v.parse::<f64>().unwrap_or(0.0) / 2.0) }
        ChoiceField { id: "user-schedule-to", label: t("admin.user_schedule_to").to_string(), options: hours,
            value: ((to() * 2.0) as i32).to_string(), onchange: move |v: String| to.set(v.parse::<f64>().unwrap_or(48.0) / 2.0) }
        div { class: "lm-form-actions lm-admin-schedule-add",
            Button { id: "user-schedule-add", label: t("admin.user_schedule_add").to_string(),
                onactivate: move |_| {
                    let mut next = add_list.clone();
                    next.push(AccessSchedule::new(&day.peek(), *from.peek(), *to.peek()));
                    onchange.call(next);
                } }
        }
    }
}

/// "PG-13, 12A" for a rating level; long lists end with "…".
fn level_label(l: &RatingLevel) -> String {
    let shown: Vec<&str> = l.names.iter().take(4).map(String::as_str).collect();
    let more = if l.names.len() > 4 { ", …" } else { "" };
    format!("{}{more}", shown.join(", "))
}

fn bitrate_label(mbps: i64) -> String {
    if mbps == 0 {
        t("admin.no_limit").to_string()
    } else {
        t("admin.mbps").replace("{n}", &mbps.to_string())
    }
}

/// A limit set elsewhere that isn't a whole number of Mbit/s.
fn custom_bitrate(bps: i64) -> String {
    t("admin.mbps").replace("{n}", &crate::i18n::decimal(bps as f64 / 1_000_000.0, 1, 1))
}

fn sessions_label(n: i32) -> String {
    if n == 0 {
        t("admin.no_limit").to_string()
    } else {
        n.to_string()
    }
}

fn lockout_label(n: i32) -> String {
    match n {
        -1 => t("admin.user_lockout_default").to_string(),
        0 => t("admin.user_lockout_never").to_string(),
        n => t("admin.user_lockout_after").replace("{n}", &n.to_string()),
    }
}

/// 7.5 -> "07:30", 24 -> "24:00".
fn hour_label(h: f64) -> String {
    let mins = (h * 60.0).round() as i64;
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hour_labels() {
        assert_eq!(hour_label(0.0), "00:00");
        assert_eq!(hour_label(7.5), "07:30");
        assert_eq!(hour_label(24.0), "24:00");
    }

    #[test]
    fn level_labels_stay_short() {
        let l = RatingLevel {
            score: 13,
            names: ["a", "b", "c", "d", "e"].map(String::from).to_vec(),
        };
        assert_eq!(level_label(&l), "a, b, c, d, …");
    }
}
