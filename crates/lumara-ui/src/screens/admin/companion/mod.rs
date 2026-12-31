//! The Companion plugin's own settings, as a Lumara screen (Server > Plugins >
//! Lumara Companion > Settings). The same settings are on the plugin's page in
//! the standard dashboard.
//!
//! A menu of parts, one file each: `web` (which web app opens), `look` (the
//! sign-in screens), `services` (Seerr, the *arr apps, ratings, Jellystat),
//! `rules` (requests, the calendar and tags), `maintenance`, and the Household
//! page the Server screen already has. Each part saves itself through its own
//! plugin endpoint; see `lumara_core::admin::companion` for the shapes.
//!
//! Addresses and keys only ever go to the server. What comes back says whether
//! one is saved, never what it is.

mod look;
mod maintenance;
mod rules;
mod services;
mod web;

use dioxus::prelude::*;
use lumara_core::admin::companion::CompanionSettings;
use lumara_core::http::Method;
use serde::Serialize;

use super::household::Household;
use super::{use_admin, use_unsaved};
use crate::components::ConfirmDialog;
use crate::controls::{DraftEdit, SaveBar, draft_editor};
use crate::focus::{Focusable, use_focus};
use crate::form::FormFactor;
use crate::i18n::t;
use crate::session::{Connection, use_connection};

/// The parts of the plugin's settings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Web,
    Look,
    Services,
    Rules,
    Household,
    Maintenance,
}

/// Menu order: focus id, part and name.
const PARTS: [(&str, Part, &str); 6] = [
    ("companion-web", Part::Web, "companion.web"),
    ("companion-look", Part::Look, "companion.look"),
    ("companion-services", Part::Services, "companion.services"),
    ("companion-rules", Part::Rules, "companion.rules"),
    ("companion-household", Part::Household, "admin.household"),
    (
        "companion-maintenance",
        Part::Maintenance,
        "companion.maintenance",
    ),
];

/// What the parts share.
#[derive(Clone, Copy)]
struct Shared {
    /// The plugin's settings as they're saved. Always there: the screen shows
    /// the parts once they're read.
    saved: Signal<Option<CompanionSettings>>,
}

/// One part's form: what's saved, what's on screen, and saving it.
struct Form<T: 'static> {
    draft: Signal<Option<T>>,
    saved: Signal<Option<T>>,
    busy: Signal<bool>,
    /// A line under the heading, and whether it's good news.
    message: Signal<Option<(&'static str, bool)>>,
    save: Signal<bool>,
}

impl<T> Clone for Form<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Form<T> {}

impl<T: Clone + PartialEq + 'static> Form<T> {
    /// What's on screen.
    fn now(&self) -> Option<T> {
        self.draft.read().clone()
    }

    fn dirty(&self) -> bool {
        *self.draft.read() != *self.saved.read()
    }

    /// Changes the draft.
    fn edit(&self) -> DraftEdit<T> {
        draft_editor(self.draft)
    }

    /// The message line and, with something to save, the bar. `problem` says
    /// why it can't be saved yet.
    fn footer(mut self, id: &str, problem: Option<String>) -> Element {
        let message = (self.message)();
        let id = id.to_string();
        rsx! {
            if let Some((key, ok)) = message {
                p { class: if ok { "lm-hint" } else { "lm-form-error" }, role: if ok { "status" } else { "alert" }, "{t(key)}" }
            }
            if self.dirty() {
                SaveBar { id, busy: (self.busy)(), blocked: problem.is_some(), note: problem,
                    onsave: move |_| self.save.set(true),
                    ondiscard: move |_| { let back = self.saved.peek().clone(); self.draft.set(back); } }
            }
        }
    }
}

