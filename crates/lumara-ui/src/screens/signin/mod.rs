//! Signing in to the server chosen before: who, then how.
//!
//! 1. [`SignIn`], "Who's watching?": the people saved on this device and those
//!    the server shows on its own sign-in page, with their pictures. Someone
//!    whose sign-in is saved, or whose account has no password, goes straight
//!    in. Servers that keep their list private skip this step. People who
//!    don't use this device can be hidden from it here
//!    ([`crate::hidden_profiles`]).
//! 2. [`SignInAs`]: on a TV, Quick Connect first (a QR code to scan with a
//!    phone and the six digits beside it, so nobody types a password with a
//!    remote). Elsewhere the password first, with Quick Connect as the other
//!    way. Either screen can switch to the other.
//!
//! With the Companion plugin, the admin's branding (logo, name, a short
//! message, a picture behind everything) and any maintenance notice show too.
//! The password goes to the server once and is never stored; only the returned
//! access token is kept, in the encrypted vault.

mod panels;

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::server::MediaServer;

pub(crate) use panels::{PasswordPanel, QuickConnectPanel, RememberSwitch, use_remember_choice};

use crate::app::{Route, go_home, use_initial_focus};
use crate::components::Button;
use crate::focus::{Focusable, use_focus};
use crate::hidden_profiles::HiddenProfiles;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::screens::entry::EntryFrame;
use crate::session::{Profile, SignInLook, use_connection};
use crate::state::use_app;

