//! Accounts: switch between saved sign-ins, add a server or another user on
//! the current one, sign out.

use dioxus::prelude::*;

use crate::app::{Route, use_initial_focus};
use crate::components::Button;
use crate::focus::{Focusable, TextField, use_focus};
use crate::i18n::t;
use crate::screens::connect::StandardAppButton;
use crate::session::use_connection;

/// Focus id of an account's row.
fn account_focus_id(a: &crate::session::Account) -> String {
    format!("account-{}-{}", a.server_id, a.user_id)
}

/// The accounts screen.
#[component]
pub fn Accounts() -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let mut error = use_signal(|| None::<String>);
    let accounts = conn.accounts.read().clone();
    let active = conn.active.read().clone();
    // On the person who's here: switching is what this screen is for.
    let here = active.as_ref().or(accounts.first());
    // A code scanned from another device comes first: it's why they're here.
    let approval = use_context::<crate::approve::Approval>();
    let scanned = use_hook(|| approval.take());
    use_initial_focus(match &scanned {
        Some(_) => "accounts-qc-approve".to_string(),
        None => here.map_or("accounts-add".to_string(), account_focus_id),
    });
    let stay = scanned.is_some();
    let hosted = use_hook(lumara_platform::hosted::hosted_server);

    let accounts_empty = accounts.is_empty();
    rsx! {
        div { class: "lm-form lm-glass lm-accounts",
            h1 { "{t(\"accounts.title\")}" }
            if let (Some(code), Some(who)) = (scanned.clone(), active.as_ref()) {
                QuickConnectApprove { code, name: who.user_name.clone() }
            }
            if accounts.is_empty() { p { class: "lm-form-intro", "{t(\"accounts.none\")}" } }
            for a in accounts {
                {
                    let is_active = active.as_ref() == Some(&a);
                    let acc = a.clone();
                    rsx! {
                        Focusable { key: "{a.server_id}-{a.user_id}", id: account_focus_id(&a),
                            group: "accounts".to_string(), class: "lm-setting", current: is_active,
                            label: format!("{} on {}", a.user_name, a.server_name),
                            onactivate: move |_| {
                                let acc = acc.clone();
                                spawn(async move {
                                    match conn.activate(&acc).await {
                                        // Still approving a scanned code: now as this person.
                                        Ok(()) if stay => {}
                                        Ok(()) => { nav.replace(Route::Home {}); }
                                        Err(e) => error.set(Some(crate::fault::error_text(&e))),
                                    }
                                });
                            },
                            div { class: "lm-setting-line",
                                span { class: "lm-setting-label lm-ellipsis", "{a.user_name}" }
                                span { class: "lm-setting-value lm-ellipsis", if is_active { "{t(\"accounts.active\")}" } else { "{a.server_name}" } }
                            }
                            if is_active { div { class: "lm-setting-help", "{a.server_name}" } }
                        }
                    }
                }
            }
            if let Some(current) = active.clone() { KidProfile { account: current } }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
            div { class: "lm-form-actions",
                // Hosted: only this server is reachable, so "add" means another person on it.
                Button { id: "accounts-add", label: t(if hosted.is_some() { "accounts.add_user" } else { "accounts.add" }).to_string(), primary: accounts_empty,
                    onactivate: move |_| { nav.push(Route::Connect {}); } }
                // Another person on the server already in use, without typing
                // its address again.
                if hosted.is_none() && let Some(current) = active.clone() {
                    Button { id: "accounts-add-user",
                        label: t("accounts.add_user_on").replace("{server}", &current.server_name),
                        onactivate: move |_| {
                            let url = current.server_url.clone();
                            spawn(async move {
                                match conn.check_server(&url, true).await {
                                    Ok(()) => { nav.push(crate::screens::entry::after_server(&conn)); }
                                    Err(e) => error.set(Some(crate::fault::error_text(&e))),
                                }
                            });
                        } }
                }
                if active.is_some() {
                    Button { id: "accounts-signout", label: t("accounts.sign_out").to_string(),
                        onactivate: move |_| {
                            spawn(async move {
                                conn.sign_out().await;
                                nav.replace(Route::Home {});
                            });
                        } }
                }
                if let Some(server) = hosted {
                    StandardAppButton { server }
                }
            }
            if active.is_some() && scanned.is_none() { QuickConnectApprove {} }
            // A way out for mouse and touch (Back and Esc work too), at the
            // bottom right where a panel's closing button usually sits.
            if active.is_some() {
                div { class: "lm-form-footer",
                    Button { id: "accounts-done", label: t("accounts.done").to_string(),
                        onactivate: move |_| {
                            if nav.can_go_back() { crate::app::go_back(); } else { nav.replace(Route::Home {}); }
                        } }
                }
            }
        }
    }
}