/// A form for one part. `read` takes it out of the plugin's settings, `write`
/// puts it back once `PUT /Lumara/{path}` accepted it.
fn use_form<T: Clone + PartialEq + Serialize + 'static>(
    path: &'static str,
    read: fn(&CompanionSettings) -> T,
    write: fn(&mut CompanionSettings, T),
) -> Form<T> {
    let conn = use_connection();
    let companion = crate::companion::use_companion();
    let mut shared = use_context::<Shared>().saved;
    let first = use_hook(|| shared.peek().as_ref().map(read));
    let again = first.clone();
    let mut form = Form {
        draft: use_signal(|| first),
        saved: use_signal(|| again),
        busy: use_signal(|| false),
        message: use_signal(|| None),
        save: use_signal(|| false),
    };
    use_effect(move || {
        if !(form.save)() {
            return;
        }
        form.save.set(false);
        let Some(next) = form.draft.peek().clone() else {
            return;
        };
        form.busy.set(true);
        form.message.set(None);
        spawn(async move {
            if put(conn, path, &next).await {
                shared.with_mut(|s| {
                    if let Some(s) = s.as_mut() {
                        write(s, next.clone());
                    }
                });
                form.saved.set(Some(next));
                form.message.set(Some(("plugin.saved", true)));
                // Banner, colors and the like follow in this app at once.
                companion.refresh_info();
            } else {
                form.message.set(Some(("plugin.save_failed", false)));
            }
            form.busy.set(false);
        });
    });
    use_unsaved(form.dirty());
    form
}

/// Sends `body` to one of the plugin's endpoints.
async fn put(conn: Connection, path: &str, body: &impl Serialize) -> bool {
    let (Some(server), Ok(body)) = (conn.server(), serde_json::to_string(body)) else {
        return false;
    };
    server
        .companion_call(Method::Put, path, Some(body))
        .await
        .is_ok()
}

/// The settings, with their menu.
#[component]
pub(super) fn CompanionSettingsScreen(plugin: String) -> Element {
    let conn = use_connection();
    let focus = use_focus();
    let app = crate::state::use_app();
    let mut unsaved = use_admin().unsaved;
    let mut saved = use_context_provider(|| Shared {
        saved: Signal::new(None),
    })
    .saved;
    let mut failed = use_signal(|| false);
    let mut part = use_signal(|| Part::Web);
    let mut pending = use_signal(|| None::<Part>);
    use_hook(move || {
        spawn(async move {
            let read = async {
                let server = conn.server()?;
                let config = server
                    .plugin_settings()?
                    .plugin_config(&plugin)
                    .await
                    .ok()?;
                serde_json::from_str::<CompanionSettings>(&config.to_json()).ok()
            }
            .await;
            match read {
                Some(s) => saved.set(Some(s)),
                None => failed.set(true),
            }
        });
    });
    if failed() {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    }
    if saved.read().is_none() {
        return rsx! { crate::fault::screens::Loading {} };
    }
    let side = app.form() != FormFactor::Touch;
    let group = if side {
        "companion-menu"
    } else {
        "companion-tabs"
    };
    let open_id = PARTS
        .iter()
        .find(|(_, p, _)| *p == part())
        .map(|(id, _, _)| *id);
    rsx! {
        div { class: if side { "lm-settings lm-admin-frame" } else { "" },
            div { class: if side { "lm-settings-nav lm-glass" } else { "lm-seasons lm-admin-tabs" }, role: "tablist",
                "aria-label": "{t(\"plugin.settings\")}", "aria-orientation": if side { "vertical" } else { "horizontal" },
                for (id, which, key) in PARTS {
                    Focusable { key: "{id}", id: id.to_string(), group: group.to_string(),
                        class: if side { "lm-section-link" } else { "lm-nav-item" }, role: "tab", current: part() == which,
                        onactivate: move |_| if which != *part.peek() {
                            if *unsaved.peek() { pending.set(Some(which)); } else { part.set(which); }
                        },
                        "{t(key)}"
                    }
                }
            }
            div { class: "lm-admin-panel",
                onfocusin: move |_| if side && let Some(open) = open_id { focus.remember(group, open) },
                match part() {
                    Part::Web => rsx! { web::WebApp {} },
                    Part::Look => rsx! { look::Look {} },
                    Part::Services => rsx! { services::Services {} },
                    Part::Rules => rsx! { rules::Rules {} },
                    Part::Household => rsx! { Household {} },
                    Part::Maintenance => rsx! { maintenance::Maintenance {} },
                }
            }
        }
        if let Some(next) = pending() {
            ConfirmDialog { scope: "companion-leave".to_string(), title: t("admin.discard_title").to_string(),
                body: t("admin.discard_body_page").to_string(), action: t("admin.discard").to_string(), danger: true,
                onconfirm: move |_| { pending.set(None); unsaved.set(false); part.set(next); },
                onclose: move |_| pending.set(None) }
        }
    }
}