/// "Who's watching?"
#[component]
pub fn SignIn() -> Element {
    let mut conn = use_connection();
    let mut kids = crate::kids::use_kids();
    let nav = navigator();
    let focus = use_focus();
    let mut busy = use_signal(|| None::<String>);
    // Chosen, but behind the kid lock: waiting for the PIN.
    let mut asking = use_signal(|| None::<Profile>);
    let pending = conn.pending.read().clone();
    let mut hidden = use_signal(HiddenProfiles::load);
    // Choosing who's shown, instead of who's watching.
    let mut editing = use_signal(|| false);
    let mut unsaved = use_signal(|| false);
    use_initial_focus(
        pending
            .as_ref()
            .and_then(|p| {
                // Whoever is watching now, or used this device last if it's
                // asking at start-up.
                let active = conn.active.peek().clone();
                let last = active.or_else(|| conn.last.peek().clone());
                let used_last = |p: &&Profile| p.saved.is_some() && p.saved == last;
                let mut shown = p
                    .profiles
                    .iter()
                    .filter(|who| !hidden.peek().is_hidden(&p.info.id, &who.id));
                shown.clone().find(used_last).or(shown.next())
            })
            .map(|p| format!("signin-user-{}", p.id))
            .unwrap_or("signin-other".to_string()),
    );
    let Some(pending) = pending else {
        return rsx! { NoServer {} };
    };

    let mut choose = move |profile: Option<Profile>| {
        if busy.peek().is_some() {
            return;
        }
        conn.chosen.set(profile.clone());
        let saved = profile.as_ref().and_then(|p| p.saved.clone());
        // Without a password there's nothing to ask, unless this page can
        // only stay signed in with the switch on the next screen.
        let open = profile
            .as_ref()
            .filter(|p| !p.needs_password && !conn.can_remember_unencrypted())
            .map(|p| p.name.clone());
        if saved.is_none() && open.is_none() {
            nav.push(Route::SignInAs {});
            return;
        }
        // A sign-in that opens without a password must not be a way around
        // the kid lock. The kid profile itself is always free to open.
        if kids.locked() && !saved.as_ref().is_some_and(|a| kids.is_kid(a)) {
            asking.set(profile);
            return;
        }
        busy.set(profile.map(|p| p.id));
        spawn(async move {
            let mut done = match &saved {
                Some(account) => conn.activate(account).await.is_ok(),
                None => false,
            };
            if !done && let Some(name) = open {
                done = async {
                    let session = conn.pending_client()?.sign_in(&name, "").await?;
                    conn.complete_sign_in(session, false).await
                }
                .await
                .is_ok();
            }
            busy.set(None);
            if done {
                // The PIN was for this profile, not for the next ten minutes.
                kids.lock_now();
                go_home();
            } else {
                // The saved sign-in is gone or the password changed: ask.
                nav.push(Route::SignInAs {});
            }
        });
    };

    let look = pending.look.clone();
    let server_id = pending.info.id.clone();
    let edit = editing();
    let people: Vec<(Profile, bool)> = pending
        .profiles
        .iter()
        .map(|p| (p.clone(), hidden.read().is_hidden(&server_id, &p.id)))
        .filter(|(_, hidden)| edit || !hidden)
        .collect();
    // A kid could otherwise put their own profile back, or hide a parent's.
    let may_edit = !pending.profiles.is_empty() && !kids.locked();
    rsx! {
        // Back leaves the choosing first, and only then the screen.
        div { class: "lm-entry-who-step",
            onkeydown: move |evt: KeyboardEvent| {
                use crate::focus::keys::{RemoteKey, map};
                if *editing.peek() && map(&evt.key().to_string(), crate::app::key_code(&evt)) == Some(RemoteKey::Back) {
                    evt.prevent_default();
                    evt.stop_propagation();
                    editing.set(false);
                    focus.focus("signin-edit");
                }
            },
            EntryFrame { banner: look.banner.clone(),
                ServerLogo { look: look.clone() }
                h1 { if edit { "{t(\"entry.edit_title\")}" } else { "{t(\"entry.who_title\")}" } }
                if edit { p { class: "lm-entry-lead lm-entry-help", "{t(\"entry.edit_help\")}" } } else { ServerLines { look } }
                div { class: "lm-entry-people", role: "list", "aria-label": "{t(\"signin.users\")}",
                    for (p , is_hidden) in people {
                        {
                            let person = p.clone();
                            let server_id = server_id.clone();
                            let waiting = busy().is_some_and(|b| b == p.id);
                            rsx! {
                                Focusable { key: "{p.id}", id: format!("signin-user-{}", p.id), group: "signin-users".to_string(),
                                    class: if is_hidden { "lm-entry-person lm-entry-person-hidden" } else { "lm-entry-person" }, role: "listitem",
                                    label: if is_hidden { t("entry.hidden_label").replace("{name}", &p.name) } else { p.name.clone() },
                                    onactivate: move |_| {
                                        if !*editing.peek() {
                                            choose(Some(person.clone()));
                                            return;
                                        }
                                        hidden.write().toggle(&server_id, &person.id);
                                        unsaved.set(!hidden.peek().save());
                                    },
                                    Face { profile: p.clone() }
                                    span { class: "lm-entry-person-name lm-ellipsis",
                                        if waiting { "{t(\"signin.signing_in\")}" } else { "{p.name}" }
                                    }
                                    if is_hidden {
                                        span { class: "lm-entry-person-note", IconView { icon: Icon::EyeOff } "{t(\"entry.hidden\")}" }
                                    }
                                }
                            }
                        }
                    }
                    if !edit {
                        Focusable { id: "signin-other", group: "signin-users".to_string(), class: "lm-entry-person", role: "listitem",
                            label: t("entry.someone_else").to_string(),
                            onactivate: move |_| choose(None),
                            span { class: "lm-entry-face lm-entry-face-add", "aria-hidden": "true", IconView { icon: Icon::Plus } }
                            span { class: "lm-entry-person-name lm-ellipsis", "{t(\"entry.someone_else\")}" }
                        }
                    }
                }
                if unsaved() { p { class: "lm-form-error", role: "alert", "{t(\"entry.edit_not_saved\")}" } }
                div { class: "lm-entry-actions",
                    if nav.can_go_back() && !edit {
                        Button { id: "signin-back",
                            label: if conn.active.read().is_none() { t("entry.change_server").to_string() } else { t("common.back").to_string() },
                            onactivate: move |_| crate::app::go_back() }
                    }
                    if may_edit {
                        Button { id: "signin-edit", label: t(if edit { "entry.edit_done" } else { "entry.edit_profiles" }).to_string(),
                            onactivate: move |_| editing.toggle() }
                    }
                }
            }
        }
        if let Some(p) = asking() {
            crate::screens::pin::PinDialog { name: p.name.clone(),
                onopen: move |_| {
                    asking.set(None);
                    choose(Some(p.clone()));
                },
                onpassword: move |_| {
                    asking.set(None);
                    nav.push(Route::SignInAs {});
                },
                onclose: move |_| asking.set(None),
            }
        }
    }
}

