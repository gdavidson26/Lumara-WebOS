//! Add a server: type its address, check it, continue to who's watching.
//!
//! TVs can't discover servers automatically (web apps can't use UDP), so the
//! address is typed once and remembered. The hint shows the two common forms.
//!
//! In hosted mode (Lumara Web served by the Companion plugin) the server is
//! the one that served the page, so [`HostedConnect`] connects by itself and
//! only shows up if that fails. The browser's content policy only allows that
//! one server anyway.

use dioxus::prelude::*;
use lumara_platform::hosted::{self, HostedServer};

use crate::app::use_initial_focus;
use crate::components::Button;
use crate::focus::{Focusable, TextField, use_focus};
use crate::i18n::t;
use crate::screens::entry::{EntryFrame, after_server};
use crate::session::use_connection;
use crate::state::use_app;

/// The "add a server" route, also used to sign in as another person when the
/// server hosts Lumara Web.
#[component]
pub fn Connect() -> Element {
    if use_hook(|| hosted::hosted_server().is_some()) {
        rsx! { HostedConnect {} }
    } else {
        rsx! { AddressForm {} }
    }
}

/// Connects to the server that hosts this page, once. If that fails it says
/// why; trying again is a button, never a loop.
#[component]
pub fn HostedConnect() -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let server = use_hook(hosted::hosted_server);
    use_initial_focus("connect-retry");
    let mut submit = move || {
        let Some(address) = server.as_ref().map(|h| h.address.clone()) else {
            return;
        };
        if busy() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            match conn.check_server(&address, false).await {
                // Replaced, so Back doesn't return here and connect again.
                Ok(()) => {
                    nav.replace(after_server(&conn));
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
            busy.set(false);
        });
    };
    use_hook(submit.clone());
    let failed = error();
    rsx! {
        EntryFrame { settled: failed.is_some(),
            h1 { "{t(\"connect.hosted_title\")}" }
            match failed {
                None => rsx! { p { class: "lm-entry-lead", "aria-live": "polite", "{t(\"connect.checking\")}" } },
                Some(e) => rsx! {
                    p { class: "lm-form-error", role: "alert", "{e}" }
                    div { class: "lm-entry-actions",
                        Button { id: "connect-retry", label: t("connect.retry").to_string(), primary: true,
                            onactivate: move |_| submit() }
                    }
                },
            }
        }
    }
}

/// The server address form.
#[component]
pub fn AddressForm() -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let mut address = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let focus = use_focus();
    // A TV opens its keyboard as soon as a text field has focus, over the
    // start-up animation and half of this screen. So it starts on the button.
    let tv = use_app().platform().is_tv();
    use_initial_focus(if tv {
        "connect-continue"
    } else {
        "connect-address"
    });

    let submit = Callback::new(move |()| {
        if busy() {
            return;
        }
        let typed = address();
        if typed.trim().is_empty() {
            // Nothing to check yet: go to the field, which opens the keyboard.
            focus.focus("connect-address");
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            match conn.check_server(&typed, true).await {
                Ok(()) => {
                    // Over the server list, Back should return to the list
                    // (which has the new server now), not to this form.
                    let next = after_server(&conn);
                    if nav.can_go_back() {
                        nav.replace(next);
                    } else {
                        nav.push(next);
                    }
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
            busy.set(false);
        });
    });

    rsx! {
        EntryFrame {
            h1 { "{t(\"connect.title\")}" }
            p { class: "lm-entry-lead", "{t(\"connect.body\")}" }
            div { class: "lm-entry-form",
                TextField {
                    id: "connect-address",
                    label: t("connect.address").to_string(),
                    value: address(),
                    placeholder: "192.168.1.20:8096".to_string(),
                    kind: "url".to_string(),
                    oninput: move |v| address.set(v),
                    onsubmit: move |_| submit.call(()),
                }
                p { class: "lm-field-hint", "{t(\"connect.hint\")}" }
                if let Some(e) = error() {
                    p { class: "lm-form-error", role: "alert", "{e}" }
                }
            }
            div { class: "lm-entry-actions",
                Button {
                    id: "connect-continue",
                    label: if busy() { t("connect.checking").to_string() } else { t("connect.continue").to_string() },
                    primary: true,
                    onactivate: move |_| submit.call(()),
                }
                if nav.can_go_back() {
                    Button { id: "connect-back", label: t("common.back").to_string(),
                        onactivate: move |_| crate::app::go_back() }
                }
            }
        }
    }
}

/// "Use the standard Jellyfin app", shown only in hosted mode. The choice
/// lasts until the browser closes (see [`hosted::open_standard_app`]).
///
/// `quiet` draws it as a small text link: on the sign-in screen it sat next to
/// the sign-in buttons as an equal choice and got clicked by mistake.
#[component]
pub fn StandardAppButton(server: HostedServer, #[props(default)] quiet: bool) -> Element {
    let label = t("hosted.standard_app").to_string();
    if quiet {
        return rsx! {
            Focusable {
                id: "use-standard-app",
                group: "entry-foot".to_string(),
                class: "lm-text-link",
                label: label.clone(),
                onactivate: move |_| hosted::open_standard_app(&server, false),
                "{label}"
            }
        };
    }
    rsx! {
        Button {
            id: "use-standard-app",
            label,
            onactivate: move |_| hosted::open_standard_app(&server, false),
        }
    }
}
