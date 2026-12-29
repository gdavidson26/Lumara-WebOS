//! The PIN pad and the screens built on it: the gate in front of screens a
//! kid profile can't open ([`PinGate`]) and the dialog that sets the PIN
//! ([`PinSetup`]). See [`crate::kids`] for what the PIN guards and why it's
//! device-local.
//!
//! The pad works with every input: digit keys on a keyboard or a remote's
//! number buttons, the arrow keys and OK across the on-screen keys, a mouse
//! or a finger. Entered digits show as dots only.

use dioxus::prelude::*;
use lumara_secure::pin::{MAX_LEN, MIN_LEN};

use crate::app::{FocusWhenReady, Route};
use crate::components::{Button, Dialog};
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::kids::{PinError, Unlock, use_kids};

/// The keys on the pad, in reading order (3 columns). "del" removes a digit.
const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", "del"];

/// A numeric pad with a row of dots. `onsubmit` gets the digits when the
/// person presses the submit button, or Enter after typing them (only with 4
/// to 8 digits). Enter without typed digits presses the focused key instead,
/// which is what a remote's OK button means there. `clear` bumps empty the
/// pad (after a wrong PIN, or between the two entries when setting one).
#[component]
pub fn PinPad(
    group: String,
    submit_label: String,
    onsubmit: EventHandler<String>,
    #[props(default)] clear: u32,
    #[props(default)] disabled: bool,
) -> Element {
    let mut digits = use_signal(String::new);
    // Digits came from typing (keyboard or a remote's number buttons), so
    // Enter means "done" rather than "press the focused key".
    let mut typed = use_signal(|| false);
    // Emptied whenever the parent bumps `clear`.
    // The next PIN starts at the first key, not on the button that was pressed.
    let focus = crate::focus::use_focus();
    let first_key = format!("{group}-key-1");
    use_effect(use_reactive!(|clear| {
        digits.set(String::new());
        typed.set(false);
        if clear > 0 {
            focus.focus(&first_key);
        }
    }));
    let mut press = move |k: &str| {
        if disabled {
            return;
        }
        let mut d = digits.peek().clone();
        if k == "del" {
            d.pop();
        } else if d.len() < MAX_LEN {
            d.push_str(k);
        }
        digits.set(d);
    };
    let submit = move || {
        let d = digits.peek().clone();
        if !disabled && d.len() >= MIN_LEN {
            onsubmit.call(d);
        }
    };
    // Keys typed while a pad key has focus (consumed so it isn't also pressed).
    let on_key = Callback::new(move |key: String| -> bool {
        if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() {
            typed.set(true);
            press(&key);
            true
        } else if key == "Backspace" || key == "Delete" {
            press("del");
            true
        } else if key == "Enter" && *typed.peek() && digits.peek().len() >= MIN_LEN {
            submit();
            true
        } else {
            false
        }
    });
    let count = digits.read().len();
    let ready = count >= MIN_LEN && !disabled;
    rsx! {
        div { class: "lm-pin",
            // Digits and Backspace also work with focus on the submit button.
            onkeydown: move |evt: KeyboardEvent| {
                let key = evt.key().to_string();
                if key != "Enter" && on_key.call(key) {
                    evt.prevent_default();
                    evt.stop_propagation();
                }
            },
            div { class: "lm-pin-dots", role: "status", "aria-live": "polite",
                "aria-label": t("pin.entered").replace("{n}", &count.to_string()),
                for i in 0..count.max(MIN_LEN) {
                    span { key: "{i}", class: "lm-pin-dot", "data-on": if i < count { "true" } else { "false" } }
                }
            }
            div { class: "lm-pin-keys", role: "group", "aria-label": "{t(\"pin.keys\")}",
                for k in KEYS {
                    if k.is_empty() {
                        span { key: "{k}-blank", class: "lm-pin-key lm-pin-blank", "aria-hidden": "true" }
                    } else {
                        Focusable { key: "{k}", id: format!("{group}-key-{k}"), group: group.clone(), class: "lm-pin-key",
                            label: if k == "del" { t("pin.delete").to_string() } else { k.to_string() },
                            onactivate: move |_| press(k), onkey: on_key,
                            if k == "del" { IconView { icon: Icon::Erase } } else { "{k}" }
                        }
                    }
                }
            }
            div { class: "lm-form-actions lm-pin-actions",
                Button { id: format!("{group}-submit"), group: Some(group.clone()), primary: true, disabled: !ready,
                    label: submit_label, onactivate: move |_| submit() }
            }
        }
    }
}

/// The PIN pad with its answers: what's wrong, how many tries are left, how
/// long to wait. `onopen` runs when the PIN was right.
#[component]
fn PinEntry(group: String, onopen: EventHandler<()>) -> Element {
    let mut kids = use_kids();
    let mut message = use_signal(|| None::<String>);
    let mut clear = use_signal(|| 0u32);
    rsx! {
        PinPad { group, submit_label: t("pin.unlock").to_string(), clear: clear(),
            onsubmit: move |entered: String| {
                match kids.try_unlock(&entered) {
                    Unlock::Opened => {
                        message.set(None);
                        onopen.call(());
                    }
                    Unlock::Wrong { left } => {
                        message.set(Some(crate::i18n::count(left as usize, "pin.wrong_one", "pin.wrong_many")));
                        clear += 1;
                    }
                    Unlock::Wait(secs) => {
                        message.set(Some(wait_text(secs)));
                        clear += 1;
                    }
                }
            } }
        if let Some(m) = message() { p { class: "lm-form-error", role: "alert", "{m}" } }
    }
}

