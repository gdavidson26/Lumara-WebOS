//! Now playing: every session active in the last 15 minutes, what it plays,
//! whether it plays directly or the server converts it (and why), and short
//! messages to a viewer's screen. With Jellystat linked, each card also says
//! how much that person watches and who else saw the title, and the viewing
//! history follows below (`history.rs`).

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::{LiveSession, MAX_MESSAGE, NowPlaying, PlayMethod};
use lumara_core::watching::{RecentPlay, SessionStats};
use lumara_playback::decision::Reason;

use super::history::totals_text;
use crate::components::Button;
use crate::focus::{TextField, use_focus};
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::media::Artwork;
use crate::requests::gateway;
use crate::screens::player::session::format_time;
use crate::session::use_connection;
use crate::time::local_when;

/// How often the live sessions refresh while the tab is open.
pub(super) const REFRESH: Duration = Duration::from_secs(10);

/// The Now playing tab.
#[component]
pub(super) fn Sessions() -> Element {
    let conn = use_connection();
    let mut list = use_resource(move || async move { conn.server()?.live_sessions().await.ok() });
    // Refresh while open; the future is dropped with the component.
    use_future(move || async move {
        loop {
            crate::time::sleep(REFRESH).await;
            list.restart();
        }
    });
    // Jellystat's numbers for what's playing: asked again when that changes,
    // not with every refresh. Gone from a card before they'd be wrong.
    let mut known = use_signal(Vec::<SessionStats>::new);
    let watching = use_memo(move || {
        list.read()
            .iter()
            .flatten()
            .flatten()
            .filter_map(|s| Some((s.id.clone(), s.now_playing.as_ref()?.item_id.clone())))
            .collect::<Vec<_>>()
    });
    use_effect(move || {
        if watching.read().is_empty() {
            known.set(Vec::new());
            return;
        }
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let now = gateway(&server).now_watching().await.unwrap_or_default();
            known.set(now.sessions);
        });
    });
    let mut composing = use_signal(|| None::<Option<String>>); // Some(None) = everyone
    let mut text = use_signal(String::new);
    let mut sent = use_signal(|| None::<String>);
    let focus = use_focus();

    let Some(loaded) = list.read().clone() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let Some(sessions) = loaded else {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    };
    let playing = sessions.iter().filter(|s| s.now_playing.is_some()).count();
    let resting = idle(&sessions);
    let summary = t("admin.summary")
        .replace("{n}", &(playing + resting.len()).to_string())
        .replace("{p}", &playing.to_string());
    let targets: Vec<String> = sessions
        .iter()
        .filter(|s| s.can_message)
        .map(|s| s.id.clone())
        .collect();
    let all_targets = targets.clone();
    // A Callback (Copy) so both Enter in the field and the Send button use it.
    let send = Callback::new(move |_: ()| {
        let body: String = text.peek().trim().chars().take(MAX_MESSAGE).collect();
        let Some(to) = composing.peek().clone() else {
            return;
        };
        if body.is_empty() {
            return;
        }
        let ids = match to {
            Some(id) => vec![id],
            None => all_targets.clone(),
        };
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let mut ok = 0;
            for id in &ids {
                if server.send_message(id, &body).await.is_ok() {
                    ok += 1;
                }
            }
            let key = if ok == 1 {
                "admin.sent_one"
            } else {
                "admin.sent"
            };
            sent.set(Some(t(key).replace("{n}", &ok.to_string())));
            composing.set(None);
            text.set(String::new());
        });
    });

    // Opens the message box for one session (Some) or everyone (None) and
    // moves focus into it, so the remote's keyboard comes up straight away.
    let open_compose = Callback::new(move |to: Option<String>| {
        sent.set(None);
        composing.set(Some(to));
        let f = focus.clone();
        spawn(async move {
            crate::time::sleep(Duration::from_millis(32)).await;
            f.focus("admin-message");
        });
    });
    // "Message Sam on Living room TV" names who will see it.
    let compose_label = match composing() {
        Some(Some(id)) => sessions
            .iter()
            .find(|s| s.id == id)
            .map(|s| {
                let who = if s.user_name.is_empty() {
                    t("reviews.someone")
                } else {
                    s.user_name.as_str()
                };
                t("admin.message_to")
                    .replace("{who}", who)
                    .replace("{device}", &s.device)
            })
            .unwrap_or_else(|| t("admin.message_one").to_string()),
        _ => t("admin.message_all").to_string(),
    };

    rsx! {
        p { class: "lm-meta", "{summary}" }
        if let Some(s) = sent() { p { class: "lm-hint", role: "status", "{s}" } }
        match composing() {
            Some(_) => rsx! {
                div { class: "lm-admin-compose",
                    TextField { id: "admin-message", label: compose_label.clone(),
                        value: text(), placeholder: t("admin.message_hint").to_string(),
                        oninput: move |v: String| text.set(v), onsubmit: move |_| send.call(()) }
                    div { class: "lm-form-actions",
                        Button { id: "admin-send", primary: true, label: t("admin.send").to_string(), disabled: text().trim().is_empty(), onactivate: move |_| send.call(()) }
                        Button { id: "admin-cancel", label: t("reviews.cancel").to_string(), onactivate: move |_| composing.set(None) }
                    }
                }
            },
            None => rsx! {
                if !targets.is_empty() {
                    div { class: "lm-form-actions",
                        Button { id: "admin-message-all", label: t("admin.message_all").to_string(),
                            onactivate: move |_| open_compose.call(None) }
                    }
                }
            },
        }
        if sessions.is_empty() { p { class: "lm-hint", "{t(\"admin.no_sessions\")}" } }
        if playing > 0 {
            div { class: "lm-now-list", role: "list",
                for s in sessions.iter() {
                    if let Some(np) = s.now_playing.clone() {
                        SessionCard { key: "{s.id}", session: s.clone(), playing: np,
                            stats: known.read().iter().find(|k| k.session_id == s.id).cloned(),
                            onmessage: move |id: String| open_compose.call(Some(id)) }
                    }
                }
            }
        }
        if !resting.is_empty() {
            h2 { class: "lm-row-title lm-now-also", "{t(\"admin.also_here\")}" }
            div { role: "list",
                for s in resting {
                    IdleRow { key: "{s.id}", session: s.clone(), onmessage: move |id: String| open_compose.call(Some(id)) }
                }
            }
        }
        super::history::History {}
    }
}

