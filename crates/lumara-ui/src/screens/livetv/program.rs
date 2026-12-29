//! A guide programme's details: when and where it airs, its summary, and
//! (for accounts allowed to record) Record, Record series and Cancel.
//! Something on air also offers Watch now.

use dioxus::prelude::*;
use lumara_core::livetv::Program;

use crate::app::Route;
use crate::components::{Dialog, DialogAction};
use crate::i18n::t;
use crate::icons::Icon;
use crate::item_actions::use_item_actions;
use crate::session::use_connection;
use crate::time::{local_clock, local_day, now_unix};

const SCOPE: &str = "program";

#[component]
pub fn ProgramDialog(
    program: Program,
    onclose: EventHandler<()>,
    onchange: EventHandler<()>,
) -> Element {
    let conn = use_connection();
    let actions = use_item_actions();
    let nav = navigator();
    let pid = program.id.clone();
    // Fetched fresh so the recording state is current.
    let mut fresh = use_resource(move || {
        let pid = pid.clone();
        async move { conn.server()?.program(&pid).await.ok() }
    });
    let p = fresh.read().clone().flatten().unwrap_or(program);
    let policy = *conn.policy.read();
    let airing = p.airing_at(now_unix());
    let when = format!(
        "{} {} \u{2013} {}",
        local_day(p.start),
        local_clock(p.start),
        local_clock(p.end)
    );
    let mut detail = Vec::new();
    if let Some((s, e)) = p.season_episode {
        detail.push(format!("S{s} E{e}"));
    }
    if let Some(ep) = p.episode_title.clone() {
        detail.push(ep);
    }
    let g = SCOPE.to_string();

    // Runs a recording change, then refreshes this dialog and the guide.
    let change = move |fut: std::pin::Pin<
        Box<dyn std::future::Future<Output = lumara_core::CoreResult<()>>>,
    >,
                       done: &'static str| {
        spawn(async move {
            match fut.await {
                Ok(()) => {
                    actions.flash(t(done).to_string());
                    fresh.restart();
                    onchange.call(());
                }
                Err(e) => actions.flash(crate::fault::error_text(&e)),
            }
        });
    };
    let initial = Some(
        if airing {
            "program-watch"
        } else if policy.record {
            "program-record"
        } else {
            "program-close"
        }
        .to_string(),
    );
    let channel = p.channel_id.clone();
    let (rec_id, series_id) = (p.id.clone(), p.id.clone());
    let timer = p.timer_id.clone();
    let series_timer = p.series_timer_id.clone();
    rsx! {
        Dialog { scope: g.clone(), title: p.title.clone(), wide: true, initial, onclose: move |_| onclose.call(()),
            p { class: "lm-dialog-text lm-program-when", "{when}" }
            if !detail.is_empty() { p { class: "lm-dialog-text", "{detail.join(\" \u{00b7} \")}" } }
            if let Some(o) = p.overview.clone() { p { class: "lm-dialog-text", "{o}" } }
            div { class: "lm-dialog-divider" }
            if airing {
                DialogAction { id: "program-watch", group: g.clone(), icon: Icon::Play, label: t("livetv.watch_now").to_string(),
                    onactivate: move |_| { onclose.call(()); nav.push(Route::Player { id: channel.clone(), start: 0 }); } }
            }
            if policy.record {
                match timer {
                    Some(tid) => rsx! {
                        DialogAction { id: "program-record", group: g.clone(), icon: Icon::Close, danger: true,
                            label: t("livetv.cancel_recording").to_string(),
                            onactivate: move |_| {
                                let Some(s) = conn.server() else { return };
                                let tid = tid.clone();
                                change(Box::pin(async move { s.cancel_timer(&tid, false).await }), "livetv.done_cancelled");
                            } }
                    },
                    None => rsx! {
                        DialogAction { id: "program-record", group: g.clone(), icon: Icon::Record, label: t("livetv.record").to_string(),
                            detail: Some(t("livetv.record_detail").to_string()),
                            onactivate: move |_| {
                                let Some(s) = conn.server() else { return };
                                let id = rec_id.clone();
                                change(Box::pin(async move { s.record(&id, false).await }), "livetv.done_recording");
                            } }
                    },
                }
                if p.is_series {
                    match series_timer {
                        Some(sid) => rsx! {
                            DialogAction { id: "program-series", group: g.clone(), icon: Icon::Close, danger: true,
                                label: t("livetv.cancel_series").to_string(),
                                onactivate: move |_| {
                                    let Some(s) = conn.server() else { return };
                                    let sid = sid.clone();
                                    change(Box::pin(async move { s.cancel_timer(&sid, true).await }), "livetv.done_cancelled");
                                } }
                        },
                        None => rsx! {
                            DialogAction { id: "program-series", group: g.clone(), icon: Icon::Record, label: t("livetv.record_series").to_string(),
                                detail: Some(t("livetv.record_series_detail").to_string()),
                                onactivate: move |_| {
                                    let Some(s) = conn.server() else { return };
                                    let id = series_id.clone();
                                    change(Box::pin(async move { s.record(&id, true).await }), "livetv.done_series");
                                } }
                        },
                    }
                }
            }
        }
    }
}
