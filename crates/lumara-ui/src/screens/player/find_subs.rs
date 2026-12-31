//! Getting subtitles a film doesn't have, without leaving it: the server asks
//! its subtitle providers and, where the Companion plugin is linked to it,
//! Bazarr. A pick is downloaded, added to the title and shown from where the
//! film is.

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::playback::{MediaStream, StreamKind};
use lumara_core::settings::{SettingKind, find};
use lumara_core::subtitles::{
    BazarrProblem, BazarrSearch, FetchState, MOST, RemoteSubtitle, SubtitleSource,
};
use lumara_core::{CoreError, CoreResult};
use lumara_playback::tracks::{same_language, three_letters};

use super::ctl::Ctl;
use super::session::Prepared;
use crate::focus::{Focusable, use_focus};
use crate::i18n::t;
use crate::session::{Connection, use_connection};

/// How often, and how many times, to look whether the new track is there. The
/// server answers before it has added it, and says nothing if that fails.
const LOOK_EVERY: Duration = Duration::from_millis(1500);
const LOOKS: usize = 20;
/// The same when Bazarr has probably replaced a file, so nothing may be added.
const LOOKS_REPLACED: usize = 8;
/// The plugin answers each question about Bazarr within some seconds, so this
/// many in a row is well over the minute and a half a search can take there.
const BAZARR_ASKS: usize = 40;
/// Between two of those questions, for when it answers at once.
const BAZARR_PAUSE: Duration = Duration::from_millis(500);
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

/// The track whose file was replaced by one of `wanted`'s kind: Bazarr gives a
/// language's subtitles the same file name every time, so a better one takes
/// the place of the old one and no track is added.
fn replaced(now: &[MediaStream], wanted: &RemoteSubtitle) -> Option<u32> {
    now.iter()
        .filter(|s| s.kind == StreamKind::Subtitle && s.is_external)
        .filter(|s| s.is_forced == wanted.forced)
        .rfind(|s| {
            s.language
                .as_deref()
                .is_some_and(|l| same_language(l, &wanted.language))
        })
        .map(|s| s.index)
}

/// A downloaded track: its number, and whether it's one more than before.
struct Fetched {
    index: u32,
    new: bool,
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
                Some(got) => {
                    let mut menu = ctl.menu;
                    if *menu.peek() == Some(super::ctl::Menu::FindSubtitles) {
                        menu.set(None);
                    }
                    ctl.show_fetched_subtitle(got.index, got.new);
                    ctl.flash_for(t("player.find.added").to_string(), NOTE);
                }
                None => ctl.flash_for(t("player.find.failed").to_string(), NOTE),
            }
        });
    });
}

async fn fetch(ctl: Ctl, conn: Connection, wanted: &RemoteSubtitle) -> Option<Fetched> {
    let server = conn.server()?;
    // Each version of a film is a title of its own on the server, with the
    // version's id.
    let file = match ctl.prepared.peek().as_ref() {
        Some(Ok(p)) => p.source.id.clone(),
        _ => return None,
    };
    let before = server.item(&file).await.ok()?.streams;
    let asked = match wanted.source {
        SubtitleSource::Server => server.download_subtitle(&file, &wanted.id).await.is_ok(),
        SubtitleSource::Bazarr => bazarr_download(&server, &file, &wanted.id).await,
    };
    if !asked {
        return None;
    }
    let replaces = wanted.source == SubtitleSource::Bazarr && replaced(&before, wanted).is_some();
    let mut last = before.clone();
    for _ in 0..if replaces { LOOKS_REPLACED } else { LOOKS } {
        crate::time::sleep(LOOK_EVERY).await;
        // One failed look isn't the end of it.
        if let Ok(item) = server.item(&file).await {
            if let Some(index) = added(&before, &item.streams) {
                return Some(Fetched { index, new: true });
            }
            last = item.streams;
        }
    }
    // Bazarr said it saved the file, so the track that was there has it now.
    replaces
        .then(|| replaced(&last, wanted))
        .flatten()
        .map(|index| Fetched { index, new: false })
}

