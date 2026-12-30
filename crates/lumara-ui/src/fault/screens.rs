//! The failure screens: the connection banner, the full "can't reach the
//! server" screen, the "sign in again" sheet and the loading line that says
//! when the server is slow. Each one says what happened, what Lumara is doing
//! about it, and offers one obvious next step.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::health::Reach;
use lumara_core::model::ServerInfo;
use url::Url;

use super::use_health;
use crate::app::{Route, use_initial_focus};
use crate::components::Button;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::session::{PendingServer, use_connection};

/// After this long, a loading line adds "Still waiting for the server".
pub const SLOW_AFTER: Duration = Duration::from_secs(3);
/// After this long, it also offers to try again.
pub const STUCK_AFTER: Duration = Duration::from_secs(20);

/// The active server's display name (falls back to "your server").
fn server_name() -> String {
    use_connection()
        .active
        .read()
        .as_ref()
        .map(|a| a.server_name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| t("fault.your_server").to_string())
}

/// "Trying again in 4 s." or "Trying again now."
pub fn retry_line(retry_in: Option<u64>) -> String {
    match retry_in {
        Some(n) => t("fault.retry_in").replace("{n}", &n.to_string()),
        None => t("fault.retrying").to_string(),
    }
}

/// The slim bar over the current screen while the network or the server is
/// gone. What's on screen stays; it reloads by itself when the server is back.
#[component]
pub fn ReachBanner() -> Element {
    let health = use_health();
    let reach = *health.reach.read();
    if reach != Reach::Unreachable || health.is_quiet() || *health.full_screen.read() {
        return rsx! {};
    }
    let online = *health.online.read();
    let text = if online {
        t("fault.unreachable_banner").replace("{server}", &server_name())
    } else {
        t("fault.offline_banner").to_string()
    };
    rsx! {
        div { class: "lm-notice lm-fault-banner", role: "status",
            span { class: "lm-notice-icon", IconView { icon: Icon::Info } }
            span { class: "lm-notice-text",
                "{text}"
                // The countdown is for the eye: read aloud every second it
                // would talk over everything else.
                if online { span { "aria-live": "off", " {retry_line(*health.retry_in.read())}" } }
            }
            if online {
                Focusable { id: "fault-try-now", class: "lm-notice-action", label: t("fault.try_now").to_string(),
                    onactivate: move |_| health.try_now(),
                    "{t(\"fault.try_now\")}"
                }
            }
        }
    }
}

/// The heading for a lost connection: the server is gone, or this device is.
pub fn lost_title(online: bool) -> String {
    if online {
        t("fault.down_title").replace("{server}", &server_name())
    } else {
        t("fault.offline_title").to_string()
    }
}

/// Full screen when the server has been out of reach for a while (or never
/// answered since Lumara started), in place of screens that would only fail.
#[component]
pub fn ServerDown() -> Element {
    let health = use_health();
    let nav = navigator();
    use_initial_focus("fault-retry");
    let online = *health.online.read();
    let title = lost_title(online);
    let body = t(if online {
        "fault.down_body"
    } else {
        "fault.offline_body"
    });
    rsx! {
        section { class: "lm-form lm-glass lm-locked", role: "alert",
            h1 { class: "lm-ellipsis", "{title}" }
            p { class: "lm-form-intro", "{body}" }
            p { class: "lm-hint", "aria-live": "off", "{retry_line(*health.retry_in.read())}" }
            div { class: "lm-form-actions",
                Button { id: "fault-retry", primary: true, label: t("fault.try_again").to_string(),
                    onactivate: move |_| health.try_now() }
                Button { id: "fault-accounts", label: t("fault.switch_account").to_string(),
                    onactivate: move |_| { nav.push(Route::Accounts {}); } }
            }
        }
    }
}

/// Context for the sign-in panels: they're signing someone back in, so the
/// name is known and success stays on the current screen.
#[derive(Clone, PartialEq)]
pub struct SignInAgainFor(pub String);

