//! Accounts: switch between saved sign-ins, add a server or another user on
//! the current one, sign out. Switching alone is quicker from the menu under
//! the name in the top bar ([`crate::profiles`]).

use dioxus::prelude::*;
use lumara_core::error::CoreError;

use crate::app::{Route, use_initial_focus};
use crate::components::{Button, ConfirmDialog, DialogAction};
use crate::focus::{Focusable, TextField, use_focus};
use crate::i18n::t;
use crate::icons::Icon;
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
    let kids = crate::kids::use_kids();
    let mut error = use_signal(|| None::<String>);
    let mut signing_out = use_signal(|| None::<String>);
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
                QuickConnectApprove { code, who: who.clone() }
            }
            if accounts.is_empty() { p { class: "lm-form-intro", "{t(\"accounts.none\")}" } }
            // A scanned code is one errand, with its own list of people.
            for a in accounts.into_iter().filter(|_| !stay) {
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
                                    if let Err(e) = crate::profiles::switch_to(conn, kids, &acc).await {
                                        error.set(Some(crate::fault::error_text(&e)));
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
            if let Some(current) = active.clone().filter(|_| !stay) { KidProfile { account: current } }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
            if !stay { div { class: "lm-form-actions",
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
                if let Some(current) = active.clone() {
                    Button { id: "accounts-signout", label: t("accounts.sign_out").to_string(),
                        onactivate: move |_| signing_out.set(Some(current.user_name.clone())) }
                }
                if let Some(server) = hosted {
                    StandardAppButton { server }
                }
            } }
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
        // Signing out is what makes the password necessary again, so it says so.
        if let Some(name) = signing_out() {
            ConfirmDialog { scope: "accounts-out", danger: true,
                title: t("accounts.sign_out_title").replace("{name}", &name),
                body: t("accounts.sign_out_body").to_string(),
                action: t("accounts.sign_out").to_string(),
                onconfirm: move |_| {
                    signing_out.set(None);
                    spawn(async move {
                        conn.sign_out().await;
                        crate::screens::entry::ask_who_again();
                        nav.replace(Route::Home {});
                    });
                },
                onclose: move |_| signing_out.set(None),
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
/// `who` is then the person it will sign in as, with the others to choose from.
#[component]
fn QuickConnectApprove(
    #[props(default)] code: String,
    #[props(default)] who: Option<crate::session::Account>,
) -> Element {
    let conn = use_connection();
    let name = who
        .as_ref()
        .map(|a| a.user_name.clone())
        .unwrap_or_default();
    let help = if code.is_empty() {
        t("accounts.qc_help").to_string()
    } else {
        t("accounts.qc_scanned").replace("{name}", &name)
    };
    // The button says the name too: it's the last thing read before pressing.
    let approve_label = if code.is_empty() {
        t("accounts.qc_approve").to_string()
    } else {
        t("accounts.qc_approve_as").replace("{name}", &name)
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
            if let Some(who) = who { ApproveAs { who, code } }
            TextField { id: "accounts-qc-code", label: t("accounts.qc_code").to_string(), value: code(), kind: "text".to_string(),
                autocomplete: "one-time-code".to_string(), maxlength: Some(12),
                oninput: move |v: String| { code.set(v); status.set(None); }, onsubmit: move |_| approve.call(()) }
            match status() {
                Some(Ok(())) => rsx! { p { class: "lm-hint", role: "status", "{t(\"accounts.qc_done\")}" } },
                Some(Err(())) => rsx! { p { class: "lm-form-error", role: "alert", "{t(\"accounts.qc_failed\")}" } },
                None => rsx! {},
            }
            div { class: "lm-form-actions",
                Button { id: "accounts-qc-approve", label: approve_label, primary: first, disabled: code().trim().is_empty() || busy(),
                    onactivate: move |_| approve.call(()) }
            }
        }
    }
}

/// Who a scanned code signs the other device in as: the people signed in on
/// this phone, or someone who signs in first and comes back to the code.
#[component]
fn ApproveAs(who: crate::session::Account, code: Signal<String>) -> Element {
    let mut conn = use_connection();
    let nav = navigator();
    let approval = use_context::<crate::approve::Approval>();
    let mut error = use_signal(|| None::<String>);
    let accounts = conn.accounts.read().clone();
    let people = accounts
        .into_iter()
        .filter(|a| a.server_id == who.server_id);
    let address = who.server_url.clone();
    rsx! {
        div { class: "lm-approve-as", role: "radiogroup", "aria-label": t("accounts.qc_who"),
            p { class: "lm-field-label", "{t(\"accounts.qc_who\")}" }
            for a in people {
                DialogAction { key: "{a.key()}", id: format!("accounts-qc-as-{}", a.user_id), group: "accounts",
                    role: "radio", person: a.user_name.clone(), label: a.user_name.clone(), checked: a.key() == who.key(),
                    onactivate: move |_| {
                        let a = a.clone();
                        spawn(async move {
                            error.set(None);
                            // Without a sign-in left on this phone, theirs comes first.
                            let failed = match conn.activate(&a).await {
                                Err(CoreError::Unauthorized) => match conn.ask_for(&a).await {
                                    Ok(()) => {
                                        nav.push(Route::SignInAs {});
                                        approval.keep(code.peek().clone());
                                        return;
                                    }
                                    Err(e) => Some(e),
                                },
                                other => other.err(),
                            };
                            error.set(failed.map(|e| crate::fault::error_text(&e)));
                        });
                    } }
            }
            DialogAction { id: "accounts-qc-as-other", group: "accounts", role: "button", icon: Icon::Plus,
                label: t("entry.someone_else").to_string(),
                onactivate: move |_| {
                    let address = address.clone();
                    spawn(async move {
                        error.set(None);
                        match conn.check_known_server(&address).await {
                            Ok(()) => {
                                nav.push(crate::screens::entry::after_server(&conn));
                                approval.keep(code.peek().clone());
                            }
                            Err(e) => error.set(Some(crate::fault::error_text(&e))),
                        }
                    });
                } }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
        }
    }
}