/// Has Bazarr download a file, and waits until it's saved. False when it isn't.
async fn bazarr_download(server: &crate::session::Server, file: &str, hit: &str) -> bool {
    let bazarr = crate::requests::gateway(server);
    let Ok(mut state) = bazarr.bazarr_download(file, hit).await else {
        return false;
    };
    for _ in 0..BAZARR_ASKS {
        match state {
            FetchState::Done => return true,
            FetchState::Failed => return false,
            FetchState::Working => {}
        }
        crate::time::sleep(BAZARR_PAUSE).await;
        // One failed question isn't the end of it.
        state = bazarr
            .bazarr_progress(file, hit)
            .await
            .unwrap_or(FetchState::Working);
    }
    false
}

/// Bazarr's results for a file, once it has them. `None` without Bazarr.
async fn ask_bazarr(conn: &Connection, file: &str) -> Option<BazarrSearch> {
    let server = conn.server()?;
    let bazarr = crate::requests::gateway(&server);
    let problem = |p| BazarrSearch {
        problem: Some(p),
        ..Default::default()
    };
    for _ in 0..BAZARR_ASKS {
        match bazarr.bazarr_subtitles(file).await {
            Ok(s) if s.searching => crate::time::sleep(BAZARR_PAUSE).await,
            Ok(s) => return Some(s),
            // No plugin, one from before this, or no Bazarr.
            Err(CoreError::NoCompanion) => return None,
            Err(_) => return Some(problem(BazarrProblem::Failed)),
        }
    }
    Some(problem(BazarrProblem::Slow))
}

fn problem_key(p: BazarrProblem) -> &'static str {
    match p {
        BazarrProblem::NotInArr => "player.find.bazarr.not_in_arr",
        BazarrProblem::OtherFile => "player.find.bazarr.other_file",
        BazarrProblem::NotInBazarr => "player.find.bazarr.not_in_bazarr",
        BazarrProblem::NoProfile => "player.find.bazarr.no_profile",
        BazarrProblem::FileMissing => "player.find.bazarr.file_missing",
        BazarrProblem::Providers => "player.find.bazarr.providers",
        BazarrProblem::Slow => "player.find.bazarr.slow",
        BazarrProblem::Failed => "player.find.bazarr.failed",
    }
}

/// Everything found in `language`: the server's own results first, because they
/// are there first and a list shouldn't move under the finger.
fn found_in(
    language: &str,
    server: Option<&CoreResult<Vec<RemoteSubtitle>>>,
    bazarr: Option<&BazarrSearch>,
) -> Vec<RemoteSubtitle> {
    let own = server.and_then(|r| r.as_ref().ok()).into_iter().flatten();
    let theirs = bazarr
        .into_iter()
        .flat_map(|b| &b.items)
        .filter(|h| same_language(&h.language, language))
        .take(MOST);
    own.cloned()
        .chain(theirs.cloned().map(RemoteSubtitle::from))
        .collect()
}

