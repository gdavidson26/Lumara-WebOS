//! Getting subtitles a film doesn't have, without leaving it: the server asks
//! its subtitle providers, and a pick is downloaded, added to the title and
//! shown from where the film is.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::playback::{MediaStream, StreamKind};
use lumara_core::settings::{SettingKind, find};
use lumara_core::subtitles::RemoteSubtitle;
use lumara_playback::tracks::three_letters;

use super::ctl::Ctl;
use super::session::Prepared;
use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::session::{Connection, use_connection};

/// How often, and how many times, to look whether the new track is there. The
/// server answers before it has added it, and says nothing if that fails.
const LOOK_EVERY: Duration = Duration::from_millis(1500);
const LOOKS: usize = 20;
/// How long a sentence about it stays on screen.
const NOTE: Duration = Duration::from_secs(4);

/// Whether to offer the search: the account may manage subtitles, and it's a
/// film or episode with a file to add them to.
pub fn offered(conn: &Connection, prepared: &Prepared) -> bool {
    conn.policy.read().manage_subtitles
        && !super::live::is_live(prepared)
        && prepared.source.video().is_some()
}

/// The track that's in `now` and wasn't in `before`. Tracks are numbered anew
/// when one is added, so they're told apart by what they are.
fn added(before: &[MediaStream], now: &[MediaStream]) -> Option<u32> {
    let is_sub = |s: &&MediaStream| s.kind == StreamKind::Subtitle;
    let same = |a: &MediaStream, b: &MediaStream| {
        a.display_title == b.display_title
            && a.language == b.language
            && a.is_external == b.is_external
            && a.codec == b.codec
    };
    let count = |list: &[MediaStream], s: &MediaStream| {
        list.iter().filter(is_sub).filter(|o| same(o, s)).count()
    };
    now.iter()
        .filter(is_sub)
        .rfind(|s| count(now, s) > count(before, s))
        .map(|s| s.index)
}

/// Downloads what's put into [`Ctl::fetching`]. It lives in the player, not in
/// the menu, so closing the menu doesn't stop it.
pub fn use_fetcher(ctl: Ctl) {
    let conn = use_connection();
    use_effect(move || {
        let Some(wanted) = (ctl.fetching)() else {
            return;
        };
        spawn(async move {
            let done = fetch(ctl, conn, &wanted).await;
            let mut fetching = ctl.fetching;
            fetching.set(None);
            match done {
                Some(index) => {
                    let mut menu = ctl.menu;
                    if *menu.peek() == Some(super::ctl::Menu::FindSubtitles) {
                        menu.set(None);
                    }
                    ctl.show_new_subtitle(index);
                    ctl.flash_for(t("player.find.added").to_string(), NOTE);
                }
                None => ctl.flash_for(t("player.find.failed").to_string(), NOTE),
            }
        });
    });
}

async fn fetch(ctl: Ctl, conn: Connection, subtitle_id: &str) -> Option<u32> {
    let server = conn.server()?;
    // Each version of a film is a title of its own on the server, with the
    // version's id.
    let file = match ctl.prepared.peek().as_ref() {
        Some(Ok(p)) => p.source.id.clone(),
        _ => return None,
    };
    let before = server.item(&file).await.ok()?.streams;
    server.download_subtitle(&file, subtitle_id).await.ok()?;
    for _ in 0..LOOKS {
        crate::time::sleep(LOOK_EVERY).await;
        // One failed look isn't the end of it.
        if let Ok(item) = server.item(&file).await
            && let Some(index) = added(&before, &item.streams)
        {
            return Some(index);
        }
    }
    None
}

/// Two-letter languages to search in, with their names.
fn languages() -> Vec<(&'static str, &'static str)> {
    let Some(SettingKind::Choice(options)) = find("playback.subtitle_language").map(|d| d.kind)
    else {
        return Vec::new();
    };
    options
        .iter()
        .filter(|o| o.id != "any")
        .map(|o| (o.id, o.label_key))
        .collect()
}

/// What's worth knowing about a result besides its name.
fn details(s: &RemoteSubtitle) -> String {
    let mut out = vec![s.provider.clone()];
    for (is, key) in [
        (s.exact, "player.find.exact"),
        (s.forced, "player.track_forced"),
        (s.hearing_impaired, "player.find.hearing"),
        (s.machine, "player.find.machine"),
    ] {
        if is {
            out.push(t(key).to_string());
        }
    }
    if let Some(n) = s.downloads.filter(|n| *n > 0) {
        out.push(t("player.find.downloads").replace("{n}", &crate::i18n::decimal(n as f64, 0, 0)));
    }
    out.retain(|p| !p.is_empty());
    out.join(" · ")
}

