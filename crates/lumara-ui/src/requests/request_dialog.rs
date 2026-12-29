//! The request dialog: which seasons (shows), and for people Seerr lets pick,
//! which server, quality profile and folder. Shows the person's remaining
//! request quota when Seerr limits it. The request goes to Seerr as them.

use dioxus::prelude::*;
use lumara_core::requests::{NewRequest, QuotaInfo, ServerOption, TitleDetails};

use super::{gateway, use_requests};
use crate::components::{Button, Dialog, DialogAction};
use crate::i18n::t;
use crate::icons::Icon;
use crate::session::use_connection;

/// Asks Seerr for a title (or some of its seasons). `is4k` requests the 4K copy.
#[component]
pub fn RequestDialog(details: TitleDetails, is4k: bool, onclose: EventHandler<()>) -> Element {
    let conn = use_connection();
    let requests = use_requests();
    let actions = crate::item_actions::use_item_actions();
    let tv = details.item.is_tv();
    let requestable: Vec<u32> = if tv {
        details
            .seasons
            .iter()
            .filter(|s| {
                s.number > 0
                    && s.episodes > 0
                    && !s.requested
                    && if is4k {
                        s.status4k.requestable()
                    } else {
                        s.status.requestable()
                    }
            })
            .map(|s| s.number)
            .collect()
    } else {
        Vec::new()
    };
    let all = requestable.clone();
    let mut chosen = use_signal(move || all.clone());
    let mut sending = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let advanced = requests.features.read().advanced;
    let media = details.item.media_type.clone();
    let media_for_opts = media.clone();
    let options = use_resource(move || {
        let media = media_for_opts.clone();
        async move {
            if !advanced {
                return None;
            }
            gateway(&conn.server()?).options(&media, is4k).await.ok()
        }
    });
    let quota = use_resource(move || async move { gateway(&conn.server()?).quota().await.ok() });
    let mut server_pick = use_signal(|| None::<u64>);
    let mut profile_pick = use_signal(|| None::<u64>);
    let mut folder_pick = use_signal(|| None::<String>);

    let servers: Vec<ServerOption> = options.read().clone().flatten().unwrap_or_default();
    let server = server_pick()
        .and_then(|id| servers.iter().find(|s| s.id == id))
        .or_else(|| servers.iter().find(|s| s.is_default))
        .or(servers.first())
        .cloned();
    let profile = profile_pick().or(server.as_ref().and_then(|s| s.default_profile_id));
    let folder = folder_pick().or(server.as_ref().and_then(|s| s.default_root_folder.clone()));

    let quota_line = quota
        .read()
        .as_ref()
        .copied()
        .flatten()
        .and_then(|q: QuotaInfo| quota_text(if tv { q.tv } else { q.movie }, tv));

    let title = details.item.title.clone();
    let heading = t(if is4k {
        "requests.dialog.title_4k"
    } else {
        "requests.dialog.title"
    })
    .replace("{title}", &title);
    let tmdb = details.item.tmdb_id;
    let picked = chosen();
    let nothing = tv && picked.is_empty();
    let none_left = requestable.is_empty();
    let (server_for_send, folder_for_send, requestable_for_send) =
        (server.clone(), folder.clone(), requestable.clone());
    let submit = move |_| {
        if *sending.peek() {
            return;
        }
        let (server, folder, requestable) =
            (&server_for_send, &folder_for_send, &requestable_for_send);
        let seasons = chosen.peek().clone();
        let all_chosen = seasons.len() == requestable.len();
        let request = NewRequest {
            media_type: media.clone(),
            tmdb_id: tmdb,
            // "All" keeps future seasons coming too; a subset asks for just those.
            seasons: if all_chosen { Vec::new() } else { seasons },
            is4k,
            server_id: server.as_ref().filter(|_| advanced).map(|s| s.id),
            profile_id: profile.filter(|_| advanced),
            root_folder: folder.clone().filter(|_| advanced),
        };
        sending.set(true);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let result = gateway(&server).request(&request).await;
            sending.set(false);
            match result {
                Ok(r) if r.ok => {
                    actions.flash(t("requests.done").to_string());
                    requests.changed();
                    onclose.call(());
                }
                Ok(r) => error.set(Some(r.message)),
                Err(_) => error.set(Some(t("requests.failed").to_string())),
            }
        });
    };

    rsx! {
        Dialog { scope: "request".to_string(), title: heading, onclose: move |_| onclose.call(()),
            initial: Some("request-send".to_string()),
            div { class: "lm-dialog-body",
                if tv {
                    h3 { class: "lm-dialog-section", "{t(\"requests.dialog.seasons\")}" }
                    if none_left {
                        p { class: "lm-hint", "{t(\"requests.dialog.no_seasons\")}" }
                    }
                    {
                        let all_ids = requestable_all(&details, is4k);
                        let every = !all_ids.is_empty() && picked.len() == all_ids.len();
                        rsx! {
                            if all_ids.len() > 1 {
                                DialogAction { id: "request-all", group: "request-seasons".to_string(), icon: Icon::Stack,
                                    label: t("requests.dialog.all_seasons").to_string(), checked: every,
                                    onactivate: move |_| chosen.set(if every { Vec::new() } else { all_ids.clone() }) }
                            }
                        }
                    }
                    for s in details.seasons.iter().filter(|s| s.number > 0) {
                        {
                            let n = s.number;
                            let can = requestable_all(&details, is4k).contains(&n);
                            let on = picked.contains(&n);
                            let detail = season_detail(s, is4k);
                            rsx! {
                                DialogAction { key: "{n}", id: format!("request-season-{n}"), group: "request-seasons".to_string(),
                                    icon: if can { Icon::Plus } else { Icon::Check },
                                    label: t("requests.dialog.season").replace("{n}", &n.to_string()),
                                    detail: Some(detail), checked: on,
                                    onactivate: move |_| {
                                        if !can { return; }
                                        let mut list = chosen.peek().clone();
                                        if let Some(i) = list.iter().position(|x| *x == n) { list.remove(i); } else { list.push(n); list.sort_unstable(); }
                                        chosen.set(list);
                                    } }
                            }
                        }
                    }
                }
                if advanced && servers.len() > 1 {
                    h3 { class: "lm-dialog-section", "{t(\"requests.dialog.server\")}" }
                    for s in servers.iter() {
                        {
                            let id = s.id;
                            rsx! {
                                DialogAction { key: "{id}", id: format!("request-server-{id}"), group: "request-server".to_string(), icon: Icon::Stack,
                                    label: s.name.clone(), checked: server.as_ref().is_some_and(|x| x.id == id),
                                    onactivate: move |_| { server_pick.set(Some(id)); profile_pick.set(None); folder_pick.set(None); } }
                            }
                        }
                    }
                }
                if let Some(srv) = server.clone().filter(|_| advanced) {
                    if srv.profiles.len() > 1 {
                        h3 { class: "lm-dialog-section", "{t(\"requests.dialog.quality\")}" }
                        for p in srv.profiles.iter() {
                            {
                                let id = p.id;
                                rsx! {
                                    DialogAction { key: "{id}", id: format!("request-profile-{id}"), group: "request-profile".to_string(), icon: Icon::Filter,
                                        label: p.name.clone(), checked: profile == Some(id), onactivate: move |_| profile_pick.set(Some(id)) }
                                }
                            }
                        }
                    }
                    if srv.root_folders.len() > 1 {
                        h3 { class: "lm-dialog-section", "{t(\"requests.dialog.folder\")}" }
                        for f in srv.root_folders.iter() {
                            {
                                let path = f.clone();
                                let on = folder.as_deref() == Some(f.as_str());
                                rsx! {
                                    DialogAction { key: "{path}", id: format!("request-folder-{path}"), group: "request-folder".to_string(), icon: Icon::Stack,
                                        label: f.clone(), checked: on, onactivate: move |_| folder_pick.set(Some(path.clone())) }
                                }
                            }
                        }
                    }
                }
                if let Some(q) = quota_line { p { class: "lm-hint", "{q}" } }
                if let Some(e) = error() { p { class: "lm-form-error", role: "alert", "{e}" } }
                div { class: "lm-form-actions",
                    Button { id: "request-send", group: Some("request-actions".to_string()), primary: true,
                        disabled: nothing || sending(),
                        label: t(if sending() { "requests.dialog.sending" } else { "requests.dialog.send" }).to_string(),
                        onactivate: submit }
                }
            }
        }
    }
}