/// The sheet shown when the server no longer accepts this device's sign-in.
/// The screen the person was on stays the route, so signing in again brings
/// them straight back to it.
#[component]
pub fn SignInAgain() -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let active = conn.active.read().clone();
    let user = active
        .as_ref()
        .map(|a| a.user_name.clone())
        .unwrap_or_default();
    use_context_provider(|| SignInAgainFor(user));
    crate::screens::signin::use_remember_choice();
    // On a TV, Quick Connect first (no typing a password with a remote),
    // as on the sign-in screen.
    let tv = crate::state::use_app().platform().is_tv();
    let mut qc = use_signal(move || tv);
    use_initial_focus(if tv {
        "fault-expired-method"
    } else {
        "signin-password"
    });
    // The sign-in panels work on the "pending" server: point it at this one.
    let pending_account = active.clone();
    use_hook(move || {
        let Some(pending_account) = pending_account else {
            return;
        };
        if let Ok(url) = Url::parse(&pending_account.server_url) {
            conn.pending.set(Some(PendingServer {
                url,
                info: ServerInfo {
                    id: pending_account.server_id.clone(),
                    name: pending_account.server_name.clone(),
                    version: String::new(),
                    product: String::new(),
                },
                profiles: Vec::new(),
                look: Default::default(),
            }));
        }
    });
    let Some(account) = active else {
        return rsx! {};
    };
    let server = if account.server_name.is_empty() {
        t("fault.your_server").to_string()
    } else {
        account.server_name.clone()
    };
    rsx! {
        section { class: "lm-form lm-glass lm-locked", role: "alert",
            p { class: "lm-form-kicker lm-ellipsis", "{server} · {account.user_name}" }
            h1 { "{t(\"fault.expired_title\")}" }
            p { class: "lm-form-intro", "{t(\"fault.expired_body\")}" }
            if qc() {
                crate::screens::signin::QuickConnectPanel {}
            } else {
                crate::screens::signin::PasswordPanel {}
            }
            crate::screens::signin::RememberSwitch {}
            div { class: "lm-form-actions",
                Button { id: "fault-expired-method",
                    label: if qc() { t("signin.password_method").to_string() } else { t("signin.quick_connect").to_string() },
                    onactivate: move |_| { let now = !*qc.peek(); qc.set(now); } }
                Button { id: "fault-accounts", label: t("fault.switch_account").to_string(),
                    onactivate: move |_| { nav.push(Route::Accounts {}); } }
            }
        }
    }
}

/// A loading line that doesn't spin forever: after a few seconds it says the
/// server is slow, and after a while it offers to load the screen again.
/// Inside a dialog pass `retry: false` (reloading the screen would close it,
/// and the button would sit outside the dialog's focus scope).
#[component]
pub fn Loading(
    #[props(default)] text: Option<String>,
    #[props(default = true)] retry: bool,
) -> Element {
    let health = use_health();
    let mut stage = use_signal(|| 0u8);
    // Several loading lines can be on one screen; focus ids must be unique.
    let reload_id = use_hook(|| {
        thread_local!(static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        format!(
            "fault-reload-{}",
            NEXT.with(|n| {
                n.set(n.get() + 1);
                n.get()
            })
        )
    });
    use_future(move || async move {
        crate::time::sleep(SLOW_AFTER).await;
        stage.set(1);
        crate::time::sleep(STUCK_AFTER - SLOW_AFTER).await;
        stage.set(2);
    });
    let text = text.unwrap_or_else(|| t("common.loading").to_string());
    // While the server is unreachable the banner already says so.
    let down = *health.reach.read() == Reach::Unreachable;
    rsx! {
        div { class: "lm-loading", role: "status",
            span { "{text}" }
            if stage() >= 1 && !down {
                span { class: "lm-loading-slow", "{t(\"fault.slow\")}" }
            }
            if retry && stage() >= 2 && !down {
                div { class: "lm-form-actions",
                    Button { id: reload_id.clone(), label: t("fault.try_again").to_string(),
                        onactivate: move |_| health.reload_screen() }
                }
            }
        }
    }
}