/// Someone watching: the picture, where they are in it, how it plays, and what
/// Jellystat knows about them and the title.
#[component]
fn SessionCard(
    session: LiveSession,
    playing: NowPlaying,
    stats: Option<SessionStats>,
    onmessage: EventHandler<String>,
) -> Element {
    let who = who(&session);
    let np = playing;
    let pct = if np.duration > 0.0 {
        (np.position / np.duration * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let how = method_line(np.method, &np.reasons);
    let state = if np.paused {
        t("admin.paused")
    } else {
        t("admin.playing")
    };
    // "Severance · S1:E3 · Half Loop": the show, then the rest under it.
    let (title, rest) = np.title.split_once(" · ").unwrap_or((&np.title, ""));
    let art = np
        .art
        .as_ref()
        .and_then(|a| crate::media::sized_url(a, 14.0));
    let hash = np.art.as_ref().and_then(|a| a.blurhash.clone());
    let id = session.id.clone();
    rsx! {
        article { class: "lm-now", role: "listitem",
            div { class: "lm-now-main",
                div { class: "lm-now-art", "data-square": if np.square_art { "true" } else { "false" },
                    Artwork { src: art, blurhash: hash, aspect: if np.square_art { 1.0 } else { 16.0 / 9.0 }, class: "lm-now-picture".to_string() }
                    if np.paused { span { class: "lm-now-paused", "aria-hidden": "true", IconView { icon: Icon::Pause } } }
                }
                div { class: "lm-now-text",
                    h3 { class: "lm-now-title", "{title}" }
                    if !rest.is_empty() { p { class: "lm-now-rest", "{rest}" } }
                    div { class: "lm-progress lm-admin-progress", div { class: "lm-progress-fill", style: "width: {pct:.1}%;" } }
                    p { class: "lm-admin-status",
                        span { "{state}, {format_time(np.position)} / {format_time(np.duration)}" }
                        if !how.is_empty() {
                            span { class: if np.method == PlayMethod::Transcode { "lm-admin-converting" } else { "" }, "{how}" }
                        }
                    }
                }
            }
            div { class: "lm-now-foot",
                span { class: "lm-avatar lm-now-avatar", "aria-hidden": "true", "{crate::media::initials(&who)}" }
                div { class: "lm-now-who",
                    span { class: "lm-review-name", "{who}" }
                    span { class: "lm-hint", "{device(&session)}" }
                }
                if session.can_message {
                    Button { id: format!("admin-msg-{}", session.id), label: t("admin.message").to_string(),
                        aria_label: t("admin.message_to").replace("{who}", &who).replace("{device}", &session.device),
                        onactivate: move |_| onmessage.call(id.clone()) }
                }
            }
            if let Some(stats) = stats { Known { stats, who: who.clone(), np_title: title.to_string() } }
        }
    }
}

/// Jellystat's lines on a card: the person on the left, the title on the right.
#[component]
fn Known(stats: SessionStats, who: String, np_title: String) -> Element {
    let person = stats
        .person
        .filter(|p| p.month.plays > 0 || p.last.is_some());
    let title = stats.title;
    if person.is_none() && title.is_none() {
        return rsx! {};
    }
    rsx! {
        div { class: "lm-now-known",
            if let Some(p) = person {
                dl { "aria-label": "{who}",
                    for (label, totals) in [("watching.today", p.day), ("watching.week", p.week), ("watching.month", p.month)] {
                        div { key: "{label}", dt { "{t(label)}" } dd { class: "lm-tabular", "{totals_text(totals)}" } }
                    }
                    if let Some(last) = p.last {
                        div { dt { "{t(\"watching.before\")}" } dd { "{play_title(&last)}" span { class: "lm-hint", " {local_when(&last.date)}" } } }
                    }
                }
            }
            if let Some(ti) = title {
                dl { "aria-label": "{np_title}",
                    if ti.all.plays == 0 {
                        div { dt { "{t(\"watching.here\")}" } dd { "{t(\"watching.first_time\")}" } }
                    } else {
                        div { dt { "{t(\"watching.here\")}" } dd { class: "lm-tabular", "{totals_text(ti.all)}" } }
                        if !ti.viewers.is_empty() {
                            div { dt { "{t(\"watching.watched_by\")}" } dd { "{names(&ti.viewers)}" } }
                        }
                        if let Some(last) = ti.last {
                            div { dt { "{t(\"watching.last_here\")}" } dd { "{last.user_name}" span { class: "lm-hint", " {local_when(&last.date)}" } } }
                        }
                    }
                }
            }
        }
    }
}

/// "Alex, Sam, Kim and 4 more"
fn names(list: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown = list
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match list.len().saturating_sub(SHOWN) {
        0 => shown,
        more => t("watching.and_more")
            .replace("{names}", &shown)
            .replace("{n}", &more.to_string()),
    }
}

/// "Severance S1:E2" for an episode, else the title.
fn play_title(p: &RecentPlay) -> String {
    match (&p.series_name, p.season, p.episode) {
        (Some(show), Some(s), Some(e)) => format!("{show} S{s}:E{e}"),
        (Some(show), _, _) => show.clone(),
        _ => p.name.clone(),
    }
}

/// The person's name, or "Someone".
fn who(s: &LiveSession) -> String {
    if s.user_name.is_empty() {
        t("reviews.someone").to_string()
    } else {
        s.user_name.clone()
    }
}

/// "Living room TV, Lumara". An app that calls its device by its own name
/// ("Chrome, Chrome") says it once.
fn device(s: &LiveSession) -> String {
    let mut parts: Vec<&str> = [s.device.as_str(), s.client.as_str()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    parts.dedup();
    parts.join(", ")
}

/// Who is connected but not watching. Signing in again on the same device
/// leaves the old session listed for a while; that's still one person on one
/// device, so it's one line, and the session that takes messages stands for it.
fn idle(sessions: &[LiveSession]) -> Vec<LiveSession> {
    let mut rows: Vec<LiveSession> = Vec::new();
    for s in sessions.iter().filter(|s| s.now_playing.is_none()) {
        let same = rows
            .iter_mut()
            .find(|r| (&r.user_name, &r.device, &r.client) == (&s.user_name, &s.device, &s.client));
        match same {
            Some(row) if !row.can_message => *row = s.clone(),
            Some(_) => {}
            None => rows.push(s.clone()),
        }
    }
    rows
}

/// Someone connected but not watching: one line.
#[component]
fn IdleRow(session: LiveSession, onmessage: EventHandler<String>) -> Element {
    let id = session.id.clone();
    let who = who(&session);
    rsx! {
        div { class: "lm-now-foot lm-now-idle", role: "listitem",
            span { class: "lm-avatar lm-now-avatar", "aria-hidden": "true", "{crate::media::initials(&who)}" }
            div { class: "lm-now-who",
                span { class: "lm-review-name", "{who}" }
                span { class: "lm-hint", "{device(&session)}" }
            }
            if session.can_message {
                Button { id: format!("admin-msg-{}", session.id), label: t("admin.message").to_string(),
                    aria_label: t("admin.message_to").replace("{who}", &who).replace("{device}", &session.device),
                    onactivate: move |_| onmessage.call(id.clone()) }
            }
        }
    }
}

/// "Playing directly", "Repackaged", or "Converting: audio codec, bitrate limit".
pub(super) fn method_line(method: PlayMethod, reasons: &[String]) -> String {
    match method {
        PlayMethod::DirectPlay => t("admin.direct_play").to_string(),
        PlayMethod::DirectStream => t("admin.direct_stream").to_string(),
        PlayMethod::Unknown => String::new(),
        PlayMethod::Transcode => {
            let mut keys: Vec<&str> = reasons
                .iter()
                .map(|r| Reason::from_server(r).i18n_key())
                .collect();
            keys.dedup();
            let why: Vec<String> = keys
                .iter()
                .map(|k| t(&k.replace("playback.reason.", "admin.reason.")).to_string())
                .collect();
            if why.is_empty() {
                t("admin.converting").to_string()
            } else {
                t("admin.converting_why").replace("{why}", &why.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_devices() {
        let list = ["Alex", "Sam", "Kim", "Jo", "Max"].map(str::to_string);
        assert_eq!(names(&list[..2]), "Alex, Sam");
        assert_eq!(names(&list), "Alex, Sam, Kim and 2 more");
        let mut s = LiveSession {
            id: "1".into(),
            user_name: String::new(),
            client: "Chrome".into(),
            device: "Chrome".into(),
            now_playing: None,
            can_message: false,
        };
        assert_eq!(device(&s), "Chrome");
        s.device = "Living room TV".into();
        assert_eq!(device(&s), "Living room TV, Chrome");
        // The same person on the same device is one line, whoever else is on.
        let mut newer = s.clone();
        newer.id = "2".into();
        newer.can_message = true;
        let mut other = s.clone();
        other.id = "3".into();
        other.user_name = "Sam".into();
        let rows = idle(&[s, newer, other]);
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["2", "3"]);
    }

    #[test]
    fn method_lines() {
        assert_eq!(method_line(PlayMethod::DirectPlay, &[]), "Playing directly");
        assert_eq!(
            method_line(
                PlayMethod::Transcode,
                &[
                    "AudioCodecNotSupported".into(),
                    "UnknownAudioStreamInfo".into(),
                    "ContainerBitrateExceedsLimit".into()
                ]
            ),
            "Converting: audio format, over the bitrate limit"
        );
    }
}
