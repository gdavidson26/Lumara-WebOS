//! The admin's maintenance notice (Companion plugin): a slim banner above
//! every screen with a countdown before it starts, and, when the admin keeps
//! everyone but admins out, a full-screen explanation instead of screens that
//! would only fail. The plugin enforces the lockout on the server; this just
//! says what's going on.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::companion::MaintenanceNotice;

use crate::companion::use_companion;
use crate::components::Button;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::time::{local_when, minutes_until};

/// The banner line for a notice, or `None` when there's nothing to show.
/// `mins` is the countdown when known (web), so it can be tested natively.
pub fn banner_text(n: &MaintenanceNotice, mins: Option<i64>) -> Option<String> {
    let line = if n.is_scheduled() {
        let at = n.starts_utc.as_deref().map(local_when).unwrap_or_default();
        match mins {
            Some(m) if m <= 1 => t("notice.scheduled_soon").to_string(),
            Some(m) => t("notice.scheduled")
                .replace("{at}", &at)
                .replace("{mins}", &m.to_string()),
            None => t("notice.scheduled")
                .replace("{at}", &at)
                .replace(", in {mins} min", ""),
        }
    } else if n.is_active() {
        match n.ends_utc.as_deref() {
            Some(end) => t("notice.active_until").replace("{at}", &local_when(end)),
            None => t("notice.active").to_string(),
        }
    } else {
        return None;
    };
    Some(if n.message.is_empty() {
        line
    } else {
        format!("{line} {}", n.message)
    })
}

/// Slim banner shown above the screens while a notice is scheduled or active.
/// It can be hidden for the session; a changed notice shows again.
#[component]
pub fn MaintenanceBanner() -> Element {
    let companion = use_companion();
    let mut dismissed = use_signal(|| None::<MaintenanceNotice>);
    // Re-render every 30 s so the countdown stays right.
    let mut tick = use_signal(|| 0u32);
    use_future(move || async move {
        loop {
            crate::time::sleep(Duration::from_secs(30)).await;
            tick += 1;
        }
    });
    let _ = tick();
    let Some(notice) = companion
        .info
        .read()
        .as_ref()
        .map(|i| i.maintenance.clone())
    else {
        return rsx! {};
    };
    if dismissed.read().as_ref() == Some(&notice) {
        return rsx! {};
    }
    let mins = notice.starts_utc.as_deref().and_then(minutes_until);
    let Some(text) = banner_text(&notice, mins) else {
        return rsx! {};
    };
    rsx! {
        div { class: "lm-notice", role: "status",
            span { class: "lm-notice-icon", IconView { icon: Icon::Info } }
            span { class: "lm-notice-text", "{text}" }
            Focusable { id: "notice-dismiss", class: "lm-chip-remove", label: t("notice.dismiss").to_string(),
                onactivate: move |_| dismissed.set(Some(notice.clone())),
                IconView { icon: Icon::Close }
            }
        }
    }
}

/// Full-screen notice while only admins may use the server.
#[component]
pub fn LockedOut() -> Element {
    let companion = use_companion();
    crate::app::use_initial_focus("notice-check");
    let notice = companion
        .info
        .read()
        .as_ref()
        .map(|i| i.maintenance.clone())
        .unwrap_or_default();
    let until = notice
        .ends_utc
        .as_deref()
        .map(|e| t("notice.locked_until").replace("{at}", &local_when(e)));
    rsx! {
        section { class: "lm-form lm-glass lm-locked", role: "alert",
            h1 { "{t(\"notice.locked_title\")}" }
            p { class: "lm-form-intro", "{t(\"notice.locked_body\")}" }
            if !notice.message.is_empty() { p { class: "lm-form-intro", "{notice.message}" } }
            if let Some(u) = until { p { class: "lm-hint", "{u}" } }
            div { class: "lm-form-actions",
                Button { id: "notice-check", primary: true, label: t("notice.check_again").to_string(),
                    onactivate: move |_| companion.refresh_info() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(state: &str, msg: &str, start: Option<&str>, end: Option<&str>) -> MaintenanceNotice {
        MaintenanceNotice {
            state: state.into(),
            message: msg.into(),
            starts_utc: start.map(Into::into),
            ends_utc: end.map(Into::into),
            lock_out: false,
        }
    }

    #[test]
    fn banner_wording() {
        assert_eq!(banner_text(&n("None", "", None, None), None), None);
        assert_eq!(
            banner_text(&n("Active", "Disk swap.", None, None), None).as_deref(),
            Some("Server maintenance is on. Disk swap.")
        );
        assert_eq!(
            banner_text(&n("Active", "", None, Some("2026-10-12T23:00:00Z")), None).as_deref(),
            Some("Server maintenance until 12 Oct 23:00.")
        );
        assert_eq!(
            banner_text(
                &n("Scheduled", "", Some("2026-10-12T22:00:00Z"), None),
                Some(25)
            )
            .as_deref(),
            Some("Server maintenance starts at 12 Oct 22:00, in 25 min.")
        );
        assert_eq!(
            banner_text(
                &n("Scheduled", "", Some("2026-10-12T22:00:00Z"), None),
                None
            )
            .as_deref(),
            Some("Server maintenance starts at 12 Oct 22:00.")
        );
        assert_eq!(
            banner_text(&n("Scheduled", "", Some("x"), None), Some(1)).as_deref(),
            Some("Server maintenance starts in under a minute.")
        );
    }
}
