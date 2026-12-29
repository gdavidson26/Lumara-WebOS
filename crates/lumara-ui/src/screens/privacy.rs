//! Settings > Privacy, below the generated toggles: sign-ins saved without
//! encryption (plain-http pages only), what the on-device taste engine has
//! learned, the titles it has recorded (each can be forgotten),
//! and erasing it, for this profile or for everyone on the device.
//!
//! Everything shown here comes from this device's own storage; nothing is
//! fetched to build it (the privacy policy, §8, promises that the person can
//! see exactly what was recorded).

use dioxus::prelude::*;
use lumara_taste::{Affinity, EventKind, Facet, HistoryEntry};

use crate::components::{Button, Dialog, DialogAction};
use crate::i18n::t;
use crate::icons::Icon;
use crate::state::use_app;
use crate::taste::{enabled, use_taste};

/// Liked features listed per facet.
const PER_FACET: usize = 6;
/// Recorded titles shown before "Show all".
const HISTORY_SHOWN: usize = 8;

/// What an erase choice in the dialog removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Erase {
    Profile,
    Device,
}

/// "12 Oct 2026" (in the device's format) for Unix seconds (UTC date: precise
/// enough for "since").
fn short_date(unix: i64) -> String {
    crate::time::date_text(
        unix.div_euclid(86_400),
        crate::time::DateStyle::DayMonthYear,
    )
}

/// "Finished · Rated 8/10" for a title's events (each kind once, newest
/// first; looks at the page only when nothing else happened).
fn events_line(h: &HistoryEntry) -> String {
    let mut parts: Vec<String> = Vec::new();
    for e in &h.events {
        let text = match e {
            EventKind::Finished => t("taste.event.finished").to_string(),
            EventKind::Watched => t("taste.event.watched").to_string(),
            EventKind::Abandoned => t("taste.event.abandoned").to_string(),
            EventKind::Favorited => t("taste.event.favorited").to_string(),
            EventKind::Rated { score } => t("taste.event.rated").replace("{n}", &score.to_string()),
            EventKind::Dwelled => t("taste.event.dwelled").to_string(),
        };
        if !parts.contains(&text) {
            parts.push(text);
        }
    }
    if parts.len() > 1 {
        let looked = t("taste.event.dwelled");
        parts.retain(|p| p != looked);
    }
    parts.join(" \u{00b7} ")
}

fn facet_label(f: Facet) -> &'static str {
    match f {
        Facet::Genre => t("taste.facet.genre"),
        Facet::Tag => t("taste.facet.tag"),
        Facet::Person => t("taste.facet.person"),
        Facet::Studio => t("taste.facet.studio"),
        Facet::Decade => t("taste.facet.decade"),
    }
}

/// Sign-ins saved unencrypted on this device ("Keep me signed in" on a
/// plain-http page), with a button that deletes them all. Hidden when there
/// are none, which is always the case on https.
#[component]
pub fn SavedSignIns() -> Element {
    let conn = crate::session::use_connection();
    let actions = crate::item_actions::use_item_actions();
    // Bumped after forgetting, so the count re-reads.
    let mut revision = use_signal(|| 0u32);
    let _ = revision();
    let count = conn.unencrypted_sign_ins();
    if count == 0 {
        return rsx! {};
    }
    let text = crate::i18n::count(
        count,
        "privacy.saved_signins_one",
        "privacy.saved_signins_many",
    );
    rsx! {
        section { class: "lm-title-list", "aria-label": "{t(\"privacy.saved_signins_title\")}",
            h4 { class: "lm-setting-label", "{t(\"privacy.saved_signins_title\")}" }
            p { class: "lm-setting-help", "{text}" }
            Button { id: "privacy-forget-signins", label: t("privacy.forget_signins").to_string(), danger: true,
                onactivate: move |_| {
                    conn.forget_unencrypted_sign_ins();
                    revision += 1;
                    actions.flash(t("privacy.forget_signins_done").to_string());
                } }
        }
    }
}

