//! The two ways to prove who you are, shared by the sign-in screen and the
//! "sign in again" sheet (`crate::fault::screens::SignInAgain`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::model::{QuickConnectCode, Session};
use lumara_core::server::MediaServer;

use crate::app::go_home;
use crate::components::Button;
use crate::focus::{Focusable, TextField, use_focus};
use crate::i18n::t;
use crate::session::{same_id, use_connection};
use crate::state::use_app;

/// The sign-in screen's "Keep me signed in" choice, shared with its panels.
#[derive(Clone, Copy)]
struct RememberChoice(Signal<bool>);

/// Provides the "Keep me signed in" choice to the sign-in panels below
/// (the sign-in screen and the "sign in again" sheet).
pub(crate) fn use_remember_choice() {
    use_context_provider(|| RememberChoice(Signal::new(false)));
}

/// "Keep me signed in on this device" on plain-http pages, or the note that
/// this device forgets sign-ins, under the sign-in panels.
#[component]
pub(crate) fn RememberSwitch() -> Element {
    let conn = use_connection();
    let Some(RememberChoice(mut remember)) = try_use_context::<RememberChoice>() else {
        return rsx! {};
    };
    rsx! {
        if conn.can_remember_unencrypted() {
            Focusable { id: "signin-remember", class: "lm-setting lm-signin-remember", role: "switch", current: remember(),
                label: t("signin.remember").to_string(),
                onactivate: move |_| { let now = !*remember.peek(); remember.set(now); },
                div { class: "lm-setting-line",
                    span { class: "lm-setting-label", "{t(\"signin.remember\")}" }
                    span { class: "lm-switch", "data-on": if remember() { "true" } else { "false" }, "aria-hidden": "true" }
                }
                div { class: "lm-setting-help", "{t(\"signin.remember_help\")}" }
            }
        } else if !conn.vault_is_persistent() {
            p { class: "lm-field-hint", "{t(\"signin.not_persistent\")}" }
        }
    }
}

impl RememberChoice {
    /// The choice at the moment the server accepts the sign-in.
    fn get(this: Option<Self>) -> bool {
        this.is_some_and(|r| *r.0.peek())
    }
}

