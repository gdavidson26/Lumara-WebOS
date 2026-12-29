//! Now playing: every session active in the last 15 minutes, what it plays,
//! whether it plays directly or the server converts it (and why), and short
//! messages to a viewer's screen.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::admin::{LiveSession, MAX_MESSAGE, PlayMethod};
use lumara_playback::decision::Reason;

use crate::components::Button;
use crate::focus::{TextField, use_focus};
use crate::i18n::t;
use crate::screens::player::session::format_time;
use crate::session::use_connection;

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
    let summary = t("admin.summary")
        .replace("{n}", &sessions.len().to_string())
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
        div { class: "lm-admin-list", role: "list",
            for s in sessions {
                SessionCard { key: "{s.id}", session: s.clone(),
                    onmessage: move |id: String| open_compose.call(Some(id)) }
            }
        }
    }
}

#[component]
fn SessionCard(session: LiveSession, onmessage: EventHandler<String>) -> Element {
    let who = if session.user_name.is_empty() {
        t("reviews.someone").to_string()
    } else {
        session.user_name.clone()
    };
    let device = [session.device.as_str(), session.client.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
    let id = session.id.clone();
    rsx! {
        article { class: "lm-admin-card", role: "listitem",
            div { class: "lm-admin-card-head",
                span { class: "lm-review-name", "{who}" }
                span { class: "lm-review-date", "{device}" }
            }
            match session.now_playing.as_ref() {
                Some(np) => {
                    let pct = if np.duration > 0.0 { (np.position / np.duration * 100.0).clamp(0.0, 100.0) } else { 0.0 };
                    let how = method_line(np.method, &np.reasons);
                    let state = if np.paused { t("admin.paused") } else { t("admin.playing") };
                    rsx! {
                        p { class: "lm-admin-title", "{np.title}" }
                        div { class: "lm-progress lm-admin-progress", div { class: "lm-progress-fill", style: "width: {pct:.1}%;" } }
                        p { class: "lm-admin-status",
                            span { "{state} · {format_time(np.position)} / {format_time(np.duration)}" }
                            span { class: if np.method == PlayMethod::Transcode { "lm-admin-method lm-admin-converting" } else { "lm-admin-method" }, "{how}" }
                        }
                    }
                }
                None => rsx! { p { class: "lm-admin-status", "{t(\"admin.idle\")}" } },
            }
            if session.can_message {
                div { class: "lm-form-actions",
                    Button { id: format!("admin-msg-{}", session.id), label: t("admin.message").to_string(),
                        onactivate: move |_| onmessage.call(id.clone()) }
                }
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
