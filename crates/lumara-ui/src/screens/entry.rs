//! What a signed-out person sees: a full screen with the logo on top and one
//! question in the middle. Which server? Who's watching? What's the password?
//!
//! - [`EntryFrame`] is the shared frame. Its logo has its own space in the
//!   page flow, so on a short phone screen (or with the keyboard open) the
//!   page scrolls instead of the logo running into the text.
//! - [`Entry`] is Home while nobody is signed in: "Choose a server", or the
//!   address form on a device that doesn't know a server yet.
//! - The profile and sign-in screens are in [`crate::screens::signin`].
//!
//! The first of these screens to settle after start-up takes the splash away
//! with the animation for the device ([`LeaveSplash`]). With only one server
//! to offer, that's the profile screen: the splash stays while the server
//! answers, so the person goes from the logo straight to the faces.

use std::sync::atomic::{AtomicBool, Ordering};

use dioxus::prelude::*;
use lumara_platform::boot::{self, SplashExit};
use lumara_platform::hosted;

use crate::app::{Route, use_initial_focus};
use crate::components::{Button, ConfirmDialog};
use crate::focus::{Focusable, use_focus};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::motion::MotionTier;
use crate::screens::connect::{AddressForm, HostedConnect, StandardAppButton};
use crate::session::{Connection, SavedServer, use_connection};
use crate::state::{AppState, use_app};

/// The full-screen frame around every signed-out step.
///
/// The children are the pieces of the step, in reading order: the start-up
/// animation brings them in one after another. `settled` is false while the
/// screen only waits for a server on the way to the next step; the splash
/// stays up then.
#[component]
pub fn EntryFrame(
    #[props(default = true)] settled: bool,
    /// The admin's sign-in picture, behind everything.
    #[props(default)]
    banner: Option<String>,
    children: Element,
) -> Element {
    let state = use_app();
    let conn = use_connection();
    let nav = navigator();
    let hosted = use_hook(hosted::hosted_server);
    let look = state.appearance();
    // The splash art without its logo, so the room stays the same when the
    // splash goes. Dark theme only: Light has its own background, and OLED
    // black means black.
    let art = banner.is_none() && look.theme == "dark" && look.backdrops;
    let signed_out = conn.active.read().is_none();
    rsx! {
        div { class: "lm-entry",
            if let Some(src) = banner {
                div { class: "lm-signin-banner", "aria-hidden": "true",
                    img { src: "{src}", alt: "", draggable: "false" }
                }
            }
            if art {
                div { class: "lm-entry-art", "aria-hidden": "true",
                    img { src: crate::brand::splash_plate(), alt: "", draggable: "false" }
                }
            }
            img { class: "lm-entry-brand", src: crate::brand::entry_mark(), alt: t("app.name").to_string(), draggable: "false" }
            div { class: "lm-entry-stage", {children} }
            // Quiet ways out. Someone signed in has the top bar for these.
            div { class: "lm-entry-foot",
                if signed_out {
                    Focusable { id: "entry-settings", group: "entry-foot".to_string(), class: "lm-text-link",
                        onactivate: move |_| { nav.push(Route::Settings { section: "appearance".into() }); },
                        "{t(\"nav.settings\")}"
                    }
                }
                if let Some(server) = hosted {
                    StandardAppButton { server, quiet: true }
                }
            }
        }
        if settled { LeaveSplash {} }
    }
}

/// Takes the start-up splash away once the screen it's drawn with is on the
/// page. Does nothing later on, when the splash is long gone.
#[component]
fn LeaveSplash() -> Element {
    let state = use_app();
    use_effect(move || {
        boot::leave_splash(splash_exit(&state), &crate::brand::splash_art());
    });
    rsx! {}
}

/// Which way out of the splash suits this device (user decision 2026-12-26).
fn splash_exit(state: &AppState) -> SplashExit {
    let reduced = state.signals.peek().prefers_reduced_motion
        && state.choice("appearance.motion", "auto") == "auto";
    if reduced || state.motion_tier() == MotionTier::Off {
        SplashExit::Fade
    } else if state.form() == FormFactor::Tv {
        SplashExit::Glide
    } else {
        SplashExit::PressPlay
    }
}

/// Whether a server has been opened since start-up. The one used last (or the
/// only one) opens by itself the first time; coming back to the list later is
/// a wish to change it.
static OPENED: AtomicBool = AtomicBool::new(false);

