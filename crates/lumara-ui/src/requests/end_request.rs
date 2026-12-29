//! Asking first before a request is declined, withdrawn or removed. With a
//! remote these sit right beside Approve, and OK pressed once too often would
//! otherwise turn down whatever was selected next.

use dioxus::prelude::*;
use lumara_core::requests::{RequestInfo, RequestStatus};
use lumara_integrations::RequestAction;

use crate::components::ConfirmDialog;
use crate::i18n::t;

/// The button that ends `r` for the person looking at it: their own that is
/// still waiting is withdrawn, any other is removed.
pub fn cancel_label(r: &RequestInfo) -> &'static str {
    t(if withdraws(r) {
        "requests.withdraw"
    } else {
        "requests.remove"
    })
}

fn withdraws(r: &RequestInfo) -> bool {
    r.mine && r.status == RequestStatus::Pending
}

/// Says what `action` does to `request` and carries it out on confirmation.
/// Not for [`RequestAction::Approve`], which happens at once.
#[component]
pub fn EndRequest(
    scope: String,
    request: RequestInfo,
    action: RequestAction,
    onconfirm: EventHandler<()>,
    onclose: EventHandler<()>,
) -> Element {
    let r = &request;
    let (title, body, label) = if action == RequestAction::Decline {
        (
            "requests.decline.title",
            t("requests.decline.body").replace("{who}", &r.requested_by),
            t("requests.decline"),
        )
    } else if withdraws(r) {
        (
            "requests.withdraw.title",
            t("requests.withdraw.body").to_string(),
            cancel_label(r),
        )
    } else {
        (
            "requests.remove.title",
            t("requests.remove.body").to_string(),
            cancel_label(r),
        )
    };
    rsx! {
        ConfirmDialog { scope, title: t(title).replace("{title}", &r.title), body, action: label.to_string(), danger: true,
            onconfirm: move |_| { onclose.call(()); onconfirm.call(()); },
            onclose: move |_| onclose.call(()) }
    }
}