/// The taste profile block in Settings > Privacy.
#[component]
pub fn TasteProfile() -> Element {
    let state = use_app();
    let taste = use_taste();
    let actions = crate::item_actions::use_item_actions();
    let mut confirm = use_signal(|| false);
    let mut show_all = use_signal(|| false);

    let on = enabled(&state);
    let paused = state.flag("privacy.taste_paused", false);
    let profile = taste.profile.read().clone();
    let aff = Affinity::of(&profile, crate::time::now_unix());
    let history = profile.history();
    let known = history
        .iter()
        .filter(|h| h.events.iter().any(|e| *e != EventKind::Dwelled))
        .count();
    let summary = crate::i18n::count(
        known,
        "taste.learned.summary_one",
        "taste.learned.summary_many",
    );
    let since = profile
        .since()
        .map(|s| t("taste.learned.since").replace("{date}", &short_date(s)));
    let liked: Vec<(Facet, Vec<(String, f64)>)> = Facet::ALL
        .iter()
        .map(|f| (*f, aff.top(*f, PER_FACET)))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let skipped: Vec<String> = [Facet::Genre, Facet::Tag]
        .iter()
        .flat_map(|f| aff.bottom(*f, 3))
        .map(|(l, _)| l)
        .collect();
    let total = history.len();
    let shown: Vec<HistoryEntry> = if show_all() {
        history
    } else {
        history.into_iter().take(HISTORY_SHOWN).collect()
    };
    let status = if !on {
        Some(t("taste.learned.off"))
    } else if paused {
        Some(t("taste.learned.paused"))
    } else {
        None
    };
    let person = taste.person.read().clone();
    // Used by both choices in the dialog, so a (Copy) Callback.
    let erase = Callback::new(move |which: Erase| {
        match which {
            Erase::Profile => taste.erase_profile(),
            Erase::Device => taste.erase_device(),
        }
        confirm.set(false);
        show_all.set(false);
        actions.flash(t("taste.erase.done").to_string());
    });

    rsx! {
        section { class: "lm-title-list lm-taste", "aria-label": "{t(\"taste.learned.title\")}",
            h4 { class: "lm-setting-label", "{t(\"taste.learned.title\")}" }
            if let Some(s) = status { p { class: "lm-setting-note", role: "status", "{s}" } }
            if profile.is_empty() {
                p { class: "lm-hint", "{t(\"taste.learned.empty\")}" }
            } else {
                p { class: "lm-setting-help",
                    "{summary}"
                    if let Some(s) = since { " {s}" }
                }
                if !liked.is_empty() {
                    dl { class: "lm-taste-facets",
                        for (facet, values) in liked {
                            div { key: "{facet.id()}", class: "lm-taste-facet",
                                dt { class: "lm-taste-facet-name", "{facet_label(facet)}" }
                                dd { class: "lm-taste-chips",
                                    for (label, _) in values {
                                        span { key: "{label}", class: "lm-taste-chip", "{label}" }
                                    }
                                }
                            }
                        }
                        if !skipped.is_empty() {
                            div { class: "lm-taste-facet",
                                dt { class: "lm-taste-facet-name", "{t(\"taste.learned.skip\")}" }
                                dd { class: "lm-taste-chips",
                                    for label in skipped {
                                        span { key: "{label}", class: "lm-taste-chip lm-taste-chip-skip", "{label}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if total > 0 {
            section { class: "lm-title-list", "aria-label": "{t(\"taste.history.title\")}",
                h4 { class: "lm-setting-label", "{t(\"taste.history.title\")}" }
                p { class: "lm-setting-help", "{t(\"taste.history.help\")}" }
                for h in shown {
                    {
                        let id = h.title.id.clone();
                        let line = events_line(&h);
                        let when = short_date(h.last);
                        let forget_label = t("taste.history.forget_label").replace("{title}", &h.title.name);
                        rsx! {
                            div { key: "{id}", class: "lm-title-list-row",
                                span { class: "lm-title-list-name",
                                    "{h.title.name}"
                                    span { class: "lm-taste-history-detail", "{line} \u{00b7} {when}" }
                                }
                                Button { id: format!("taste-forget-{id}"), label: t("taste.history.forget").to_string(),
                                    aria_label: forget_label,
                                    onactivate: move |_| taste.forget(&id) }
                            }
                        }
                    }
                }
                if !show_all() && total > HISTORY_SHOWN {
                    div { class: "lm-form-actions",
                        Button { id: "taste-history-all", label: t("taste.history.more").replace("{n}", &total.to_string()),
                            onactivate: move |_| show_all.set(true) }
                    }
                }
            }
        }
        // One entry point, right-aligned under the Forget buttons: the
        // spatial focus engine moves Up/Down within a column, so a button
        // off to the left would jump past the whole list on a remote.
        div { class: "lm-title-list lm-taste-erase",
            Button { id: "taste-erase", label: t("taste.erase.open").to_string(), danger: true,
                onactivate: move |_| confirm.set(true) }
        }
        if confirm() {
            Dialog { scope: "taste-erase".to_string(), title: t("taste.erase.title").to_string(),
                initial: "taste-erase-cancel".to_string(),
                onclose: move |_| confirm.set(false),
                p { class: "lm-dialog-text", "{t(\"taste.erase.text\")}" }
                div { role: "menu",
                    // Nothing recorded for this profile: only the device-wide choice.
                    if !profile.is_empty() {
                        DialogAction { id: "taste-erase-profile", group: "taste-erase".to_string(), icon: Icon::Trash, danger: true,
                            label: t("taste.erase.profile").replace("{name}", &person),
                            detail: t("taste.erase.profile_detail").to_string(),
                            onactivate: move |_| erase.call(Erase::Profile) }
                    }
                    DialogAction { id: "taste-erase-device", group: "taste-erase".to_string(), icon: Icon::Trash, danger: true,
                        label: t("taste.erase.device").to_string(),
                        detail: t("taste.erase.device_detail").to_string(),
                        onactivate: move |_| erase.call(Erase::Device) }
                }
                div { class: "lm-form-actions",
                    Button { id: "taste-erase-cancel", group: "taste-erase".to_string(), label: t("taste.erase.cancel").to_string(),
                        onactivate: move |_| confirm.set(false) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_taste::{Title, TitleKind};

    fn entry(events: Vec<EventKind>) -> HistoryEntry {
        HistoryEntry {
            title: Title {
                id: "a".into(),
                name: "A".into(),
                kind: TitleKind::Film,
                genres: Vec::new(),
                people: Vec::new(),
                studios: Vec::new(),
                tags: Vec::new(),
                year: None,
                runtime: None,
            },
            last: 0,
            events,
        }
    }

    #[test]
    fn events_line_dedups_and_drops_looks() {
        let h = entry(vec![
            EventKind::Rated { score: 8 },
            EventKind::Finished,
            EventKind::Finished,
            EventKind::Dwelled,
        ]);
        assert_eq!(events_line(&h), "Rated 8/10 \u{00b7} Finished");
        assert_eq!(
            events_line(&entry(vec![EventKind::Dwelled])),
            "Looked at it"
        );
    }

    #[test]
    fn short_date_reads_day_month_year() {
        // 2026-10-12 00:00 UTC.
        assert_eq!(short_date(1_791_763_200), "12 Oct 2026");
    }
}