/// Lets the only server open by itself again, after someone signed out: the
/// next question is who's watching, not where.
pub fn ask_who_again() {
    OPENED.store(false, Ordering::Relaxed);
}

/// The step after a server has answered: its people, or straight to signing
/// in when it doesn't say who they are.
pub fn after_server(conn: &Connection) -> Route {
    OPENED.store(true, Ordering::Relaxed);
    let anyone = conn
        .pending
        .peek()
        .as_ref()
        .is_some_and(|p| !p.profiles.is_empty());
    if anyone {
        Route::SignIn {}
    } else {
        Route::SignInAs {}
    }
}

/// Home while nobody is signed in.
#[component]
pub fn Entry() -> Element {
    let conn = use_connection();
    if use_hook(|| hosted::hosted_server().is_some()) {
        return rsx! { HostedConnect {} };
    }
    if conn.known_servers().is_empty() {
        return rsx! { AddressForm {} };
    }
    rsx! { ChooseServer {} }
}

/// The servers this device knows.
#[component]
fn ChooseServer() -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let focus = use_focus();
    let servers = conn.known_servers();
    let mut busy = use_signal(|| None::<SavedServer>);
    let mut error = use_signal(|| None::<String>);
    let mut removing = use_signal(|| None::<SavedServer>);
    // Removing a server also deletes its sign-ins: not for a kid to do.
    let kid_locked = crate::kids::use_kids().locked();

    let mut open = move |server: SavedServer| {
        if busy.peek().is_some() {
            return;
        }
        busy.set(Some(server.clone()));
        error.set(None);
        spawn(async move {
            match conn.check_server(&server.url, true).await {
                Ok(()) => {
                    nav.push(after_server(&conn));
                }
                Err(e) => error.set(Some(crate::fault::error_text(&e))),
            }
            busy.set(None);
        });
    };
    let by_itself = use_hook(move || match conn.usual_server() {
        Some(server) if !OPENED.swap(true, Ordering::Relaxed) => {
            open(server);
            true
        }
        _ => false,
    });
    use_initial_focus(
        servers
            .first()
            .map(|s| format!("server-{}", s.id))
            .unwrap_or_default(),
    );

    if by_itself
        && error.read().is_none()
        && let Some(server) = busy()
    {
        return rsx! {
            EntryFrame { settled: false,
                h1 { {t("entry.connecting").replace("{server}", &server.name)} }
            }
        };
    }
    rsx! {
        EntryFrame {
            h1 { "{t(\"entry.servers_title\")}" }
            div { class: "lm-entry-servers",
                for s in servers {
                    {
                        let (card, gone) = (s.clone(), s.clone());
                        let opening = busy().is_some_and(|b| b.id == s.id);
                        rsx! {
                            div { key: "{s.id}", class: "lm-entry-server-row",
                                Focusable { id: format!("server-{}", s.id), group: "servers".to_string(), class: "lm-entry-server",
                                    label: format!("{}, {}", s.name, s.short_address()),
                                    onactivate: move |_| open(card.clone()),
                                    IconView { icon: Icon::Server }
                                    span { class: "lm-entry-server-text",
                                        span { class: "lm-entry-server-name lm-ellipsis", "{s.name}" }
                                        span { class: "lm-entry-server-address lm-ellipsis",
                                            if opening { "{t(\"connect.checking\")}" } else { "{s.short_address()}" }
                                        }
                                    }
                                }
                                if !kid_locked {
                                    Focusable { id: format!("server-remove-{}", s.id), group: "servers".to_string(), class: "lm-entry-remove",
                                        label: t("entry.remove_server").replace("{server}", &s.name),
                                        onactivate: move |_| removing.set(Some(gone.clone())),
                                        IconView { icon: Icon::Close }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
            div { class: "lm-entry-actions",
                Button { id: "entry-add-server", label: t("accounts.add").to_string(),
                    onactivate: move |_| { nav.push(Route::Connect {}); } }
            }
        }
        if let Some(server) = removing() {
            ConfirmDialog { scope: "server-forget", danger: true,
                title: t("entry.remove_title").replace("{server}", &server.name),
                body: t("entry.remove_body").to_string(),
                action: t("entry.remove").to_string(),
                onconfirm: move |_| {
                    let id = server.id.clone();
                    let f = focus.clone();
                    removing.set(None);
                    spawn(async move {
                        conn.forget_server(&id).await;
                        // The card that opened the dialog is gone.
                        f.focus("entry-add-server");
                    });
                },
                onclose: move |_| removing.set(None),
            }
        }
    }
}