/// Shown instead of a screen a locked kid profile can't open. The right PIN
/// opens it (and everything else) for a few minutes.
#[component]
pub fn PinGate() -> Element {
    let nav = navigator();
    let signed_in = crate::session::use_connection().active.read().is_some();
    rsx! {
        // Takes focus from the top bar (the account button that led here), so
        // typed digits reach the pad straight away.
        FocusWhenReady { id: "pin-gate-key-1".to_string() }
        div { class: "lm-form lm-glass lm-pin-gate",
            h1 { "{t(\"pin.gate_title\")}" }
            p { class: "lm-form-intro",
                if signed_in { "{t(\"pin.gate_intro\")}" } else { "{t(\"pin.gate_intro_shared\")}" }
            }
            PinEntry { group: "pin-gate".to_string(), onopen: |_| {} }
            div { class: "lm-form-footer",
                Button { id: "pin-gate-home", group: Some("pin-gate".to_string()), label: t("pin.back_home").to_string(),
                    onactivate: move |_| { nav.replace(Route::Home {}); } }
                // Forgot the PIN: signing in with another account (its own
                // password) leaves the kid profile without it.
                Button { id: "pin-gate-other", group: Some("pin-gate".to_string()), label: t("pin.other_account").to_string(),
                    onactivate: move |_| { nav.push(Route::Connect {}); } }
            }
        }
    }
}

/// Asks for the PIN before opening `name`'s profile from the profile screen.
/// `onpassword` is for someone who forgot the PIN: their own password works.
#[component]
pub fn PinDialog(
    name: String,
    onopen: EventHandler<()>,
    onpassword: EventHandler<()>,
    onclose: EventHandler<()>,
) -> Element {
    let scope = "pin-profile".to_string();
    rsx! {
        Dialog { scope: scope.clone(), title: t("pin.gate_title").to_string(),
            initial: "pin-profile-key-1".to_string(), onclose: move |_| onclose.call(()),
            p { class: "lm-hint", {t("pin.profile_intro").replace("{name}", &name)} }
            PinEntry { group: scope.clone(), onopen: move |_| onopen.call(()) }
            div { class: "lm-form-footer",
                Button { id: "pin-profile-password", group: Some(scope), label: t("entry.use_password").to_string(),
                    onactivate: move |_| onpassword.call(()) }
            }
        }
    }
}

/// "Try again in 2 minutes" / "in 30 seconds".
fn wait_text(secs: u64) -> String {
    if secs >= 60 {
        let mins = secs.div_ceil(60) as usize;
        crate::i18n::count(mins, "pin.wait_minute", "pin.wait_minutes")
    } else {
        t("pin.wait_seconds").replace("{n}", &secs.to_string())
    }
}

/// Sets or changes the device PIN: enter it, then once more to confirm.
/// `ondone` runs after it's saved.
#[component]
pub fn PinSetup(onclose: EventHandler<()>, ondone: EventHandler<()>) -> Element {
    let mut kids = use_kids();
    let mut first = use_signal(|| None::<String>);
    let mut message = use_signal(|| None::<String>);
    let mut clear = use_signal(|| 0u32);
    let scope = "pin-setup".to_string();
    let confirming = first().is_some();
    let intro = t(if confirming {
        "pin.confirm_intro"
    } else {
        "pin.set_intro"
    });
    rsx! {
        Dialog { scope: scope.clone(), title: t(if kids.has_pin() { "pin.change_title" } else { "pin.set_title" }).to_string(),
            initial: "pin-setup-key-1".to_string(), onclose: move |_| onclose.call(()),
            p { class: "lm-hint", "{intro}" }
            PinPad { group: scope.clone(), clear: clear(),
                submit_label: t(if confirming { "pin.save" } else { "pin.next" }).to_string(),
                onsubmit: move |entered: String| {
                    let Some(want) = first.peek().clone() else {
                        first.set(Some(entered));
                        message.set(None);
                        clear += 1;
                        return;
                    };
                    if entered != want {
                        first.set(None);
                        message.set(Some(t("pin.mismatch").to_string()));
                        clear += 1;
                        return;
                    }
                    match kids.set_pin(&entered) {
                        Ok(()) => ondone.call(()),
                        Err(PinError::Invalid) => message.set(Some(t("pin.invalid").to_string())),
                        Err(PinError::NoRandom | PinError::NotSaved) => message.set(Some(t("pin.not_saved").to_string())),
                    }
                } }
            if let Some(m) = message() { p { class: "lm-form-error", role: "alert", "{m}" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_read_in_seconds_then_minutes() {
        assert_eq!(wait_text(30), "Too many tries. Try again in 30 seconds.");
        assert_eq!(wait_text(60), "Too many tries. Try again in 1 minute.");
        assert_eq!(wait_text(61), "Too many tries. Try again in 2 minutes.");
    }

    #[test]
    fn the_pad_has_every_digit_once() {
        for d in 0..=9 {
            let s = d.to_string();
            assert_eq!(KEYS.iter().filter(|k| **k == s).count(), 1);
        }
    }
}
