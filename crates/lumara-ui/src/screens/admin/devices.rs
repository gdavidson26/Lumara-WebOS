//! The Devices tab: every device that has signed in to the server, with the
//! app, who used it last and when. Admins can give a device a clearer name
//! ("Living room TV") or remove it, which signs it out (whoever uses it signs
//! in again). The device this admin is using is marked and can't be removed
//! from here, so nobody signs themselves out by accident.
//!
//! Jellyfin 12.2 lists a device once per person who has signed in on it (same
//! id each time), so the list is keyed by position. Removing a device removes
//! it for everyone who used it; the confirmation says it signs the device out.
//!
//! Changes run in this tab's scope through `op` (see `ConfirmDialog`).

use dioxus::prelude::*;
use lumara_core::admin::accounts::Device;

use crate::components::{Button, ConfirmDialog, Dialog};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;
use crate::time::local_when;

/// Longest custom device name.
const MAX_NAME: usize = 64;

#[derive(Clone, PartialEq)]
enum Op {
    Rename(String, String),
    Remove(String),
}

/// The Devices tab.
#[component]
pub(super) fn Devices() -> Element {
    let conn = use_connection();
    let mut list = use_signal(|| None::<Result<Vec<Device>, ()>>);
    let mut rev = use_signal(|| 0u32);
    let mut renaming = use_signal(|| None::<Device>);
    let mut new_name = use_signal(String::new);
    let mut removing = use_signal(|| None::<Device>);
    let mut message = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);
    let mut op = use_signal(|| None::<Op>);
    use_effect(move || {
        let _ = rev();
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                list.set(Some(Err(())));
                return;
            };
            list.set(Some(admin.devices().await.map_err(|_| ())));
        });
    });
    use_effect(move || {
        let Some(next) = op() else { return };
        op.set(None);
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(admin) = server.accounts() else {
                return;
            };
            let ok = match &next {
                Op::Rename(id, name) => admin.rename_device(id, name).await.is_ok(),
                Op::Remove(id) => admin.delete_device(id).await.is_ok(),
            };
            message.set(Some(
                t(match (&next, ok) {
                    (Op::Rename(..), true) => "admin.device_renamed",
                    (Op::Remove(_), true) => "admin.device_removed",
                    _ => "admin.change_failed",
                })
                .to_string(),
            ));
            busy.set(false);
            renaming.set(None);
            removing.set(None);
            rev += 1;
        });
    });

    let mine = conn
        .active
        .read()
        .as_ref()
        .map(|a| a.device_id.clone())
        .unwrap_or_default();
    let body = match list() {
        None => rsx! { crate::fault::screens::Loading { } },
        Some(Err(())) => {
            rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } }
        }
        Some(Ok(devices)) => rsx! {
            if devices.is_empty() { p { class: "lm-hint", "{t(\"admin.no_devices\")}" } }
            div { class: "lm-admin-list", role: "list",
                // Jellyfin lists a device once per person who signed in on it,
                // so ids repeat: key and name the cards by position.
                for (i, d) in devices.into_iter().enumerate() {
                    DeviceCard { key: "{i}", index: i, this_one: d.id == mine, busy: busy(), device: d.clone(),
                        onrename: move |d: Device| { new_name.set(d.name.clone()); renaming.set(Some(d)); },
                        onremove: move |d: Device| removing.set(Some(d)) }
                }
            }
        },
    };
    let rename_go = Callback::new(move |_: ()| {
        let Some(d) = renaming.peek().clone() else {
            return;
        };
        let name = new_name.peek().trim().to_string();
        op.set(Some(Op::Rename(d.id, name)));
    });
    rsx! {
        div { class: "lm-admin-devices",
            p { class: "lm-hint", "{t(\"admin.devices_intro\")}" }
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            {body}
            if let Some(d) = renaming() {
                Dialog { scope: "admin-device-rename".to_string(), title: t("admin.device_rename_title").to_string(),
                    initial: "admin-device-rename-name".to_string(), onclose: move |_| renaming.set(None),
                    p { class: "lm-dialog-text", "{t(\"admin.device_rename_body\")}" }
                    TextField { id: "admin-device-rename-name", group: Some("admin-device-rename".to_string()),
                        label: t("admin.device_name").to_string(), value: new_name(), maxlength: Some(MAX_NAME as u32),
                        placeholder: d.name.clone(),
                        oninput: move |v: String| new_name.set(v), onsubmit: move |_| rename_go.call(()) }
                    div { class: "lm-form-actions",
                        Button { id: "admin-device-rename-go", group: "admin-device-rename".to_string(), primary: true,
                            disabled: busy(), label: t("admin.save").to_string(), onactivate: move |_| rename_go.call(()) }
                        Button { id: "admin-device-rename-cancel", group: "admin-device-rename".to_string(),
                            label: t("reviews.cancel").to_string(), onactivate: move |_| renaming.set(None) }
                    }
                }
            }
            if let Some(d) = removing() {
                ConfirmDialog { scope: "admin-device-remove".to_string(),
                    title: t("admin.device_remove_title").replace("{name}", &d.name),
                    body: t("admin.device_remove_body").to_string(),
                    action: t("admin.device_remove").to_string(), danger: true, busy: busy(),
                    onconfirm: move |_| op.set(Some(Op::Remove(d.id.clone()))),
                    onclose: move |_| removing.set(None) }
            }
        }
    }
}

/// One device: name, app, last user and when, Rename and Remove.
#[component]
fn DeviceCard(
    device: Device,
    index: usize,
    this_one: bool,
    busy: bool,
    onrename: EventHandler<Device>,
    onremove: EventHandler<Device>,
) -> Element {
    let app = [device.app.as_str(), device.app_version.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let when = device.last_active.as_deref().map(local_when);
    let (d1, d2) = (device.clone(), device.clone());
    rsx! {
        article { class: "lm-admin-card", role: "listitem",
            div { class: "lm-admin-card-head",
                h3 { class: "lm-admin-title", "{device.name}" }
                if this_one { span { class: "lm-status-pill", "data-status": "current", "{t(\"admin.this_device\")}" } }
            }
            p { class: "lm-admin-status",
                if !app.is_empty() { span { "{app}" } }
                if !device.last_user.is_empty() { span { "{device.last_user}" } }
                if let Some(w) = when { span { "{w}" } }
            }
            div { class: "lm-form-actions",
                Button { id: "admin-device-rename-{index}", disabled: busy, label: t("admin.rename").to_string(),
                    aria_label: t("admin.device_rename_named").replace("{name}", &device.name),
                    onactivate: move |_| onrename.call(d1.clone()) }
                if !this_one {
                    Button { id: "admin-device-remove-{index}", danger: true, disabled: busy, label: t("admin.device_remove").to_string(),
                        aria_label: t("admin.device_remove_named").replace("{name}", &device.name),
                        onactivate: move |_| onremove.call(d2.clone()) }
                }
            }
        }
    }
}