/// The search, as one of the player's menus.
#[component]
pub fn FindPanel(prepared: Prepared) -> Element {
    let ctl = use_context::<Ctl>();
    let conn = use_connection();
    let app = crate::state::use_app();
    let focus = use_focus();
    // The language subtitles are wanted in, else the one people listen to.
    let mut language = use_signal(|| {
        ["playback.subtitle_language", "playback.audio_language"]
            .iter()
            .map(|id| app.choice(id, "any"))
            .find(|l| l != "any")
            .unwrap_or_else(|| "en".to_string())
    });
    let mut choosing = use_signal(|| false);
    let file = prepared.source.id.clone();
    let results = use_resource(move || {
        let (file, language) = (file.clone(), language());
        async move {
            let code = three_letters(&language).unwrap_or("eng");
            let server = conn.server()?;
            let found = server.find_subtitles(&file, code).await;
            Some((language, found))
        }
    });
    let name = languages()
        .iter()
        .find(|(id, _)| *id == language())
        .map_or("", |(_, key)| t(key));
    // A resource keeps its old answer while it asks again: another language's
    // results must not stand under this one's name.
    let answer = results.read();
    let answer = answer
        .as_ref()
        .and_then(|a| a.as_ref())
        .filter(|(l, _)| *l == language());
    let fetching = (ctl.fetching)();
    let title = t("player.find");

    rsx! {
        div { class: "lm-player-menu lm-player-find lm-glass", role: "dialog", "aria-label": "{title}",
            h2 { "{title}" }
            if choosing() {
                for (id, key) in languages() {
                    Focusable { key: "{id}", id: format!("player-find-{id}"), group: "player-menu".to_string(), class: "lm-menu-item", role: "menuitemradio",
                        current: language() == id,
                        onactivate: {
                            let focus = focus.clone();
                            move |_| {
                                language.set(id.to_string());
                                choosing.set(false);
                                refocus(focus.clone(), "player-find-language".to_string());
                            }
                        },
                        "{t(key)}"
                    }
                }
            } else {
                Focusable { id: "player-find-language", group: "player-menu".to_string(), class: "lm-menu-item",
                    label: t("player.find.language").replace("{language}", name),
                    onactivate: {
                        let focus = focus.clone();
                        move |_| {
                            choosing.set(true);
                            refocus(focus.clone(), format!("player-find-{}", language.peek()));
                        }
                    },
                    span { "{t(\"player.find.language_name\")}" }
                    span { class: "lm-menu-detail", "{name}" }
                }
                match answer {
                    None => rsx! { crate::fault::screens::Loading {} },
                    Some((_, Err(e))) => rsx! { p { class: "lm-find-note", role: "status", "{crate::fault::error_text(e)}" } },
                    Some((_, Ok(list))) if list.is_empty() => rsx! {
                        p { class: "lm-find-note", role: "status", {t("player.find.none").replace("{language}", name)} }
                    },
                    Some((_, Ok(list))) => rsx! {
                        for s in list.iter().cloned() {
                            Focusable { key: "{s.id}", id: format!("player-find-r-{}", s.id), group: "player-menu".to_string(), class: "lm-menu-item lm-find-result",
                                label: format!("{}, {}", s.name, details(&s)),
                                onactivate: {
                                    let id = s.id.clone();
                                    move |_| {
                                        let mut fetching = ctl.fetching;
                                        if fetching.peek().is_none() {
                                            fetching.set(Some(id.clone()));
                                        }
                                    }
                                },
                                span { class: "lm-find-name", "{s.name}" }
                                span { class: "lm-menu-detail",
                                    if fetching.as_deref() == Some(s.id.as_str()) { "{t(\"player.find.adding\")}" } else { "{details(&s)}" }
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}

/// Selects `id` once the menu's new contents are drawn.
fn refocus(focus: crate::focus::FocusManager, id: String) {
    spawn(async move {
        crate::time::sleep(Duration::from_millis(32)).await;
        focus.focus(&id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(index: u32, title: &str, external: bool) -> MediaStream {
        MediaStream {
            index,
            kind: StreamKind::Subtitle,
            display_title: title.into(),
            title: None,
            codec: "subrip".into(),
            is_external: external,
            is_text: true,
            language: None,
            channels: None,
            bitrate: None,
            width: None,
            height: None,
            bit_depth: None,
            frame_rate: None,
            profile: None,
            range: lumara_core::playback::VideoRange::Sdr,
            dolby: None,
            is_default: false,
            is_forced: false,
            delivery_url: None,
        }
    }

    #[test]
    fn the_new_track_is_found_even_when_numbers_move() {
        let before = [sub(2, "English", false), sub(3, "Spanish", true)];
        assert_eq!(added(&before, &before), None);
        // The new file sorts before the old one, which moves up by one.
        let now = [
            sub(2, "English", false),
            sub(3, "French", true),
            sub(4, "Spanish", true),
        ];
        assert_eq!(added(&before, &now), Some(3));
        // One just like a track that's there: the last of them.
        let twice = [
            sub(2, "English", false),
            sub(3, "Spanish", true),
            sub(4, "Spanish", true),
        ];
        assert_eq!(added(&before, &twice), Some(4));
    }

    #[test]
    fn every_language_offered_can_be_searched() {
        assert!(languages().len() > 20);
        for (id, _) in languages() {
            assert!(three_letters(id).is_some_and(|c| c.len() == 3), "{id}");
        }
    }

    #[test]
    fn details_leave_out_what_isnt_known() {
        let s = RemoteSubtitle {
            provider: "Open Subtitles".into(),
            downloads: Some(0),
            exact: true,
            ..Default::default()
        };
        assert_eq!(
            details(&s),
            format!("Open Subtitles · {}", t("player.find.exact"))
        );
    }
}