/// "Kid profile on this device" for the active account, with Change PIN and
/// Lock now. Reaching this screen from a kid profile already took the PIN
/// (the Accounts screen is behind the gate), so these are the parent's controls.
#[component]
fn KidProfile(account: crate::session::Account) -> Element {
    let mut kids = crate::kids::use_kids();
    let actions = crate::item_actions::use_item_actions();
    let nav = navigator();
    // Setting the PIN first, then (if that's why the dialog opened) turning
    // the kid profile on.
    let mut setup = use_signal(|| None::<bool>);
    let is_kid = kids.is_kid(&account);
    let acc = account.clone();
    let turn = move |on: bool| {
        if on && !kids.has_pin() {
            setup.set(Some(true));
            return;
        }
        if !kids.set_kid(&acc, on) {
            actions.flash(t("kids.not_saved").to_string());
        }
    };
    let acc_done = account.clone();
    rsx! {
        crate::controls::SwitchRow { id: "accounts-kid", group: Some("accounts".to_string()), label: t("kids.profile").to_string(), on: is_kid,
            help: Some(t("kids.profile_help").to_string()), onchange: turn }
        if kids.has_pin() || is_kid {
            div { class: "lm-form-actions",
                if kids.has_pin() {
                    Button { id: "accounts-change-pin", label: t("kids.change_pin").to_string(),
                        onactivate: move |_| setup.set(Some(false)) }
                }
                if is_kid {
                    Button { id: "accounts-lock-now", label: t("kids.lock_now").to_string(),
                        onactivate: move |_| { kids.lock_now(); nav.replace(Route::Home {}); } }
                }
            }
        }
        if let Some(then_kid) = setup() {
            crate::screens::pin::PinSetup {
                onclose: move |_| setup.set(None),
                ondone: move |_| {
                    setup.set(None);
                    if then_kid && !kids.set_kid(&acc_done, true) {
                        actions.flash(t("kids.not_saved").to_string());
                    }
                },
            }
        }
    }
}

/// Approve a Quick Connect code from another device (a TV showing a code on
/// its sign-in screen), so it signs in without typing a password there.
///
/// `code` is filled in when the person scanned the other device's QR code;
/// `name` is then who it will sign in as.
#[component]
fn QuickConnectApprove(#[props(default)] code: String, #[props(default)] name: String) -> Element {
    let conn = use_connection();
    let help = if code.is_empty() {
        t("accounts.qc_help").to_string()
    } else {
        t("accounts.qc_scanned").replace("{name}", &name)
    };
    let first = !code.is_empty();
    let focus = use_focus();
    let mut code = use_signal(move || code);
    let mut status = use_signal(|| None::<Result<(), ()>>);
    let mut busy = use_signal(|| false);
    let approve = Callback::new(move |_: ()| {
        if *busy.peek() || code.peek().trim().is_empty() {
            return;
        }
        busy.set(true);
        let (c, server) = (code.peek().clone(), conn.server());
        let focus = focus.clone();
        spawn(async move {
            let ok = match server {
                Some(s) => s.quick_connect_authorize(&c).await.is_ok(),
                None => false,
            };
            busy.set(false);
            status.set(Some(if ok { Ok(()) } else { Err(()) }));
            if ok {
                code.set(String::new());
                if first {
                    // Approve goes away with the answer; Done is what's next.
                    focus.focus("accounts-done");
                }
            }
        });
    });
    // A scanned code is one errand: once it's done, only the answer stays.
    if first && status() == Some(Ok(())) {
        return rsx! {
            div { class: "lm-form-section", "data-first": "true", role: "status",
                h2 { "{t(\"accounts.qc_title\")}" }
                p { class: "lm-form-intro", "{t(\"accounts.qc_done\")}" }
            }
        };
    }
    rsx! {
        div { class: "lm-form-section", "data-first": "{first}",
            h2 { "{t(\"accounts.qc_title\")}" }
            p { class: "lm-form-intro", "{help}" }
            TextField { id: "accounts-qc-code", label: t("accounts.qc_code").to_string(), value: code(), kind: "text".to_string(),
                autocomplete: "one-time-code".to_string(), maxlength: Some(12),
                oninput: move |v: String| { code.set(v); status.set(None); }, onsubmit: move |_| approve.call(()) }
            match status() {
                Some(Ok(())) => rsx! { p { class: "lm-hint", role: "status", "{t(\"accounts.qc_done\")}" } },
                Some(Err(())) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"accounts.qc_failed\")}" } },
                None => rsx! {},
            }
            div { class: "lm-form-actions",
                Button { id: "accounts-qc-approve", label: t("accounts.qc_approve").to_string(), primary: first, disabled: code().trim().is_empty() || busy(),
                    onactivate: move |_| approve.call(()) }
            }
        }
    }
}