/// Signing in as the chosen person, or as whoever types their name.
#[component]
pub fn SignInAs() -> Element {
    let conn = use_connection();
    let nav = navigator();
    let focus = use_focus();
    // "Keep me signed in on this device" (plain-http pages only). Shared with
    // both sign-in panels, which read it when the server says yes.
    use_remember_choice();
    let tv = use_app().platform().is_tv();
    let mut quick = use_signal(move || tv);
    let chosen = conn.chosen.read().clone();
    // Where to start in the password form: past the name if it's known.
    let first_field = if chosen.is_some() {
        "signin-password"
    } else {
        "signin-user"
    };
    use_initial_focus(if tv { "signin-method" } else { first_field });
    // Switches panels, then moves focus: the pressed button goes with its panel.
    let switch = Callback::new(move |to_quick: bool| {
        quick.set(to_quick);
        let f = focus.clone();
        spawn(async move {
            crate::time::sleep(Duration::from_millis(32)).await;
            f.focus(if to_quick {
                "signin-method"
            } else {
                first_field
            });
        });
    });
    let Some(pending) = conn.pending.read().clone() else {
        return rsx! { NoServer {} };
    };
    let look = pending.look.clone();
    let title = match &chosen {
        Some(p) => t("entry.signin_as").replace("{name}", &p.name),
        None => t("signin.title").to_string(),
    };
    let back = nav.can_go_back().then(|| {
        rsx! {
            Button { id: "signin-back", label: t("common.back").to_string(), onactivate: move |_| crate::app::go_back() }
        }
    });

    rsx! {
        EntryFrame { banner: look.banner.clone(),
            ServerLogo { look: look.clone() }
            if let Some(p) = chosen.clone().filter(|_| !quick()) {
                div { class: "lm-entry-who", Face { profile: p } }
            }
            h1 { class: "lm-entry-title", "{title}" }
            ServerLines { look }
            if quick() {
                QuickConnectPanel { full: true,
                    // Turned off on this server: a TV starts here unasked, so
                    // it moves on to the password by itself.
                    onunavailable: move |_| { if tv { switch.call(false); } },
                    Button { id: "signin-method", label: t("entry.use_password").to_string(), onactivate: move |_| switch.call(false) }
                    {back}
                }
            } else {
                div { class: "lm-entry-form",
                    PasswordPanel { name: chosen.map(|p| p.name),
                        Button { id: "signin-method", label: t("entry.use_quick_connect").to_string(), onactivate: move |_| switch.call(true) }
                        {back}
                    }
                }
            }
            RememberSwitch {}
        }
    }
}

/// A round profile picture, or the first letter of the name.
#[component]
fn Face(profile: Profile) -> Element {
    let initial = profile
        .name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    rsx! {
        match profile.picture {
            Some(src) => rsx! { img { class: "lm-entry-face", src: "{src}", alt: "", draggable: "false" } },
            None => rsx! { span { class: "lm-entry-face lm-entry-face-initial", "aria-hidden": "true", "{initial}" } },
        }
    }
}

/// The admin's logo, when the server has one.
#[component]
fn ServerLogo(look: SignInLook) -> Element {
    rsx! {
        if let Some(src) = look.logo {
            img { class: "lm-server-logo", src: "{src}", alt: t("signin.server_logo").replace("{name}", &look.name) }
        }
    }
}

/// Under the title: the server's name, the admin's message, maintenance.
#[component]
fn ServerLines(look: SignInLook) -> Element {
    rsx! {
        p { class: "lm-entry-lead", "{look.name}" }
        if let Some(m) = look.message { p { class: "lm-entry-message", "{m}" } }
        if let Some(n) = look.notice { p { class: "lm-notice lm-notice-inline", role: "status", "{n}" } }
    }
}

/// Reached without a chosen server (say, Forward after signing in): Home
/// knows the right place to go.
#[component]
fn NoServer() -> Element {
    use_effect(go_home);
    rsx! {}
}