/// The sentence for when both have answered and there's nothing to pick.
/// `name` is the language's.
fn nothing(
    name: &str,
    server: &CoreResult<Vec<RemoteSubtitle>>,
    bazarr: Option<&BazarrSearch>,
) -> String {
    match (server, bazarr) {
        // Bazarr's reason says more than "nothing found" does.
        (_, Some(b)) if b.problem.is_some() => {
            t(b.problem.map_or("player.find.bazarr.failed", problem_key)).to_string()
        }
        (Err(e), _) => crate::fault::error_text(e),
        (Ok(_), Some(_)) => t("player.find.bazarr_none").replace("{language}", name),
        (Ok(_), None) => t("player.find.none").replace("{language}", name),
    }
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

/// The release a result was made for, or that nobody said.
fn title_of(s: &RemoteSubtitle) -> &str {
    if s.name.is_empty() {
        t("player.find.unnamed")
    } else {
        &s.name
    }
}

/// What's worth knowing about a result besides its name.
fn details(s: &RemoteSubtitle) -> String {
    let mut out = vec![match s.source {
        SubtitleSource::Server => s.provider.clone(),
        SubtitleSource::Bazarr => t("player.find.bazarr").replace("{provider}", &s.provider),
    }];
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
    // "Made for this file" already says it fits.
    if let Some(n) = s.score.filter(|_| !s.exact) {
        out.push(t("player.find.match").replace("{n}", &n.to_string()));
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
    // Once for all languages: Bazarr searches in those of the title's profile.
    let bazarr = use_resource({
        let file = file.clone();
        move || {
            let file = file.clone();
            async move { ask_bazarr(&conn, &file).await }
        }
    });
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
        .filter(|(l, _)| *l == language())
        .map(|(_, found)| found);
    let bazarr = bazarr.read();
    let asking = bazarr.is_none();
    let bazarr = bazarr.as_ref().and_then(|b| b.as_ref());
    let list = found_in(&language(), answer, bazarr);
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
                for s in list.iter().cloned() {
                    Focusable { key: "{s.id}", id: format!("player-find-r-{}", s.id), group: "player-menu".to_string(), class: "lm-menu-item lm-find-result",
                        label: format!("{}, {}", title_of(&s), details(&s)),
                        onactivate: {
                            let wanted = s.clone();
                            move |_| {
                                let mut fetching = ctl.fetching;
                                if fetching.peek().is_none() {
                                    fetching.set(Some(wanted.clone()));
                                }
                            }
                        },
                        span { class: "lm-find-name", "{title_of(&s)}" }
                        span { class: "lm-menu-detail",
                            if fetching.as_ref().is_some_and(|f| f.id == s.id) { "{t(\"player.find.adding\")}" } else { "{details(&s)}" }
                        }
                    }
                }
                match answer {
                    None => rsx! { crate::fault::screens::Loading {} },
                    // Only said when there is a Bazarr: without one it answers at once.
                    Some(_) if asking => rsx! { p { class: "lm-find-note", role: "status", "{t(\"player.find.bazarr_searching\")}" } },
                    Some(own) if list.is_empty() => rsx! { p { class: "lm-find-note", role: "status", "{nothing(name, own, bazarr)}" } },
                    Some(_) => rsx! {},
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
    use lumara_core::subtitles::BazarrHit;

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

    fn hit(id: &str, language: &str) -> BazarrHit {
        BazarrHit {
            id: id.into(),
            provider: "podnapisi".into(),
            language: language.into(),
            score: 61,
            ..Default::default()
        }
    }

    #[test]
    fn both_searches_are_listed_in_the_language_asked_for() {
        let own = Ok(vec![RemoteSubtitle {
            id: "own".into(),
            ..Default::default()
        }]);
        let bazarr = BazarrSearch {
            items: vec![hit("a", "pt-BR"), hit("b", "en"), hit("c", "pt")],
            ..Default::default()
        };
        let ids = |l: &str, own, b| -> Vec<String> {
            found_in(l, own, b).into_iter().map(|s| s.id).collect()
        };
        assert_eq!(ids("pt", Some(&own), Some(&bazarr)), ["own", "a", "c"]);
        // Bazarr's show even when the server's own search failed or is slow.
        let failed = Err(CoreError::NoCompanion);
        assert_eq!(ids("en", Some(&failed), Some(&bazarr)), ["b"]);
        assert_eq!(ids("en", None, Some(&bazarr)), ["b"]);
        assert!(ids("fr", None, Some(&bazarr)).is_empty());
    }

    #[test]
    fn nothing_found_says_why() {
        let none = Ok(Vec::new());
        let bazarr = |problem| BazarrSearch {
            problem,
            ..Default::default()
        };
        assert!(nothing("French", &none, None).contains("Open Subtitles"));
        assert!(nothing("French", &none, Some(&bazarr(None))).contains("language profile"));
        assert_eq!(
            nothing(
                "French",
                &none,
                Some(&bazarr(Some(BazarrProblem::FileMissing)))
            ),
            t("player.find.bazarr.file_missing")
        );
    }

    #[test]
    fn a_replaced_file_is_the_one_in_its_language() {
        let track = |index, language: &str, external| MediaStream {
            language: Some(language.into()),
            ..sub(index, language, external)
        };
        let now = [
            track(2, "eng", false),
            track(3, "eng", true),
            track(4, "fre", true),
        ];
        let wanted = |l| RemoteSubtitle::from(hit("x", l));
        assert_eq!(replaced(&now, &wanted("en")), Some(3));
        assert_eq!(replaced(&now, &wanted("de")), None);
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