/// User name and password. With a `name` (a person chosen on the screen
/// before) only the password is asked. In the "sign in again" sheet the name
/// is filled in and success stays on the current screen. `children` are more
/// buttons, after "Sign in".
#[component]
pub(crate) fn PasswordPanel(#[props(default)] name: Option<String>, children: Element) -> Element {
    let mut conn = use_connection();
    let again = use_hook(try_consume_context::<crate::fault::screens::SignInAgainFor>);
    let stay = again.is_some();
    let known = name.is_some();
    let mut user = use_signal(move || name.or(again.map(|a| a.0)).unwrap_or_default());
    let mut password = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let remember_ctx = use_hook(try_consume_context::<RememberChoice>);

    let mut submit = move || {
        if busy() || user().trim().is_empty() {
            return;
        }
        busy.set(true);
        error.set(None);
        let (u, p) = (user(), password());
        let remember = RememberChoice::get(remember_ctx);
        spawn(async move {
            let result = async {
                let client = conn.pending_client()?;
                let session = client.sign_in(&u, &p).await?;
                conn.complete_sign_in(session, remember).await
            }
            .await;
            match result {
                Ok(()) if stay => {}
                Ok(()) => go_home(),
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
            // Never keep the password around longer than the request.
            password.set(String::new());
            busy.set(false);
        });
    };

    rsx! {
        if known {
            // Not shown (the title says who), but password managers look for
            // the name that goes with a password.
            input { r#type: "text", hidden: true, readonly: true, autocomplete: "username", value: "{user}" }
        } else {
            TextField { id: "signin-user", label: t("signin.user").to_string(), value: user(), autocomplete: "username".to_string(),
                oninput: move |v| user.set(v), onsubmit: move |_| submit() }
        }
        TextField { id: "signin-password", label: t("signin.password").to_string(), value: password(), kind: "password".to_string(),
            autocomplete: "current-password".to_string(), oninput: move |v| password.set(v), onsubmit: move |_| submit() }
        if let Some(e) = error() {
            p { class: "lm-form-error", role: "alert", "{e}" }
        }
        div { class: "lm-form-actions",
            Button { id: "signin-submit", primary: true,
                label: if busy() { t("signin.signing_in").to_string() } else { t("signin.submit").to_string() },
                onactivate: move |_| submit() }
            {children}
        }
    }
}

/// A Quick Connect code to approve from another device, polled until it is.
///
/// `full` is the sign-in screen's version: large digits, with a QR code beside
/// them that opens the server's approval page on a phone. Not on phones
/// themselves, which can't scan their own screen. `onunavailable` is told when
/// the server has Quick Connect turned off. `children` are more buttons.
#[component]
pub(crate) fn QuickConnectPanel(
    #[props(default)] full: bool,
    #[props(default)] onunavailable: Option<EventHandler<()>>,
    children: Element,
) -> Element {
    let mut conn = use_connection();
    let state = use_app();
    let stay = use_hook(try_consume_context::<crate::fault::screens::SignInAgainFor>).is_some();
    let mut code = use_signal(|| None::<QuickConnectCode>);
    let mut error = use_signal(|| None::<String>);
    let remember = use_hook(try_consume_context::<RememberChoice>);
    // Who this is meant to sign in. The server signs in whoever approves the
    // code, and the phone that scans it may well be someone else's.
    let meant = use_hook(|| {
        if stay {
            let active = conn.active.peek();
            active
                .as_ref()
                .map(|a| (a.user_id.clone(), a.user_name.clone()))
        } else {
            let chosen = conn.chosen.peek();
            chosen.as_ref().map(|p| (p.id.clone(), p.name.clone()))
        }
    });
    let meant_id = meant.as_ref().map(|(id, _)| id.clone());
    let meant_name = meant.map(|(_, name)| name);
    // The sign-in of someone else who approved it, until it's decided what to
    // do with it, and their name. Leaving the screen gives it back.
    let held = use_hook(|| Rc::new(RefCell::new(None::<Session>)));
    let mut other = use_signal(|| None::<String>);
    let left = held.clone();
    use_drop(move || {
        if let Some(session) = left.take() {
            dioxus::core::spawn_forever(conn.decline_sign_in(session));
        }
    });
    let focus = use_focus();

    // Start a code when the panel opens, then poll every 3 seconds until it's
    // approved. Leaving the screen drops the task and stops polling.
    let holding = held.clone();
    let mut asking = use_future(move || {
        let (held, meant_id, focus) = (holding.clone(), meant_id.clone(), focus.clone());
        async move {
            code.set(None);
            error.set(None);
            other.set(None);
            let client = match conn.pending_client() {
                Ok(c) => c,
                Err(e) => {
                    error.set(Some(crate::fault::error_text(&e)));
                    return;
                }
            };
            let started = match client.quick_connect_start().await {
                Ok(c) => c,
                Err(e) => {
                    error.set(Some(crate::fault::error_text(&e)));
                    if matches!(e, CoreError::QuickConnectDisabled)
                        && let Some(h) = onunavailable
                    {
                        h.call(());
                    }
                    return;
                }
            };
            code.set(Some(started.clone()));
            loop {
                crate::time::sleep(Duration::from_secs(3)).await;
                match client.quick_connect_poll(&started).await {
                    Ok(Some(session))
                        if meant_id
                            .as_ref()
                            .is_some_and(|id| !same_id(id, &session.user_id)) =>
                    {
                        code.set(None);
                        other.set(Some(session.user_name.clone()));
                        held.replace(Some(session));
                        crate::time::sleep(Duration::from_millis(32)).await;
                        focus.focus("signin-new-code");
                        return;
                    }
                    Ok(Some(session)) => {
                        match conn
                            .complete_sign_in(session, RememberChoice::get(remember))
                            .await
                        {
                            Ok(()) if stay => {}
                            Ok(()) => go_home(),
                            Err(e) => error.set(Some(crate::fault::error_text(&e))),
                        }
                        return;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        // Usually an expired code: "New code" asks for another.
                        code.set(None);
                        error.set(Some(crate::fault::error_text(&e)));
                        return;
                    }
                }
            }
        }
    });

    if let (Some(actual), Some(name)) = (other(), meant_name.clone()) {
        let fill = |text: &str| text.replace("{actual}", &actual).replace("{name}", &name);
        let (declined, kept) = (held.clone(), held);
        return rsx! {
            div { class: if full { "lm-entry-code lm-entry-code-alone" }, role: "alert",
                h2 { "{fill(t(\"signin.other_title\"))}" }
                p { class: if !full { "lm-form-intro" }, "{fill(t(\"signin.other_body\"))}" }
            }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
            div { class: if full { "lm-entry-actions" } else { "lm-form-actions" },
                Button { id: "signin-new-code", primary: true, label: t("signin.new_code").to_string(),
                    onactivate: move |_| {
                        let session = declined.take();
                        spawn(async move {
                            if let Some(session) = session {
                                conn.decline_sign_in(session).await;
                            }
                            asking.restart();
                        });
                    } }
                Button { id: "signin-as-other", label: fill(t("signin.other_continue")),
                    onactivate: move |_| {
                        let Some(session) = kept.take() else { return };
                        spawn(async move {
                            match conn.complete_sign_in(session, RememberChoice::get(remember)).await {
                                Ok(()) => go_home(),
                                Err(e) => error.set(Some(crate::fault::error_text(&e))),
                            }
                        });
                    } }
                {children}
            }
        };
    }

    // Both ways say who has to approve it, when that's known.
    let (scan_body, type_body) = match &meant_name {
        Some(name) => (
            t("signin.scan_as").replace("{name}", name),
            t("signin.qc_as").replace("{name}", name),
        ),
        None => (
            t("signin.scan_body").to_string(),
            t("signin.qc_body").to_string(),
        ),
    };

    let digits = code().map(|c| c.code);
    let failed = error();
    let again = failed.is_some().then(|| {
        rsx! {
            Button { id: "signin-new-code", label: t("signin.new_code").to_string(), onactivate: move |_| asking.restart() }
        }
    });

    if !full {
        return rsx! {
            p { class: "lm-form-intro", "{type_body}" }
            CodeDigits { digits }
            if let Some(e) = failed {
                p { class: "lm-form-error", role: "alert", "{e}" }
            } else {
                p { class: "lm-field-hint", "{t(\"signin.qc_waiting\")}" }
            }
            div { class: "lm-form-actions", {again} {children} }
        };
    }

    let scannable = state.form() != crate::form::FormFactor::Touch;
    // Read once per code: the server doesn't change while this is open.
    let qr = digits.as_deref().filter(|_| scannable).and_then(|d| {
        let link = crate::qr::quick_connect_link(&conn.pending.peek().as_ref()?.url, d)?;
        crate::qr::draw(&link)
    });
    let spoken = t("signin.qr_label").to_string();
    rsx! {
        div { class: "lm-entry-pair",
            if let Some(qr) = qr {
                div { class: "lm-entry-qr",
                    svg { view_box: "0 0 {qr.size} {qr.size}", role: "img", "aria-label": "{spoken}", shape_rendering: "crispEdges",
                        path { d: "{qr.path}" }
                    }
                }
                div { class: "lm-entry-code",
                    h2 { "{t(\"signin.scan_title\")}" }
                    p { "{scan_body}" }
                    h2 { "{t(\"signin.or_code\")}" }
                    CodeDigits { digits }
                    p { class: "lm-field-hint", "{t(\"signin.where_code\")}" }
                }
            } else {
                div { class: "lm-entry-code lm-entry-code-alone",
                    p { "{type_body}" }
                    CodeDigits { digits }
                }
            }
        }
        if let Some(e) = failed {
            p { class: "lm-form-error", role: "alert", "{e}" }
        } else {
            p { class: "lm-entry-wait", "{t(\"signin.qc_waiting\")}" }
        }
        div { class: "lm-entry-actions", {again} {children} }
    }
}

/// The six digits, in two groups of three as people read them out. Screen
/// readers get them one by one.
#[component]
fn CodeDigits(digits: Option<String>) -> Element {
    let shown = match &digits {
        Some(d) if d.len() == 6 && d.is_ascii() => format!("{}\u{a0}{}", &d[..3], &d[3..]),
        Some(d) => d.clone(),
        None => "······".to_string(),
    };
    let spoken = digits
        .as_ref()
        .map(|d| d.chars().map(String::from).collect::<Vec<_>>().join(" "));
    rsx! {
        div { class: "lm-qc-code", "aria-live": "polite",
            span { class: if digits.is_none() { "lm-qc-waiting" }, "aria-hidden": "true", "{shown}" }
            if let Some(s) = spoken { span { class: "lm-sr-only", "{s}" } }
        }
    }
}
