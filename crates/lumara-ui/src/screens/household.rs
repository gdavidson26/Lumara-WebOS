//! "Watching now": who in the household is watching what, for everyone, not
//! just admins. The Companion plugin serves the list (Jellyfin's own session
//! list is admin-only) once an admin turns the feature on; it never includes
//! the device or address, leaves out titles the viewer isn't allowed to see,
//! and skips people who turned sharing off here in Settings > Privacy.
//!
//! The row asks every 30 seconds while Home is open, and hides itself when
//! nobody else is watching, like other empty rows.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::CoreError;
use lumara_core::companion::{HouseholdEntry, HouseholdMe};
use lumara_core::http::Method;
use lumara_core::model::{ItemQuery, MediaItem};

use crate::companion::use_companion;
use crate::components::{CardStyle, Row};
use crate::controls::SwitchRow;
use crate::i18n::{row_label, t};
use crate::media::MediaCard;
use crate::session::use_connection;

/// How often the row asks again. Long enough not to load the server, short
/// enough that someone who just pressed Play shows up while you look.
const REFRESH: Duration = Duration::from_secs(30);

/// Whether the admin has the household view on (from the plugin's status).
fn household_on() -> bool {
    use_companion()
        .info
        .read()
        .as_ref()
        .is_some_and(|i| i.household)
}

/// The "Watching now" Home row.
#[component]
pub fn WatchingNowRow() -> Element {
    let conn = use_connection();
    let companion = use_companion();
    let on = household_on();
    let mut cards = use_signal(Vec::<(MediaItem, String)>::new);
    // Ticks every REFRESH; the resource below runs again on each tick and as
    // soon as the plugin's status arrives or changes.
    let mut tick = use_signal(|| 0u32);
    use_future(move || async move {
        loop {
            crate::time::sleep(REFRESH).await;
            tick += 1;
        }
    });
    let _refresh = use_resource(move || {
        let _ = tick();
        let enabled = companion.info.read().as_ref().is_some_and(|i| i.household);
        async move {
            if !enabled {
                cards.set(Vec::new());
                return;
            }
            let Some(server) = conn.server() else { return };
            // A failed ask keeps what's shown; the next one corrects it.
            if let Some(next) = load(&server).await {
                cards.set(next);
            }
        }
    });
    let list = cards.read().clone();
    if !on || list.is_empty() {
        return rsx! {};
    }
    rsx! {
        Row { id: "watching_now".to_string(), title: row_label("watching_now").to_string(),
            for (item, who) in list {
                MediaCard { key: "{item.id}-{who}", item: item.clone(), style: CardStyle::Landscape,
                    group: "watching_now".to_string(), focus_id: format!("watching-{}-{who}", item.id),
                    sub_text: who }
            }
        }
    }
}

/// The list with the titles behind it, or `None` when the ask failed. Titles
/// come from the viewer's own session in one request, so artwork and
/// visibility are exactly what the viewer gets everywhere else.
async fn load(server: &crate::session::Server) -> Option<Vec<(MediaItem, String)>> {
    let body = match server.companion_call(Method::Get, "Household", None).await {
        Ok(body) => body,
        // 404: the admin turned it off since the status was read.
        Err(CoreError::NoCompanion) => return Some(Vec::new()),
        Err(_) => return None,
    };
    let entries: Vec<HouseholdEntry> = serde_json::from_str(&body).ok()?;
    if entries.is_empty() {
        return Some(Vec::new());
    }
    let mut ids: Vec<String> = entries.iter().map(|e| e.item_id.clone()).collect();
    ids.sort();
    ids.dedup();
    let q = ItemQuery {
        limit: ids.len() as u32,
        ids,
        ..Default::default()
    };
    let found = server.items(&q).await.ok()?.items;
    Some(
        entries
            .iter()
            .filter_map(|e| {
                let item = found.iter().find(|i| i.id == e.item_id)?;
                Some((item.clone(), who_line(e)))
            })
            .collect(),
    )
}

/// "Ana" or "Ana · paused" under the card.
fn who_line(e: &HouseholdEntry) -> String {
    if e.paused {
        t("household.paused").replace("{name}", &e.user_name)
    } else {
        e.user_name.clone()
    }
}

/// Settings > Privacy: "Show what I'm watching" (only when the admin has the
/// household view on). Saved on the server, since other people's devices
/// need to know.
#[component]
pub fn ShareSwitch() -> Element {
    let conn = use_connection();
    let actions = crate::item_actions::use_item_actions();
    let on = household_on();
    let mut me = use_signal(|| None::<HouseholdMe>);
    let mut busy = use_signal(|| false);
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            if let Ok(body) = server
                .companion_call(Method::Get, "Household/Me", None)
                .await
                && let Ok(m) = serde_json::from_str::<HouseholdMe>(&body)
            {
                me.set(Some(m));
            }
        });
    });
    let Some(current) = me() else {
        return rsx! {};
    };
    if !on || !current.enabled {
        return rsx! {};
    }
    let change = move |want: bool| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let body = serde_json::json!({ "Share": want }).to_string();
            match server
                .companion_call(Method::Put, "Household/Me", Some(body))
                .await
            {
                Ok(text) => {
                    if let Ok(m) = serde_json::from_str::<HouseholdMe>(&text) {
                        me.set(Some(m));
                    }
                }
                Err(_) => actions.flash(t("household.share_failed").to_string()),
            }
            busy.set(false);
        });
    };
    rsx! {
        SwitchRow { id: "privacy-household-share", label: t("household.share").to_string(), on: current.share,
            help: Some(t("household.share_help").to_string()), disabled: busy(), onchange: change }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_parse_and_read_naturally() {
        let list: Vec<HouseholdEntry> = serde_json::from_str(
            r#"[{"UserId":"a","UserName":"Ana","ItemId":"i","Name":"Pilot","SeriesName":"Lumen Street","SeriesId":"s",
                 "Kind":"Episode","Paused":true,"PositionTicks":10,"RuntimeTicks":20}]"#,
        )
        .unwrap();
        assert_eq!(list[0].series_name.as_deref(), Some("Lumen Street"));
        assert_eq!(who_line(&list[0]), "Ana \u{00b7} paused");
        let playing = HouseholdEntry {
            paused: false,
            ..list[0].clone()
        };
        assert_eq!(who_line(&playing), "Ana");
    }
}
