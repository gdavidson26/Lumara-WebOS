//! The Live TV library: Guide, Channels, Recordings and Scheduled tabs.
//!
//! Opened from the server's Live TV library tile. The guide is a time grid
//! (channels down, time across) that the D-pad moves through like any other
//! grid; channels and recordings are tiles; scheduled recordings are a list
//! with Cancel. Recording tabs only show for accounts allowed to record.

mod channels;
mod guide;
mod program;
mod recordings;

use dioxus::prelude::*;

use crate::app::use_initial_focus;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::session::use_connection;

/// Which tab is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Guide,
    Channels,
    Recordings,
    Scheduled,
}

/// The Live TV screen, `name` being the library's name.
#[component]
pub fn LiveTv(name: String) -> Element {
    let conn = use_connection();
    let mut tab = use_signal(|| Tab::Guide);
    use_initial_focus("livetv-tab-guide");
    let policy = *conn.policy.read();
    if !policy.live_tv {
        return rsx! {
            header { class: "lm-page-head", h1 { "{name}" } }
            p { class: "lm-hint", "{t(\"livetv.not_allowed\")}" }
        };
    }
    let mut tabs = vec![
        (Tab::Guide, "guide", t("livetv.guide")),
        (Tab::Channels, "channels", t("livetv.channels")),
        (Tab::Recordings, "recordings", t("livetv.recordings")),
    ];
    if policy.record {
        tabs.push((Tab::Scheduled, "scheduled", t("livetv.scheduled")));
    }
    rsx! {
        header { class: "lm-page-head", h1 { "{name}" } }
        div { class: "lm-seasons", role: "tablist",
            for (id, key, label) in tabs {
                Focusable { key: "{key}", id: format!("livetv-tab-{key}"), group: "livetv-tabs".to_string(),
                    class: "lm-nav-item", current: tab() == id, role: "tab",
                    onactivate: move |_| tab.set(id),
                    "{label}"
                }
            }
        }
        match tab() {
            Tab::Guide => rsx! { guide::Guide {} },
            Tab::Channels => rsx! { channels::Channels {} },
            Tab::Recordings => rsx! { recordings::Recordings {} },
            Tab::Scheduled => rsx! { recordings::Scheduled {} },
        }
    }
}