/// Seasons that can be requested (4K uses the 4K status).
fn requestable_all(details: &TitleDetails, is4k: bool) -> Vec<u32> {
    details
        .seasons
        .iter()
        .filter(|s| {
            s.number > 0
                && s.episodes > 0
                && !s.requested
                && if is4k {
                    s.status4k.requestable()
                } else {
                    s.status.requestable()
                }
        })
        .map(|s| s.number)
        .collect()
}

/// "10 episodes · In library" style detail for a season row.
fn season_detail(s: &lumara_core::requests::SeasonInfo, is4k: bool) -> String {
    let episodes = crate::i18n::count(
        s.episodes as usize,
        "requests.episodes_one",
        "requests.episodes_count",
    );
    let status = if s.requested {
        Some(t("requests.status.pending"))
    } else {
        super::status_label(if is4k { s.status4k } else { s.status })
    };
    match status {
        Some(st) => format!("{episodes} \u{00b7} {st}"),
        None => episodes,
    }
}

/// "You can request 3 more films this week." or `None` when unlimited.
pub fn quota_text(q: lumara_core::requests::QuotaPart, tv: bool) -> Option<String> {
    if !q.limited() {
        return None;
    }
    if q.restricted {
        return Some(
            t(if tv {
                "requests.quota.none_tv"
            } else {
                "requests.quota.none_movies"
            })
            .replace("{d}", &q.days.to_string()),
        );
    }
    let left = q.remaining.unwrap_or(q.limit.saturating_sub(q.used));
    Some(
        t(if tv {
            "requests.quota.left_tv"
        } else {
            "requests.quota.left_movies"
        })
        .replace("{n}", &left.to_string())
        .replace("{d}", &q.days.to_string()),
    )
}
