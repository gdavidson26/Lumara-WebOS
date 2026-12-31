//! Changing who's watching without signing anyone out.
//!
//! Everyone who signed in on this device stays signed in until they sign out,
//! so switching between them is one press: the name in the top bar opens
//! [`ProfileMenu`], which lists them. "Someone else" goes to the full "Who's
//! watching?" screen, for people who haven't signed in here yet.
//!
//! Only the saved access token is used for this (from the vault, see
//! [`crate::session`]); no password is kept. When the token isn't there any
//! more, on a plain-http page that was reloaded without "Keep me signed in",
//! [`switch_to`] opens the sign-in screen for that person instead. A kid
//! profile's PIN comes first: the bar doesn't offer the menu while it's locked
//! ([`crate::kids`]).

use dioxus::prelude::*;
use lumara_core::error::{CoreError, CoreResult};

use crate::app::{Route, go_home};
use crate::components::{Dialog, DialogAction};
use crate::focus::use_focus;
use crate::hidden_profiles::HiddenProfiles;
use crate::i18n::t;
use crate::icons::Icon;
use crate::kids::{KidLock, use_kids};
use crate::screens::entry::after_server;
use crate::session::{Account, Connection, use_connection};

/// Focus group of the menu, and the start of its focus ids.
const MENU: &str = "profile-menu";

/// Makes a saved person the one who's watching, on their own Home screen.
/// Without a sign-in left on this device, asks for theirs.
pub async fn switch_to(
    mut conn: Connection,
    mut kids: KidLock,
    account: &Account,
) -> CoreResult<()> {
    match conn.activate(account).await {
        Ok(()) => {
            // A PIN entered before was for that profile, not for this one.
            kids.lock_now();
            go_home();
            Ok(())
        }
        Err(CoreError::Unauthorized) => {
            conn.ask_for(account).await?;
            navigator().push(Route::SignInAs {});
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Who the menu lists: the people signed in on this device, those on the
/// server in use first. Someone taken off "Who's watching?" isn't offered here
/// either, unless they're the one watching.
fn people(accounts: &[Account], active: &Account, hidden: &HiddenProfiles) -> Vec<Account> {
    let shown =
        |a: &&Account| a.key() == active.key() || !hidden.is_hidden(&a.server_id, &a.user_id);
    let (mut here, elsewhere): (Vec<_>, Vec<_>) = accounts
        .iter()
        .filter(shown)
        .cloned()
        .partition(|a| a.server_id == active.server_id);
    here.extend(elsewhere);
    here
}

/// Focus id of a person's row.
fn row(a: &Account) -> String {
    format!("{MENU}-{}-{}", a.server_id, a.user_id)
}

/// The menu under the name in the top bar.
#[component]
pub fn ProfileMenu(active: Account, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let kids = use_kids();
    let nav = navigator();
    let focus = use_focus();
    // The row that's working: the server is only asked for someone else.
    let mut busy = use_signal(|| None::<String>);
    let mut error = use_signal(|| None::<String>);
    let people = use_hook(|| people(&conn.accounts.peek(), &active, &HiddenProfiles::load()));
    let several_servers = people.iter().any(|a| a.server_id != active.server_id);
    // Switching is why it was opened, so it starts on the next person.
    let first = people.iter().find(|a| a.key() != active.key()).map(row);
    let others = format!("{MENU}-others");
    let label = |id: &str, name: &str| {
        if busy.read().as_deref() == Some(id) {
            t("connect.checking").to_string()
        } else {
            name.to_string()
        }
    };

    rsx! {
        Dialog { scope: MENU, title: t("profiles.menu").to_string(), under: "nav-account", end: true,
            initial: first.unwrap_or(others.clone()),
            onclose: move |_| onclose.call(()),
            for a in people {
                DialogAction { key: "{a.key()}", id: row(&a), group: MENU, person: a.user_name.clone(),
                    label: label(&row(&a), &a.user_name),
                    detail: several_servers.then(|| a.server_name.clone()),
                    checked: a.key() == active.key(),
                    onactivate: {
                        let here = a.key() == active.key();
                        let focus = focus.clone();
                        move |_| {
                            if here {
                                onclose.call(());
                                return;
                            }
                            if busy.peek().is_some() {
                                return;
                            }
                            busy.set(Some(row(&a)));
                            error.set(None);
                            let (a, focus) = (a.clone(), focus.clone());
                            spawn(async move {
                                match switch_to(conn, kids, &a).await {
                                    Ok(()) => {
                                        focus.leave_modal(MENU);
                                        onclose.call(());
                                    }
                                    Err(e) => error.set(Some(crate::fault::error_text(&e))),
                                }
                                busy.set(None);
                            });
                        }
                    } }
            }
            if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
            div { class: "lm-dialog-divider" }
            DialogAction { id: others.clone(), group: MENU, icon: Icon::Plus,
                label: label(&others, t("entry.someone_else")),
                onactivate: {
                    let focus = focus.clone();
                    let address = active.server_url.clone();
                    move |_| {
                        if busy.peek().is_some() {
                            return;
                        }
                        busy.set(Some(others.clone()));
                        error.set(None);
                        let (address, focus) = (address.clone(), focus.clone());
                        spawn(async move {
                            let mut conn = conn;
                            match conn.check_known_server(&address).await {
                                Ok(()) => {
                                    focus.leave_modal(MENU);
                                    onclose.call(());
                                    nav.push(after_server(&conn));
                                }
                                Err(e) => error.set(Some(crate::fault::error_text(&e))),
                            }
                            busy.set(None);
                        });
                    }
                } }
            DialogAction { id: format!("{MENU}-accounts"), group: MENU, icon: Icon::Settings,
                label: t("profiles.manage").to_string(),
                onactivate: move |_| {
                    focus.leave_modal(MENU);
                    onclose.call(());
                    nav.push(Route::Accounts {});
                } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(server: &str, user: &str) -> Account {
        Account {
            server_url: format!("http://{server}:8096/"),
            server_id: server.into(),
            server_name: server.into(),
            user_id: user.into(),
            user_name: user.into(),
            device_id: "d".into(),
        }
    }

    #[test]
    fn people_on_the_server_in_use_come_first() {
        let all = [
            account("cabin", "z"),
            account("nas", "a"),
            account("nas", "b"),
        ];
        let listed = people(&all, &all[2], &HiddenProfiles::default());
        let ids: Vec<_> = listed.iter().map(|a| a.user_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "z"]);
    }

    #[test]
    fn hidden_people_are_left_out_except_whoever_is_watching() {
        let all = [account("nas", "a"), account("nas", "b")];
        let mut hidden = HiddenProfiles::default();
        hidden.toggle("nas", "a");
        assert_eq!(people(&all, &all[1], &hidden), [all[1].clone()]);
        assert_eq!(people(&all, &all[0], &hidden).len(), 2);
    }
}
