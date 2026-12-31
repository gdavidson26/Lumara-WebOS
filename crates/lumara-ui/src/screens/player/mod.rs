//! The player: full-screen video with Lumara's controls.
//!
//! Flow: [`session::prepare`] asks the server how to play the item with this
//! device's profile and picks the best rung of the direct-play ladder; the
//! video element then loads the original file or the HLS stream; progress is
//! reported at start, every 10 seconds while playing, on pause/seek, and on
//! exit, which is what keeps resume points and "watched" up to date.
//!
//! Lives outside the `Shell` layout (no top bar, no backdrop) and handles its
//! own keys. Remote/keyboard behaviour follows the Apple TV model: with the
//! controls hidden, Left/Right jump and OK pauses; with them showing, the
//! D-pad moves between controls and Back hides them first, then exits.

mod away;
mod bookmarks;
mod chapters;
mod controls;
mod ctl;
mod extras;
mod find_subs;
mod formats;
mod jump;
mod lanes;
pub mod live;
mod opening;
mod rating;
pub mod session;
mod slow;
mod stats;
mod styled;
pub mod subtitles;

pub(crate) use controls::titles;

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::playback::{ProgressEvent, ProgressReport, StreamKind, seconds_to_ticks};
use lumara_platform::fonts::LoadedFont;
use lumara_platform::player::{PlayerLibraries, PlayerLibrary, VideoSource};
use lumara_playback::ass::Track;
use lumara_playback::{Rung, StreamTarget};

use crate::app::Route;
use crate::focus::engine::Direction;
use crate::focus::keys::{self, RemoteKey};
use crate::focus::use_focus;
use crate::i18n::t;
use crate::session::use_connection;
use crate::shortcuts::{Action, ColorAction};
use crate::state::use_app;
use crate::viewing::Sleep;
use lumara_core::health::Reach;
use opening::Opening;
use session::{Failure, Prepared, Tracks};
use slow::{Patience, SlowLine};
use subtitles::{Cue, SubtitleOverlay};

use ctl::start_volume;
pub(crate) use ctl::{Ctl, Menu, VOLUME_STEP, volume_label};

// Player libraries, bundled as hashed files next to the app and imported only
// when needed. Not minified again: they ship minified and unmodified.
static HLS_MODULE: Asset = asset!(
    "/assets/vendor/hls.js-1.7.3/hls.esm.min.js",
    AssetOptions::js().with_minify(false).with_preload(false)
);
static HLS_WORKER: Asset = asset!(
    "/assets/vendor/hls.js-1.7.3/hls.worker.js",
    AssetOptions::js().with_minify(false).with_preload(false)
);
static PGS_MODULE: Asset = asset!(
    "/assets/vendor/libpgs-0.9.0/libpgs.js",
    AssetOptions::js().with_minify(false).with_preload(false)
);
static PGS_WORKER: Asset = asset!(
    "/assets/vendor/libpgs-0.9.0/libpgs.worker.js",
    AssetOptions::js().with_minify(false).with_preload(false)
);

/// The same libraries inside a TV package, where `cargo xtask web-tv` puts them
/// as classic scripts (its `VENDOR` table must list the same names).
const PACKAGED_HLS: &str = "vendor/hls.js";
const PACKAGED_PGS: &str = "vendor/libpgs.js";

pub(crate) fn libraries() -> PlayerLibraries {
    if lumara_platform::packaged::is_packaged() {
        return PlayerLibraries {
            hls: PlayerLibrary::Script {
                url: PACKAGED_HLS.to_string(),
            },
            pgs: PlayerLibrary::Script {
                url: PACKAGED_PGS.to_string(),
            },
        };
    }
    PlayerLibraries {
        hls: PlayerLibrary::Module {
            url: HLS_MODULE.to_string(),
            worker: HLS_WORKER.to_string(),
        },
        pgs: PlayerLibrary::Module {
            url: PGS_MODULE.to_string(),
            worker: PGS_WORKER.to_string(),
        },
    }
}

/// Seconds between progress reports while playing (Jellyfin's own clients
/// report about every 10 seconds).
const REPORT_EVERY: u32 = 10;
/// How long a click still belongs to the picture after the controls came up
/// under the pointer, in milliseconds.
const POINTER_SETTLES_MS: u64 = 300;
/// Seconds without progress before a direct play is retried as a stream.
const STALL_SECONDS: u32 = 10;
/// Seconds in a row the film has to move before the message about a slow
/// connection goes away by itself. A line that is nearly fast enough lets a
/// second through now and then.
const MOVING_AGAIN: u32 = 4;
/// Subtitles usually arrive at once; only say they're loading after this.
const SUBS_SLOW: Duration = Duration::from_millis(1500);
/// How long the notes about loading subtitles stay up: a sentence to read.
const SUBS_NOTE: Duration = Duration::from_secs(4);

/// Route component. Moving to the next episode reuses this route with a new
/// id; rendering the screen as a one-item keyed list makes Dioxus replace it
/// (a `key` on a lone child is ignored), so the next episode starts with a
/// fresh player instead of this one's state.
#[component]
pub fn Player(id: String, start: u64) -> Element {
    // For as long as anything plays, next episodes included.
    let focus = use_focus();
    use_hook(|| focus.playing(true));
    use_drop(move || focus.playing(false));
    use_context_provider(|| Lowered(Signal::new(None)));
    rsx! {
        for key in [id] {
            PlayerScreen { key: "{key}", id: key.clone(), start }
        }
    }
}

/// The quality the viewer asked for on a slow connection. Kept here, so the
/// next episode doesn't have to get stuck first.
#[derive(Clone, Copy)]
struct Lowered(Signal<Option<u64>>);

#[component]
fn PlayerScreen(id: String, start: u64) -> Element {
    let conn = use_connection();
    // The page Play was pressed on, to dim until the film moves.
    let lights = use_hook(|| crate::scene::take_lights(&id));
    // Move the play queue on (or drop it) now that this title is playing.
    let queue = crate::queue::use_play_queue();
    let arrive_id = id.clone();
    use_hook(move || {
        queue.arrive(&arrive_id);
        // A film or episode takes over the screen and the speakers.
        if let Some(music) = try_consume_context::<crate::music::MusicPlayer>() {
            music.pause();
        }
    });
    let app = use_app();
    let nav = navigator();
    let focus = use_focus();
    let prefs = use_hook(|| session::prefs(&app));
    let viewing = crate::viewing::use_viewing();
    use_hook(move || {
        let mut sleep = viewing.sleep;
        if sleep.peek().is_stale(js_now()) {
            sleep.set(Sleep::Off);
        }
    });
    // After how many episodes to ask "Still watching?" (0 = never).
    let ask_after: u32 = use_hook(|| {
        app.choice("playback.still_watching", "5")
            .parse()
            .unwrap_or(0)
    });
    // How bright subtitles are over HDR, in percent.
    let hdr_light: u32 = use_hook(|| {
        app.choice("playback.subtitle_hdr_brightness", "100")
            .parse()
            .unwrap_or(100)
    });
    let never_convert_video = prefs.never_transcode_video;
    let prefs_cap = prefs.max_bitrate;
    let steps = use_hook(|| session::seek_steps(&app));
    let sideways = use_hook(|| session::sideways(&app));
    let skip = use_hook(|| session::SkipRules::from_settings(&app));
    // When to offer the next episode, in seconds before the end; `None` goes
    // by the credits.
    let up_next_at: Option<f64> =
        use_hook(|| app.choice("playback.up_next_at", "credits").parse().ok());
    let second_top = use_hook(|| app.choice("playback.second_subtitle_position", "above") == "top");
    let autoplay = use_hook(|| app.flag("playback.autoplay_next", true));
    let sub_style = use_hook(|| subtitles::SubtitleStyle::from_settings(&app));
    let hdr_style = use_hook(|| subtitles::SubtitleStyle::from_settings(&app).over_hdr(&app));
    let styled_subs = use_hook(|| app.flag("playback.styled_subtitles", true));
    let letter_keys = use_hook(|| app.flag("navigation.keyboard_shortcuts", true));
    let start_fullscreen = use_hook(|| {
        app.form() != crate::form::FormFactor::Tv && app.flag("playback.start_fullscreen", true)
    });
    // On touch screens a tap shows or hides the controls instead of pausing.
    let touch = use_hook(|| app.form() == crate::form::FormFactor::Touch);

    let Lowered(mut lowered) = use_context::<Lowered>();
    let ctl = use_context_provider(|| Ctl {
        video: Signal::new(None),
        prepared: Signal::new(None),
        extras: Signal::new(session::Extras::default()),
        position: Signal::new(start as f64),
        duration: Signal::new(0.0),
        buffered: Signal::new(0.0),
        paused: Signal::new(true),
        waiting: Signal::new(true),
        opening: Signal::new(Opening::Asked),
        visible: Signal::new(true),
        hid_at: Signal::new(0.0),
        shown_at: Signal::new(0.0),
        lanes: Signal::new(lanes::Lanes::default()),
        activity: Signal::new(0),
        menu: Signal::new(None),
        tracks: Signal::new(Tracks {
            limit: *lowered.peek(),
            ..Default::default()
        }),
        subtitle: Signal::new(None),
        audio: Signal::new(None),
        resume_at: Signal::new(start as f64),
        preview: Signal::new(None),
        up_next_cancelled: Signal::new(false),
        needs_gesture: Signal::new(false),
        started: Signal::new(false),
        error: Signal::new(None),
        fill: Signal::new(app.choice("playback.picture_fit", "fit") == "fill"),
        bar_h: Signal::new(0.0),
        pause_idle: Signal::new(false),
        pause_screen: app.flag("playback.pause_screen", true),
        subs_loading: Signal::new(false),
        second_loading: Signal::new(false),
        toast: Signal::new(None),
        volume: Signal::new(start_volume(&app)),
        muted: Signal::new(false),
        sub_delay: Signal::new(0.0),
        second_pick: Signal::new(None),
        second_language: CopyValue::new(
            Some(app.choice("playback.second_subtitle", "off")).filter(|l| l != "off"),
        ),
        fetching: Signal::new(None),
        pending: Signal::new(None),
        run: CopyValue::new(jump::Run::default()),
        hide_after: Duration::from_secs(
            app.choice("playback.controls_hide", "3")
                .parse()
                .unwrap_or(3),
        ),
        caps: CopyValue::new(Rc::new(session::capabilities_for(&app))),
        viewing,
    });
    let Ctl {
        video,
        mut prepared,
        mut extras,
        mut position,
        mut duration,
        mut buffered,
        mut paused,
        mut waiting,
        mut opening,
        mut started,
        mut error,
        mut needs_gesture,
        ..
    } = ctl;
    // The film's artwork stands in for it until its first picture; a change of
    // track later on just goes dark for a moment.
    let mut opened_once = use_signal(|| false);
    let mut cues = use_signal(Vec::<Cue>::new);
    // Counts subtitle choices, so a slow reply to an earlier one is dropped.
    let mut subs_turn = use_hook(|| CopyValue::new(0_u64));
    let mut ass = use_signal(|| None::<Rc<Track>>);
    // Fonts attached to the video, loaded once for its first styled track.
    let mut fonts = use_signal(Vec::<LoadedFont>::new);
    let mut fonts_requested = use_signal(|| false);
    let mut skipped = use_signal(Vec::<f64>::new);
    // For the on-device taste profile: seconds actually played (not seeked
    // over), and whether the video ran to its end. Read when leaving.
    let taste = crate::taste::use_taste();
    let mut watched = use_signal(|| 0.0_f64);
    let mut ended = use_signal(|| false);
    // Asking "Still watching?", with how many episodes have played by themselves.
    let mut still_watching = use_signal(|| None::<u32>);
    // Where the pointer was, to tell a real move from the browser's own
    // `mousemove` when something appears under a resting pointer.
    let mut pointer_at = use_hook(|| CopyValue::new(None::<(f64, f64)>));

    // A TV hid the app (see `away`). Meanwhile nothing loads or plays, and
    // the element's own events (it says 0:00 once emptied) don't count.
    let mut away = use_signal(|| false);
    // Came back: the video loads again, but waits for someone to press play.
    let mut wait_for_play = use_signal(|| false);
    // The server still has this playback open, from before the app was hidden.
    let mut kept_open = use_signal(|| false);
    // Bumped to load the same stream again, or to ask the server for a new one.
    let mut load_again = use_signal(|| 0_u32);
    let mut prepare_again = use_signal(|| 0_u32);
    // Counts loads, so one that was overtaken doesn't start playing.
    let mut load_turn = use_hook(|| CopyValue::new(0_u64));

    // The Stopped report for `prepared` has been made (see below). Off again
    // with every newly prepared stream.
    let closed = use_hook(|| CopyValue::new(false));

    // Builds a report for the current prepared playback.
    let build_report = move |event: ProgressEvent| {
        let server = conn.server()?;
        let Some(Ok(p)) = prepared.peek().clone() else {
            return None;
        };
        // A playback is closed once, and nothing follows. Leaving a converted
        // film reports Stopped in `leave` and comes past here again when the
        // screen is dropped; by then `started` is off, so that second report
        // would carry the place where playback began and undo the first.
        if *closed.peek() {
            return None;
        }
        if event == ProgressEvent::Stopped {
            let mut closed = closed;
            closed.set(true);
        }
        let v = video.peek().clone();
        let r = ProgressReport {
            event,
            item_id: p.item.id.clone(),
            media_source_id: p.source.id.clone(),
            play_session_id: p.play_session_id.clone(),
            // Before the first frame the element still says 0:00, which
            // would wipe the resume point; report where playback began.
            position_ticks: seconds_to_ticks(if *started.peek() {
                v.as_ref().map(|v| v.position()).unwrap_or(*position.peek())
            } else {
                *ctl.resume_at.peek()
            }),
            paused: v.as_ref().map(|v| v.paused()).unwrap_or(true),
            muted: v.as_ref().map(|v| v.muted()).unwrap_or(false),
            volume: v
                .as_ref()
                .map(|v| (v.volume() * 100.0).round() as u32)
                .unwrap_or(100),
            audio_index: *ctl.audio.peek(),
            subtitle_index: *ctl.subtitle.peek(),
            method: p.plan.rung.method(),
            live_stream_id: p.source.live_stream_id.clone(),
        };
        Some((server, r))
    };
    // Sends a report in the background (outlives this screen).
    let report = move |event: ProgressEvent| {
        if let Some((server, r)) = build_report(event) {
            dioxus::core::spawn_forever(async move {
                let _ = server.report_playback(&r).await;
            });
        }
    };

    // (Re)prepare whenever the track choice changes. The previous playback
    // is closed first so the server doesn't count it twice.
    let item_id = id.clone();
    use_effect(move || {
        let tracks = (ctl.tracks)();
        let _ = prepare_again();
        let item_id = item_id.clone();
        let prefs = prefs.clone();
        if *started.peek() || *kept_open.peek() {
            report(ProgressEvent::Stopped);
            started.set(false);
            kept_open.set(false);
        }
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let start = *ctl.resume_at.peek();
            let queued = queue.next_after(&item_id);
            // Asking again (another track, a stream instead of the file) names
            // the version that's open, see `session::version_in_use`.
            let version = queue
                .version_for(&item_id)
                .or_else(|| session::version_in_use(prepared.peek().as_ref()));
            let caps = ctl.caps.read().clone();
            let result = session::prepare(
                server.as_ref(),
                &item_id,
                start,
                tracks,
                &prefs,
                &caps,
                |item| viewing.languages(&app, item),
                version,
            )
            .await;
            if let Ok(p) = &result {
                ctl.subtitle.clone().set(p.subtitle);
                ctl.audio.clone().set(p.audio);
            }
            let mut closed = closed;
            closed.set(false);
            let opened = result
                .as_ref()
                .ok()
                .map(|p| (p.item.clone(), p.source.id.clone()));
            prepared.set(Some(result));
            if let Some((item, source_id)) = opened {
                let found = session::extras(server.as_ref(), &item, &source_id, queued).await;
                if *extras.peek() != found {
                    extras.set(found);
                }
            }
        });
    });

    // The connection can't keep up with the video (see `slow`).
    let mut slow = use_signal(|| None::<SlowLine>);
    let mut patience = use_hook(|| CopyValue::new(Patience::new()));
    let mut looking = use_hook(|| CopyValue::new(false));

    // Times the line and says so when it's what holds the film up. `false`
    // when it isn't, or when it can't be told.
    let line_is_slow = move || async move {
        let turn = *load_turn.peek();
        let source = match prepared.peek().as_ref() {
            Some(Ok(p)) if p.source.video().is_some() => p.source.bitrate,
            _ => return false,
        };
        let Some(server) = conn.server() else {
            return false;
        };
        if *looking.peek() {
            // Already being looked at: the same answer will do.
            while *looking.peek() {
                crate::time::sleep(Duration::from_millis(200)).await;
            }
            return slow.peek().is_some();
        }
        looking.set(true);
        let measured = slow::measure(server.as_ref()).await;
        looking.set(false);
        let needs = slow::needed(source, prefs_cap, ctl.tracks.peek().limit);
        let Some(line) = measured.and_then(|m| SlowLine::found(m, needs)) else {
            return false;
        };
        // Something else came first: another stream, a hidden app, an error.
        if *load_turn.peek() == turn && !*away.peek() && error.peek().is_none() {
            slow.set(Some(line));
        }
        true
    };

    // The server went out of reach: pause instead of running out of buffer
    // mid-scene, and carry on by itself when it's back (crate::fault).
    let health = crate::fault::use_health();
    let mut paused_for_net = use_signal(|| false);
    // The stream broke because the server was gone: a card says so until it's
    // back. A TV's own player reports that as a file it can't decode.
    let mut lost = use_signal(|| false);
    // The server was gone at some point since this stream was loaded, so an
    // error soon after it's back is still the broken connection.
    let mut outage = use_hook(|| CopyValue::new(false));

    // Remembers the place in a stream that broke.
    let mut keep_place = move || {
        let live = matches!(prepared.peek().as_ref(), Some(Ok(p)) if live::is_live(p));
        let playing = *started.peek();
        let mut resume_at = ctl.resume_at;
        let begin = *resume_at.peek();
        resume_at.set(away::continue_at(playing, *position.peek(), begin, live));
        started.set(false);
        if playing {
            kept_open.set(true);
        }
    };
    // Loads it again from there: the same file, or a new stream when the
    // server was making one.
    let mut pick_up = move || {
        let Some(Ok(p)) = prepared.peek().clone() else {
            return;
        };
        outage.set(false);
        paused_for_net.set(false);
        lost.set(false);
        if away::pause_for(p.plan.rung, live::is_live(&p)) == away::Pause::Keep {
            *load_again.write() += 1;
            return;
        }
        report(ProgressEvent::Stopped);
        kept_open.set(false);
        if let Some(server) = conn.server() {
            let session = p.play_session_id.clone();
            dioxus::core::spawn_forever(async move {
                let _ = server.stop_encoding(&session).await;
            });
        }
        *prepare_again.write() += 1;
    };
    // A smaller stream, from the same place. The old one is let go of first,
    // or it would take the line the new one needs.
    let lower_quality = move |limit: u64| {
        slow.set(None);
        patience.write().lowered();
        keep_place();
        *load_turn.write() += 1;
        waiting.set(true);
        opening.set(Opening::Asked);
        if let Some(v) = video.peek().as_ref() {
            v.unload();
        }
        if let (Some(server), Some(Ok(p))) = (conn.server(), prepared.peek().as_ref())
            && p.plan.rung != Rung::DirectPlay
        {
            let session = p.play_session_id.clone();
            dioxus::core::spawn_forever(async move {
                let _ = server.stop_encoding(&session).await;
            });
        }
        lowered.set(Some(limit));
        ctl.lower_quality(limit);
    };
    // The stream stopped with `message`, or just stands still (`None`). First
    // the server is asked whether it's there: only when it is can the film be
    // to blame, and only then do a converted stream or an error help.
    let mut failed = move |message: Option<String>| {
        let turn = *load_turn.peek();
        waiting.set(true);
        spawn(async move {
            let there = health.still_answers().await;
            if *load_turn.peek() != turn || *away.peek() {
                return;
            }
            if !there {
                keep_place();
                paused_for_net.set(false);
                waiting.set(false);
                lost.set(true);
            } else if *outage.peek() {
                keep_place();
                pick_up();
            } else if message.is_none() && line_is_slow().await {
                // Another stream of the same size would get stuck as well.
            } else if *load_turn.peek() != turn {
                // Asking about the line took a moment.
            } else if ctl.fall_back_to_stream() {
                started.set(false);
            } else if message.is_some() {
                error.set(message);
            }
        });
    };

    use_effect(move || {
        let reach = *health.reach.read();
        let Some(v) = ctl.video.peek().clone() else {
            return;
        };
        if reach == Reach::Unreachable {
            outage.set(true);
        }
        match reach {
            Reach::Unreachable if *started.peek() && !v.paused() => {
                v.pause();
                paused_for_net.set(true);
            }
            Reach::Ok if *lost.peek() => pick_up(),
            Reach::Ok if *paused_for_net.peek() => {
                paused_for_net.set(false);
                spawn(async move {
                    let _ = v.play().await;
                });
            }
            _ => {}
        }
    });

    // Load the stream once both the plan and the video element exist.
    use_effect(move || {
        let (Some(Ok(p)), Some(v)) = (prepared.read().clone(), video.read().clone()) else {
            return;
        };
        let _ = load_again();
        if *away.peek() {
            // Loads when the app is back on screen.
            return;
        }
        // A jump that was still being added up belonged to the picture before.
        ctl.pending.clone().set(None);
        let start = *ctl.resume_at.peek();
        let turn = {
            let mut n = load_turn.write();
            *n += 1;
            *n
        };
        let overtaken = move || *load_turn.peek() != turn;
        spawn(async move {
            waiting.set(true);
            opening.set(Opening::Asked);
            error.set(None);
            let src = VideoSource {
                url: p.url.clone(),
                hls: matches!(p.plan.target, StreamTarget::Hls(_)),
                device_hls: ctl.caps.read().device_hls,
                opens_at_place: ctl.caps.read().opens_at_place,
                start_seconds: start,
            };
            let loaded = v.load(&src, &libraries()).await;
            if overtaken() {
                return;
            }
            if let Err(e) = loaded {
                failed(Some(e));
                return;
            }
            // The file starts with the track the device likes. Not `p.audio`:
            // this may be the same file again after the app was hidden, with
            // another track picked in between.
            let audio = *ctl.audio.peek();
            if p.plan.rung == Rung::DirectPlay
                && audio.is_some_and(|i| !ctl.switch_in_file(i))
                && ctl.fall_back_to_stream()
            {
                return;
            }
            if *wait_for_play.peek() {
                wait_for_play.set(false);
                paused.set(true);
                waiting.set(false);
                opening.set(Opening::Done);
                ctl.poke();
            } else {
                let refused = v.play().await.is_err();
                if overtaken() {
                    return;
                }
                if refused {
                    // Autoplay blocked (no user gesture yet): show a play prompt.
                    needs_gesture.set(true);
                    paused.set(true);
                    opening.set(Opening::Done);
                }
            }
            started.set(true);
            if *kept_open.peek() {
                // The same viewing as before the app was hidden.
                kept_open.set(false);
                report(ProgressEvent::Progress);
                return;
            }
            report(ProgressEvent::Started);
            // Watching a title again brings it back to Continue watching if
            // the viewer had removed it (the title itself or its show).
            let mut ids = vec![p.item.id.as_str()];
            if let Some(ep) = p.item.episode.as_ref() {
                ids.push(ep.series_id.as_str());
            }
            consume_context::<crate::companion::Companion>().restore_to_resume(&ids);
        });
    });

    find_subs::use_fetcher(ctl);

    // The second set of subtitles: always plain text, so it keeps out of the
    // first one's way whatever that is.
    let mut second_cues = use_signal(Vec::<Cue>::new);
    let second = use_memo(move || ctl.second_now());
    use_effect(move || {
        let index = second();
        second_cues.set(Vec::new());
        let mut loading = ctl.second_loading;
        loading.set(false);
        let rel = match prepared.peek().as_ref() {
            Some(Ok(p)) => index
                .and_then(|i| p.source.stream(i))
                .and_then(|s| s.delivery_url.clone()),
            _ => None,
        };
        let Some(rel) = rel else { return };
        loading.set(true);
        // The first time, the server reads every track out of the film, which
        // can take a minute.
        spawn(async move {
            crate::time::sleep(SUBS_SLOW).await;
            if *second.peek() == index && *loading.peek() {
                ctl.flash_for(t("player.subtitles_loading").to_string(), SUBS_NOTE);
            }
        });
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let text = server.subtitle_text(&session::as_vtt(&rel)).await;
            // Another one may have been picked while this loaded.
            if *second.peek() != index {
                return;
            }
            loading.set(false);
            match text {
                Ok(text) => second_cues.set(subtitles::parse_vtt(&text)),
                Err(_) => ctl.flash_for(t("player.subtitles_failed").to_string(), SUBS_NOTE),
            }
        });
    });

    // Subtitles: styled ASS, text cues or a PGS renderer for the chosen track.
    use_effect(move || {
        let (chosen, source, item_id) = match prepared.read().as_ref() {
            Some(Ok(p)) => (
                (ctl.subtitle)().and_then(|i| p.source.stream(i).cloned()),
                Some(p.source.clone()),
                p.item.id.clone(),
            ),
            _ => (None, None, String::new()),
        };
        let v = video.read().clone();
        if let Some(v) = v.as_ref() {
            v.detach_pgs();
        }
        cues.set(Vec::new());
        ass.set(None);
        let mut loading = ctl.subs_loading;
        loading.set(false);
        let turn = {
            let mut t = subs_turn.write();
            *t += 1;
            *t
        };
        let current = move || *subs_turn.peek() == turn;
        let (Some(stream), Some(v)) = (chosen, v) else {
            return;
        };
        let Some(rel) = stream.delivery_url.clone() else {
            return;
        };
        loading.set(true);
        spawn(async move {
            crate::time::sleep(SUBS_SLOW).await;
            if current() && *loading.peek() {
                ctl.flash_for(t("player.subtitles_loading").to_string(), SUBS_NOTE);
            }
        });
        spawn(async move {
            let Some(server) = conn.server() else { return };
            if styled_subs
                && styled::is_styled(&stream)
                && let Some(track) = styled::load_track(&*server, &rel, &stream.codec).await
            {
                if !current() {
                    return;
                }
                loading.set(false);
                let wanted = track.script().font_names();
                ass.set(Some(Rc::new(track)));
                if !*fonts_requested.peek()
                    && let Some(source) = source
                {
                    fonts_requested.set(true);
                    styled::load_fonts(&*server, &item_id, &source, &wanted, fonts).await;
                }
                return;
            }
            // The styled file above may have taken a while to fail.
            if !current() {
                return;
            }
            let loaded = if stream.is_text {
                // Ask for WebVTT whatever the source format: the server
                // converts SRT and ASS on the fly, and that's what we draw.
                match server.subtitle_text(&session::as_vtt(&rel)).await {
                    Ok(text) if current() => {
                        cues.set(subtitles::parse_vtt(&text));
                        true
                    }
                    other => other.is_ok(),
                }
            } else if stream.codec == "pgssub" {
                v.attach_pgs(&server.absolute_url(&rel), &libraries())
                    .await
                    .is_ok()
            } else {
                // Other picture formats are part of the video (burned in).
                true
            };
            if current() {
                loading.set(false);
                if !loaded {
                    ctl.flash_for(t("player.subtitles_failed").to_string(), SUBS_NOTE);
                }
            }
        });
    });

    // Picture subtitles are drawn by libpgs, which has to be told.
    use_effect(move || {
        let delay = (ctl.sub_delay)();
        if let Some(v) = video.read().as_ref() {
            v.delay_pgs(delay);
        }
    });

    // Progress every REPORT_EVERY seconds of actual playback.
    // Also watches for a stuck direct play: some files load their metadata
    // but never decode (a codec the browser half-supports), which looks like
    // an endless spinner. No progress for STALL_SECONDS → ask for a stream.
    use_future(move || async move {
        let mut since = 0;
        let mut stuck = 0;
        let mut moving = 0;
        let mut last = -1.0;
        loop {
            crate::time::sleep(Duration::from_secs(1)).await;
            if viewing.sleep.peek().is_due(js_now()) {
                let mut sleep = viewing.sleep;
                sleep.set(Sleep::Off);
                if !*paused.peek()
                    && let Some(v) = video.peek().as_ref()
                {
                    v.pause();
                    ctl.flash_for(t("player.sleep.paused").to_string(), SUBS_NOTE);
                }
            }
            // Nothing on screen yet: waiting for the first picture.
            let first = !*started.peek()
                && matches!(prepared.peek().as_ref(), Some(Ok(_)))
                && *waiting.peek()
                && !(*lost.peek() || *away.peek() || *paused_for_net.peek())
                && slow.peek().is_none()
                && error.peek().is_none();
            if first {
                stuck = 0;
                if patience.write().second(true) {
                    spawn(async move {
                        line_is_slow().await;
                    });
                }
                continue;
            }
            if !*started.peek() || *paused.peek() || *ended.peek() {
                stuck = 0;
                continue;
            }
            let now = video.peek().as_ref().map(|v| v.position()).unwrap_or(0.0);
            let still = (now - last).abs() < 0.25;
            let worn = slow.peek().is_none() && patience.write().second(still);
            if still {
                stuck += 1;
                moving = 0;
                if stuck == STALL_SECONDS && slow.peek().is_none() {
                    failed(None);
                } else if worn {
                    // Many short stops: the film does play, so only the line
                    // can be the reason.
                    spawn(async move {
                        line_is_slow().await;
                    });
                }
            } else {
                stuck = 0;
                moving += 1;
                if moving == MOVING_AGAIN && slow.peek().is_some() {
                    slow.set(None);
                }
                // Normal playback moves about a second per tick (more at
                // higher speeds); bigger jumps are seeks and don't count.
                let step = now - last;
                if last >= 0.0 && step > 0.0 && step <= 3.0 {
                    *watched.write() += step;
                }
            }
            last = now;
            since += 1;
            if since >= REPORT_EVERY {
                since = 0;
                report(ProgressEvent::Progress);
            }
        }
    });

    // A TV hides the app: let go of the video. Shown again: bring it back,
    // paused at the same spot. What the server hears is explained in `away`.
    use_future(move || async move {
        if !lumara_platform::lifecycle::suspends_hidden_apps(app.platform()) {
            return;
        }
        let mut events = lumara_platform::lifecycle::Visibility::listen();
        let mut ask_again = false;
        while let Some(shown) = events.next().await {
            if shown == !*away.peek() {
                continue;
            }
            let v = video.peek().clone();
            if shown {
                away.set(false);
                if app.flag("playback.continue_on_return", false) {
                    wait_for_play.set(false);
                }
                // Nothing to bring back when it had failed: the message stays.
                if error.peek().is_some() {
                    wait_for_play.set(false);
                    continue;
                }
                let next = if ask_again {
                    &mut prepare_again
                } else {
                    &mut load_again
                };
                *next.write() += 1;
                ctl.poke();
                continue;
            }
            away.set(true);
            slow.set(None);
            wait_for_play.set(true);
            paused_for_net.set(false);
            lost.set(false);
            *load_turn.write() += 1;
            // The TV may have emptied the element already, which then says
            // 0:00: the last position it told us is the right one.
            let at = v
                .as_ref()
                .map(|v| v.position())
                .filter(|t| *t > 0.0)
                .unwrap_or(*position.peek());
            if let Some(v) = v.as_ref() {
                v.pause();
            }
            ask_again = false;
            if let Some(Ok(p)) = prepared.peek().clone() {
                let live = p.source.live_stream_id.is_some();
                let playing = *started.peek();
                let end = away::pause_for(p.plan.rung, live) == away::Pause::End;
                // First the position, then the reports: with `started` off
                // they give `resume_at`, not what the emptied element says.
                let mut resume_at = ctl.resume_at;
                let begin = *resume_at.peek();
                resume_at.set(away::continue_at(playing, at, begin, live));
                started.set(false);
                if end {
                    report(ProgressEvent::Stopped);
                    ask_again = true;
                    if let Some(server) = conn.server() {
                        let session = p.play_session_id.clone();
                        dioxus::core::spawn_forever(async move {
                            let _ = server.stop_encoding(&session).await;
                        });
                    }
                } else if playing {
                    report(ProgressEvent::Progress);
                    kept_open.set(true);
                }
            }
            paused.set(true);
            if let Some(v) = v {
                v.unload();
            }
        }
    });

    // Leaving the player: final report, stop any conversion, free hls.js.
    use_drop(move || {
        // Tell the taste engine how this viewing went (it ignores anything
        // that isn't a film or an episode, and anything while it's off).
        if let Some(Ok(p)) = prepared.peek().as_ref() {
            let length = *duration.peek();
            // An element that was just emptied (a TV hid the app) says 0:00.
            let at = video
                .peek()
                .as_ref()
                .filter(|_| *started.peek())
                .map(|v| v.position())
                .unwrap_or(*position.peek());
            if length > 0.0
                && let Some(kind) = lumara_taste::classify_play(
                    start as f64 / length,
                    at / length,
                    *watched.peek(),
                    length,
                    *ended.peek(),
                )
            {
                taste.record(p.item.clone(), kind);
            }
        }
        if let Some(v) = video.peek().as_ref() {
            v.leave_fullscreen();
        }
        if let Some(v) = video.peek().as_ref() {
            v.detach_pgs();
        }
        for f in fonts.write().drain(..) {
            f.remove();
        }
        // Anything but the original file is made on the server, also when it
        // only repackages the file and copies picture and sound.
        let converting =
            matches!(prepared.peek().as_ref(), Some(Ok(p)) if p.plan.rung != Rung::DirectPlay);
        // Jellyfin 12 ends a conversion only when it gets the Stopped report
        // for its play session, so send it even when leaving before the first
        // frame (still loading, or after an error); otherwise ffmpeg keeps
        // running on the server until its idle timeout.
        if *started.peek() || *kept_open.peek() || converting {
            report(ProgressEvent::Stopped);
        }
        if converting && let (Some(server), Some(Ok(p))) = (conn.server(), prepared.peek().clone())
        {
            dioxus::core::spawn_forever(async move {
                let _ = server.stop_encoding(&p.play_session_id).await;
            });
        }
        if let Some(v) = video.peek().as_ref() {
            v.unload();
        }
    });

    // Leaves the player after the final report has reached the server (up to
    // 1.5 s), so the screen we return to shows the new resume point.
    // Refreshes the screen we return to once the final report has landed
    // (see `leave`).
    let actions = crate::item_actions::use_item_actions();
    let mut leave = move |to: Option<Route>| {
        // Build the report while `started` is still true: once it's false,
        // `build_report` reports where playback began instead of where it is,
        // which silently put every resume point back to its starting place.
        let last = if *started.peek() || *kept_open.peek() {
            let r = build_report(ProgressEvent::Stopped);
            started.set(false);
            kept_open.set(false);
            r
        } else {
            None
        };
        spawn(async move {
            if let Some((server, r)) = last {
                let done = std::rc::Rc::new(std::cell::Cell::new(false));
                let flag = done.clone();
                dioxus::core::spawn_forever(async move {
                    let _ = server.report_playback(&r).await;
                    flag.set(true);
                    // Stopping a converted stream can take longer than we
                    // wait below; when the report does land, the page we're
                    // back on (details, Home rows) reloads its resume point.
                    actions.changed();
                });
                // Half a second at most: a server ending a conversion takes
                // two, and a film that stays up that long after Back or Stop
                // feels like a button press that got lost.
                for _ in 0..10 {
                    if done.get() {
                        break;
                    }
                    crate::time::sleep(Duration::from_millis(50)).await;
                }
            }
            match to {
                Some(route) => {
                    nav.replace(route);
                }
                None if nav.can_go_back() => crate::app::go_back(),
                None => {
                    nav.replace(Route::Home {});
                }
            }
        });
    };
    let mut exit = move || leave(None);
    // The TV asked for another title while this one is open. Leaving the usual
    // way first saves the place in this one. Asking for the title that's
    // already playing changes nothing.
    let launch = use_context::<crate::launch::Launch>();
    let playing_id = id.clone();
    use_effect(move || {
        if !launch.is_waiting() {
            return;
        }
        let (Some(request), Some(server)) = (launch.take(), conn.server()) else {
            return;
        };
        if request.play && request.item == playing_id {
            return;
        }
        spawn(async move {
            leave(Some(
                crate::launch::route_for(&app, server.as_ref(), request).await,
            ));
        });
    });
    let mut play_next = move || {
        let next = extras.peek().next.clone();
        if let Some(next) = next {
            leave(Some(Route::Player {
                id: next.id,
                start: 0,
            }));
        }
    };

    let mut on_time = move || {
        let Some(v) = video.peek().clone() else {
            return;
        };
        if *away.peek() {
            return;
        }
        let t = v.position();
        let was = *opening.peek();
        if was.covers() && !was.clock(t).covers() {
            opening.set(Opening::Done);
            waiting.set(false);
        }
        // While presses add up, the bar shows where they'll land.
        if ctl.pending.peek().is_none() {
            position.set(t);
        }
        buffered.set(v.buffered_until());
        if let Some(d) = v.duration() {
            duration.set(d);
        }
        // Automatic skipping, once per segment so seeking back into an
        // intro lets you watch it.
        if let Some(seg) = session::segment_at(&extras.peek().segments, t)
            && skip.of(seg.kind) == session::Skip::Auto
            && !skipped.peek().contains(&seg.start)
        {
            skipped.write().push(seg.start);
            v.seek(seg.end);
        }
    };

    // The player says it plays, at this place. See `opening`.
    let mut says_it_plays = move || {
        let at = video.peek().as_ref().map_or(0.0, |v| v.position());
        let now = opening.peek().says(at);
        if now != *opening.peek() {
            opening.set(now);
        }
    };

    // What each player shortcut does.
    let mut rate = use_signal(|| 1.0f64);
    let speeds = extras::has_speeds(app.platform());
    // Hold Right (or press and hold the picture) for double speed.
    let mut hold = use_signal(extras::Hold::default);
    // A press that became a hold mustn't also count as a click on release.
    let mut swallow_click = use_signal(|| false);
    let mut apply_rate = move |r: f64| {
        rate.set(r);
        if let Some(v) = video.peek().as_ref() {
            v.set_rate(r);
        }
    };
    let mut hold_event = move |e: extras::HoldEvent| match e {
        extras::HoldEvent::Start => {
            apply_rate(extras::HOLD_RATE);
            ctl.flash(t("player.hold_speed").to_string());
        }
        extras::HoldEvent::Restore(r) => {
            apply_rate(r);
            ctl.flash(format!("{r}\u{00d7}"));
        }
        extras::HoldEvent::Wait | extras::HoldEvent::Tap => {}
    };
    // Frame rate of the video stream, for frame stepping.
    let fps = move || -> Option<f64> {
        match prepared.peek().as_ref() {
            Some(Ok(p)) => tracks_of(p, StreamKind::Video)
                .first()
                .and_then(|s| s.frame_rate),
            _ => None,
        }
    };
    let flash = move |text: String| ctl.flash(text);
    let menu_focus = focus.clone();
    let mut run_action = move |action: Action| {
        let v = video.peek().clone();
        match action {
            Action::PlayPause if !*ctl.visible.peek() => ctl.toggle_bare(&menu_focus),
            Action::PlayPause => {
                ctl.toggle_play();
                ctl.poke();
            }
            Action::JumpBack | Action::JumpForward => {
                ctl.jump(if action == Action::JumpBack {
                    -steps.back
                } else {
                    steps.forward
                });
                ctl.poke();
            }
            Action::Fullscreen => {
                if let Some(v) = v {
                    v.toggle_fullscreen();
                }
            }
            Action::Mute => {
                if v.is_some() {
                    let muted = ctl.toggle_mute();
                    flash(
                        t(if muted {
                            "player.muted"
                        } else {
                            "player.unmuted"
                        })
                        .to_string(),
                    );
                }
            }
            Action::VolumeUp | Action::VolumeDown => {
                if v.is_some() {
                    let delta = if action == Action::VolumeUp {
                        VOLUME_STEP
                    } else {
                        -VOLUME_STEP
                    };
                    // Read into a local first: a `peek()` guard kept alive
                    // across `set_volume` makes its write panic.
                    let now = *ctl.volume.peek();
                    ctl.set_volume(now + delta);
                    let mut app = app;
                    ctl.save_volume(&mut app);
                    let after = *ctl.volume.peek();
                    flash(volume_label(after));
                }
            }
            Action::Subtitles | Action::Audio => {
                let Some(Ok(p)) = prepared.peek().clone() else {
                    return;
                };
                if action == Action::Subtitles {
                    // Off, then each track in turn, then off again.
                    let mut options: Vec<Option<u32>> = vec![None];
                    options.extend(
                        tracks_of(&p, StreamKind::Subtitle)
                            .iter()
                            .map(|s| Some(s.index)),
                    );
                    let now = *ctl.subtitle.peek();
                    let at = options.iter().position(|o| *o == now).unwrap_or(0);
                    let next = options[(at + 1) % options.len()];
                    let label = next
                        .and_then(|i| p.source.stream(i))
                        .map(|s| s.label())
                        .unwrap_or_else(|| t("player.subtitles_off").to_string());
                    ctl.set_subtitle(next);
                    flash(t("player.subtitles_now").replace("{label}", &label));
                } else {
                    let audio = tracks_of(&p, StreamKind::Audio);
                    if audio.len() < 2 {
                        return;
                    }
                    let at = audio
                        .iter()
                        .position(|s| Some(s.index) == *ctl.audio.peek())
                        .unwrap_or(0);
                    let next = &audio[(at + 1) % audio.len()];
                    flash(t("player.audio_now").replace("{label}", &next.label()));
                    ctl.set_audio(next.index);
                }
            }
            Action::Info => {
                controls::toggle_menu(ctl, &menu_focus, Menu::Info);
                if ctl.menu.peek().is_none() {
                    menu_focus.focus("player-play");
                }
            }
            Action::Skip => {
                let end = session::segment_at(&extras.peek().segments, *position.peek())
                    .map(|seg| seg.end);
                if let Some(end) = end {
                    ctl.seek_to(end);
                }
            }
            Action::Next => play_next(),
            Action::SpeedUp | Action::SpeedDown | Action::SpeedReset if !speeds => {}
            Action::SpeedUp | Action::SpeedDown | Action::SpeedReset => {
                // Half to double speed in quarter steps, like most players.
                const RATES: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
                let now = *rate.peek();
                let at = RATES
                    .iter()
                    .position(|r| (*r - now).abs() < 0.01)
                    .unwrap_or(2);
                let next = match action {
                    Action::SpeedUp => RATES[(at + 1).min(RATES.len() - 1)],
                    Action::SpeedDown => RATES[at.saturating_sub(1)],
                    _ => 1.0,
                };
                rate.set(next);
                if let Some(v) = v {
                    v.set_rate(next);
                }
                flash(format!("{next}\u{00d7}"));
            }
            Action::Fit => {
                let mut app = app;
                let fill = ctl.toggle_fill(&mut app);
                flash(t(if fill { "player.fill" } else { "player.fit" }).to_string());
            }
            Action::Bookmark => {
                if let Some(Ok(p)) = prepared.peek().as_ref() {
                    flash(bookmarks::add_here(&p.item, *position.peek()));
                }
            }
            Action::Pip => {
                if let Some(v) = v.filter(|v| v.pip_supported()) {
                    v.toggle_pip();
                }
            }
            Action::FrameBack | Action::FrameForward => {
                if let Some(v) = v {
                    // Frame stepping only makes sense while paused.
                    if !v.paused() {
                        v.pause();
                    }
                    let target = extras::frame_step(
                        v.position(),
                        action == Action::FrameForward,
                        fps(),
                        *duration.peek(),
                    );
                    v.seek(target);
                    ctl.poke();
                }
            }
            Action::Search | Action::Home | Action::Help => {}
        }
    };
    // The sleep timer's button on the remote: each press is the next choice.
    let step_sleep = move || {
        let has_end = matches!(prepared.peek().as_ref(), Some(Ok(p)) if !live::is_live(p));
        let next = viewing.sleep.peek().next(js_now(), has_end);
        ctl.set_sleep(next);
    };

    // The controls have only just come up. Pressing a Magic Remote's wheel
    // moves its pointer a little: the controls appear under it, and the click
    // that follows is still meant for the picture. A finger doesn't slip.
    let mut new_controls = use_signal(|| false);
    use_effect(move || {
        let since = (ctl.shown_at)();
        if touch || since == 0.0 {
            return;
        }
        new_controls.set(true);
        spawn(async move {
            crate::time::sleep(Duration::from_millis(POINTER_SETTLES_MS)).await;
            if *ctl.shown_at.peek() == since {
                new_controls.set(false);
            }
        });
    });

    // A jump from the bare picture is on its way to the scrub bar.
    let mut to_bar = use_signal(|| false);
    let keydown = move |evt: KeyboardEvent| {
        let key = evt.key().to_string();
        let k = keys::map(&key, crate::app::key_code(&evt));
        viewing.attended();
        // "Still watching?" and the message about a slow connection have their
        // buttons and nothing behind them to control.
        if still_watching.peek().is_some() || slow.peek().is_some() {
            let dir = match k {
                Some(RemoteKey::Back) => {
                    evt.prevent_default();
                    exit();
                    return;
                }
                Some(RemoteKey::Up) => Direction::Up,
                Some(RemoteKey::Down) => Direction::Down,
                Some(RemoteKey::Left) => Direction::Left,
                Some(RemoteKey::Right) => Direction::Right,
                _ => return,
            };
            evt.prevent_default();
            let f = focus.clone();
            spawn(async move {
                f.navigate(dir, false, false, false).await;
            });
            return;
        }
        let showing = *ctl.visible.peek();
        // Space always plays and pauses, on any keyboard.
        if key == " " {
            evt.prevent_default();
            if showing {
                ctl.toggle_play();
                ctl.poke();
            } else {
                ctl.toggle_bare(&focus);
            }
            return;
        }
        // Keyboard shortcuts from Settings (none of them can be arrows,
        // Enter or Esc, so they never collide with remote keys).
        let action = if letter_keys {
            crate::shortcuts::press(&evt)
                .and_then(|b| crate::shortcuts::find(&app, &b, &Action::PLAYER))
        } else {
            None
        };
        if let Some(action) = action {
            evt.prevent_default();
            run_action(action);
            return;
        }
        // Shift+1 .. Shift+9: jump to 10 % .. 90 % (by physical key, since
        // Shift+1 types a different character on each keyboard layout).
        if letter_keys
            && let Some(to) = extras::percent_target(
                &evt.code().to_string(),
                evt.modifiers().shift(),
                *duration.peek(),
            )
        {
            evt.prevent_default();
            ctl.seek_to(to);
            let pct = (to / *duration.peek() * 100.0).round();
            ctl.flash(t("player.at_percent").replace("{n}", &pct.to_string()));
            ctl.poke();
            return;
        }
        let Some(k) = k else { return };
        // Any other key ends a hold whose key-up went missing.
        if k != RemoteKey::Right && hold.peek().active() {
            let e = hold.write().release();
            hold_event(e);
        }
        // The controls went away just as the button was pressed: it was meant
        // for the button that was selected, not to jump through the film. Play
        // doesn't count, it's where the selection rests while watching.
        if !showing
            && matches!(k, RemoteKey::Left | RemoteKey::Right)
            && js_now() - *ctl.hid_at.peek() < lanes::JUST_HID_MS
            && !matches!(
                focus.current().as_deref(),
                Some("player-scrub" | "player-play") | None
            )
        {
            evt.prevent_default();
            ctl.poke();
            return;
        }
        match k {
            RemoteKey::Back => {
                evt.prevent_default();
                let menu = *ctl.menu.peek();
                if matches!(menu, Some(Menu::Second | Menu::FindSubtitles)) {
                    // Opened from the subtitle menu: back to it.
                    controls::toggle_menu(ctl, &focus, Menu::Subtitles);
                } else if menu.is_some() {
                    // The selection goes back to the menu's button.
                    ctl.menu.clone().set(None);
                } else if showing && !*paused.peek() {
                    ctl.visible.clone().set(false);
                } else {
                    exit();
                }
            }
            RemoteKey::PlayPause if !showing => ctl.toggle_bare(&focus),
            RemoteKey::PlayPause => {
                ctl.toggle_play();
                ctl.poke();
            }
            // Separate buttons say what they want, so pressing Play twice
            // doesn't pause. Either way the controls show where the film is.
            RemoteKey::Play | RemoteKey::Pause => {
                evt.prevent_default();
                if *paused.peek() != (k == RemoteKey::Play) {
                    ctl.poke();
                } else if showing {
                    ctl.toggle_play();
                    ctl.poke();
                } else {
                    ctl.toggle_bare(&focus);
                }
            }
            RemoteKey::Stop => {
                evt.prevent_default();
                exit();
            }
            RemoteKey::Rewind | RemoteKey::FastForward => {
                evt.prevent_default();
                ctl.jump(if k == RemoteKey::FastForward {
                    steps.forward
                } else {
                    -steps.back
                });
                ctl.poke();
            }
            // Left and Right go along the buttons, if the viewer wants that.
            // The first press shows where they start.
            RemoteKey::Left | RemoteKey::Right
                if !showing && sideways == session::Sideways::Buttons =>
            {
                evt.prevent_default();
                ctl.back_to_buttons(&focus);
            }
            // Right with the controls hidden: a tap jumps forward on release,
            // holding it plays at double speed (extras::Hold).
            RemoteKey::Right if !showing && speeds => {
                evt.prevent_default();
                let now = js_now();
                let r = *rate.peek();
                let e = hold.write().press(now, r);
                hold_event(e);
            }
            // Jumping from the bare picture. The bar takes over once it's
            // there; until then a held button keeps coming here, and must not
            // wander along the buttons instead.
            RemoteKey::Left | RemoteKey::Right if !showing || to_bar() => {
                evt.prevent_default();
                ctl.meant(true);
                ctl.jump(if k == RemoteKey::Right {
                    steps.forward
                } else {
                    -steps.back
                });
                ctl.poke();
                if !showing && !speeds {
                    to_bar.set(true);
                    let f = focus.clone();
                    spawn(async move {
                        crate::time::sleep(Duration::from_millis(32)).await;
                        f.focus("player-scrub");
                        to_bar.set(false);
                    });
                }
            }
            RemoteKey::Select if !showing => {
                evt.prevent_default();
                // Held down, it would play and pause in turn.
                if !evt.is_auto_repeating() {
                    ctl.toggle_bare(&focus);
                }
            }
            RemoteKey::Up | RemoteKey::Down | RemoteKey::Left | RemoteKey::Right => {
                evt.prevent_default();
                if !showing {
                    // Up from the scrub bar leaves the selection there.
                    if k == RemoteKey::Up && focus.current().as_deref() == Some("player-scrub") {
                        ctl.poke();
                    } else {
                        ctl.back_to_buttons(&focus);
                    }
                    return;
                }
                ctl.poke();
                // Inside a menu there's nothing to slip to.
                let along = matches!(k, RemoteKey::Left | RemoteKey::Right);
                if ctl.menu.peek().is_none() && !ctl.meant(along) {
                    return;
                }
                let dir = match k {
                    RemoteKey::Up => Direction::Up,
                    RemoteKey::Down => Direction::Down,
                    RemoteKey::Left => Direction::Left,
                    _ => Direction::Right,
                };
                let f = focus.clone();
                spawn(async move {
                    // Down from the bar returns to the button it was left from.
                    f.navigate(dir, true, false, false).await;
                });
            }
            RemoteKey::Red | RemoteKey::Green | RemoteKey::Yellow | RemoteKey::Blue => {
                match crate::shortcuts::color_key(&app, k) {
                    // The shell opens these, wherever the button is pressed.
                    Some(ColorAction::Do(Action::Search | Action::Home)) | None => {}
                    Some(ColorAction::Do(action)) => {
                        evt.prevent_default();
                        // A menu rather than the keyboard's "next track": a
                        // film can have thirty subtitles.
                        let menu = match action {
                            Action::Audio => Menu::Audio,
                            Action::Subtitles => Menu::Subtitles,
                            _ => return run_action(action),
                        };
                        controls::toggle_menu(ctl, &focus, menu);
                    }
                    Some(ColorAction::SleepTimer) => {
                        evt.prevent_default();
                        step_sleep();
                    }
                }
            }
            _ => ctl.poke(),
        }
    };

    // The time (or picture) over the scrub bar stands where subtitles do.
    let peeking = use_memo(move || ctl.preview.read().is_some());
    let state = prepared.read().clone();
    let p_ok = match &state {
        Some(Ok(p)) => Some(p.clone()),
        _ => None,
    };
    let next = extras.read().next.clone();
    let near_end = next.is_some()
        && *duration.read() > 0.0
        && *position.read()
            >= session::up_next_from(&extras.read().segments, *duration.read(), up_next_at);
    let segment = session::segment_at(&extras.read().segments, *position.read())
        .cloned()
        .filter(|s| skip.of(s.kind) == session::Skip::Button);
    let raised = *ctl.visible.read() || near_end;
    // The sleep timer stops after this title: don't announce another.
    let next_starts = autoplay && *viewing.sleep.read() != Sleep::EndOfTitle;
    // White is drawn at full HDR brightness over an HDR picture. A picture the
    // server converted is no longer HDR.
    let over_hdr = p_ok.as_ref().is_some_and(|p| {
        p.plan.rung != Rung::VideoConversion
            && p.source
                .video()
                .is_some_and(|v| v.range != lumara_core::playback::VideoRange::Sdr)
    });
    let dim = over_hdr && hdr_light < 100;
    let drawn_as_text = ass.read().is_none()
        && p_ok
            .as_ref()
            .and_then(|p| p.source.stream((ctl.subtitle)()?))
            .is_some_and(|s| s.is_text);
    let mut look = String::new();
    if *ctl.bar_h.read() > 0.0 {
        look.push_str(&format!("--lm-bar-h: {}px;", *ctl.bar_h.read()));
    }
    if dim {
        look.push_str(&format!("--lm-sub-light: {hdr_light}%;"));
    }

    rsx! {
        div {
            class: "lm-player",
            // The player is always dark: its title and controls sit over the
            // picture on black, so the Light theme's dark text would vanish.
            // OLED keeps its own (darker) tokens.
            "data-theme": if app.appearance().theme == "oled" { "oled" } else { "dark" },
            "data-controls": if *ctl.visible.read() { "shown" } else { "hidden" },
            "data-new": if new_controls() { "true" },
            "data-pause-screen": if (ctl.pause_idle)() && paused() && still_watching().is_none() { "true" } else { "false" },
            "data-raised": if raised { "true" } else { "false" },
            "data-sub-dim": if dim { "true" } else { "false" },
            "data-peeking": if peeking() { "true" } else { "false" },
            style: "{look}",
            tabindex: "-1",
            onkeydown: keydown,
            onkeyup: move |evt: KeyboardEvent| {
                let k = keys::map(&evt.key().to_string(), crate::app::key_code(&evt));
                if k == Some(RemoteKey::Right) {
                    let e = hold.write().release();
                    if e == extras::HoldEvent::Tap {
                        ctl.jump(steps.forward);
                        ctl.poke();
                    }
                    hold_event(e);
                }
            },
            onmousemove: move |evt: MouseEvent| {
                let p = evt.screen_coordinates();
                let was = pointer_at.replace(Some((p.x, p.y)));
                if was.is_some_and(|w| w != (p.x, p.y)) {
                    viewing.attended();
                }
                ctl.poke();
            },
            video {
                class: "lm-player-video",
                "data-fit": if (ctl.fill)() { "fill" } else { "fit" },
                "playsinline": "true",
                onmounted: move |evt: MountedEvent| {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(el) = evt.data().downcast::<web_sys::Element>().cloned() {
                        let mut v = video;
                        let handle = lumara_platform::player::Video::from_element(el);
                        if let Some(h) = handle.as_ref() {
                            let start = *ctl.volume.peek();
                            h.set_volume(start);
                        }
                        // Still inside the Play click's user activation, which
                        // browsers require before going full screen.
                        if start_fullscreen && let Some(h) = handle.as_ref() {
                            h.enter_fullscreen();
                        }
                        v.set(handle);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = (evt, start_fullscreen);
                },
                // Press and hold the picture for double speed (touch and mouse).
                onpointerdown: move |e: PointerEvent| {
                    // First finger or the main mouse button only (same rule
                    // as the scrub bar).
                    if !e.is_primary() || e.trigger_button().is_some_and(|b| b != dioxus::html::input_data::MouseButton::Primary) {
                        return;
                    }
                    if !speeds {
                        return;
                    }
                    let r = *rate.peek();
                    hold.write().press(js_now(), r);
                    spawn(async move {
                        crate::time::sleep(Duration::from_millis(extras::HOLD_MS as u64 + 20)).await;
                        let r = *rate.peek();
                        let e = hold.write().tick(js_now(), r);
                        hold_event(e);
                    });
                },
                onpointerup: move |_| {
                    let e = hold.write().release();
                    if matches!(e, extras::HoldEvent::Restore(_)) {
                        swallow_click.set(true);
                    }
                    hold_event(e);
                },
                onpointercancel: move |_| {
                    let e = hold.write().release();
                    hold_event(e);
                },
                // Pressed, then dragged off the picture: its pointerup goes
                // elsewhere, so leaving ends the hold (no click follows).
                onpointerleave: move |_| {
                    let e = hold.write().release();
                    hold_event(e);
                },
                onclick: move |_| {
                    viewing.attended();
                    if *swallow_click.peek() {
                        swallow_click.set(false);
                        return;
                    }
                    if touch && *ctl.visible.peek() {
                        ctl.visible.clone().set(false);
                    } else if touch {
                        ctl.poke();
                    } else {
                        ctl.toggle_play();
                        ctl.poke();
                    }
                },
                ontimeupdate: move |_| on_time(),
                ondurationchange: move |_| on_time(),
                onplaying: move |_| {
                    paused.set(false);
                    says_it_plays();
                    if !opening.peek().covers() { waiting.set(false); }
                },
                // A jump while opening (skipping an intro right away) moves the
                // clock without the film running.
                onseeking: move |_| if matches!(*opening.peek(), Opening::Says(_)) { says_it_plays() },
                onplay: move |_| {
                    paused.set(false);
                    needs_gesture.set(false);
                    if *started.peek() { report(ProgressEvent::Progress); }
                    ctl.poke();
                },
                onpause: move |_| {
                    paused.set(true);
                    let now = opening.peek().paused();
                    if now != *opening.peek() { opening.set(now); }
                    // Shows the controls and starts the pause screen timer.
                    ctl.poke();
                    if *started.peek() { report(ProgressEvent::Progress); }
                },
                onwaiting: move |_| waiting.set(true),
                // Not while opening: LG's player says this too early.
                oncanplay: move |_| if !opening.peek().covers() { waiting.set(false) },
                onseeked: move |_| { if *started.peek() { report(ProgressEvent::Progress); } },
                onended: move |_| {
                    ended.set(true);
                    let has_next = extras.peek().next.is_some();
                    let mut sleep = viewing.sleep;
                    if *sleep.peek() == Sleep::EndOfTitle {
                        sleep.set(Sleep::Off);
                        exit();
                    } else if has_next && autoplay && !*ctl.up_next_cancelled.peek() {
                        let played = viewing.finished_one();
                        if crate::viewing::should_ask(ask_after, played) {
                            still_watching.set(Some(played));
                        } else {
                            play_next();
                        }
                    } else {
                        exit();
                    }
                },
                onerror: move |_| {
                    // The TV can take the decoder before it says we're hidden;
                    // once we are, a lost video isn't a playback problem.
                    if *away.peek() { return; }
                    let msg = video.peek().as_ref().and_then(|v| v.error_message());
                    if msg.is_some() { failed(msg); }
                },
            }
            // Dark until the film really moves, then the picture fades in.
            div { class: "lm-player-opening", "data-on": if opening.read().covers() { "true" } else { "false" }, "aria-hidden": "true",
                "data-lit": if lights.is_some() && !opened_once() { "true" },
                "data-named": if lights.as_ref().is_some_and(|l| l.name.is_some()) && !opened_once() { "true" },
                ontransitionend: move |_| if !opening.peek().covers() { opened_once.set(true) },
                if !opened_once() {
                    if let Some(lit) = lights.clone() {
                        controls::LightsDown { lit }
                    } else if let Some(p) = p_ok.as_ref() {
                        controls::OpeningArt { item: p.item.clone() }
                    }
                }
            }
            // Music has no picture: show the cover, title and artist instead
            // of a black screen.
            if let Some(p) = p_ok.as_ref().filter(|p| p.item.kind == lumara_core::model::ItemKind::Track) {
                controls::NowPlaying { item: p.item.clone() }
            }
            SubtitleOverlay {
                cues,
                second: second_cues,
                // Styled and picture subtitles sit where their file says, so
                // "above the first" could land right on them.
                second_top: second_top || !drawn_as_text,
                position,
                delay: ctl.sub_delay,
                style: if over_hdr { hdr_style.clone() } else { sub_style.clone() },
                raised,
                bar_h: *ctl.bar_h.read(),
            }
            if ass.read().is_some() {
                styled::StyledOverlay {
                    track: ass,
                    video,
                    delay: ctl.sub_delay,
                    video_w: p_ok.as_ref().and_then(|p| p.source.video()).and_then(|s| s.width).map_or(0.0, f64::from),
                    video_h: p_ok.as_ref().and_then(|p| p.source.video()).and_then(|s| s.height).map_or(0.0, f64::from),
                    fill: ctl.fill,
                    raised,
                }
            }
            rating::Rating {
                item: p_ok.as_ref().filter(|p| !live::is_live(p)).map(|p| p.item.clone()),
                opened: !opening.read().covers(),
            }
            // The menus open in the same corner.
            if (viewing.stats)() && (ctl.menu)().is_none() && let Some(p) = p_ok.as_ref() {
                stats::StatsCorner { prepared: p.clone() }
            }
            if let Some(text) = (ctl.toast)() {
                div { class: "lm-player-toast", role: "status", "{text}" }
            }
            // Screen readers hear when playback pauses or carries on (the
            // picture alone says nothing to someone who can't see it).
            span { class: "lm-sr-only", role: "status", "aria-live": "polite",
                if *started.read() {
                    if paused() { "{t(\"player.state_paused\")}" } else { "{t(\"player.state_playing\")}" }
                }
            }

            match (&state, error()) {
                (None, _) => rsx! { controls::Preparing {} },
                (Some(Err(Failure::Refused(reasons))), _) => rsx! { controls::Refused { reasons: reasons.clone(), onback: move |_| exit() } },
                (Some(Err(Failure::Message(m))), _) => rsx! { controls::Problem { message: m.clone(), onback: move |_| exit() } },
                (Some(Ok(_)), _) if lost() => rsx! { controls::ServerLost { onback: move |_| exit() } },
                (Some(Ok(p)), Some(e)) => rsx! { controls::Unplayable { prepared: p.clone(), detail: e.clone(),
                    can_convert: ctl.can_convert(never_convert_video),
                    onconvert: move |_| ctl.convert(), onback: move |_| exit() } },
                (Some(Ok(_)), None) if slow().is_some() => rsx! {
                    if let Some(line) = slow() {
                        controls::TooSlow { line, never_convert: never_convert_video,
                            onlower: lower_quality,
                            onwait: move |_| { patience.write().keep_waiting(); slow.set(None); },
                            onback: move |_| exit() }
                    }
                },
                (Some(Ok(_)), None) if still_watching().is_some() => rsx! {
                    controls::StillWatching { played: still_watching().unwrap_or_default(), onstay: move |_| play_next(), onstop: move |_| exit() }
                },
                (Some(Ok(p)), None) => rsx! {
                    if paused_for_net() { controls::Status { text: t("player.connection_lost").to_string(), busy: false } }
                    else if *waiting.read() && (!*paused.read() || !*started.read()) { controls::Status { text: String::new(), busy: true } }
                    if *needs_gesture.read() { controls::Status { text: t("player.tap_to_play").to_string(), busy: false } }
                    controls::Chrome { prepared: p.clone(), steps, onback: move |_| exit() }
                    if (ctl.pause_idle)() && paused() {
                        controls::PauseScreen {
                            prepared: p.clone(),
                            remaining: (*duration.read() - *position.read()).max(0.0),
                        }
                    }
                    if let Some(seg) = segment {
                        controls::SkipButton { kind: seg.kind, onskip: move |_| ctl.seek_to(seg.end) }
                    }
                    if near_end && next_starts && !*ctl.up_next_cancelled.read() && let Some(next) = next.clone() {
                        controls::UpNext {
                            next,
                            remaining: (*duration.read() - *position.read()).max(0.0),
                            onplay: move |_| play_next(),
                            oncancel: move |_| ctl.up_next_cancelled.clone().set(true),
                        }
                    }
                },
            }
        }
        // Beside the player, so a button that ends it never reaches the film.
        // The element also says "paused" while it's still opening.
        if app.form() == crate::form::FormFactor::Tv {
            crate::screensaver::ScreenSaver { busy: !(started() && paused()) }
        }
    }
}

/// Human label for the ladder rung (for the info panel and debug overlay).
pub(crate) fn rung_key(r: Rung) -> &'static str {
    match r {
        Rung::DirectPlay => "player.method.DirectPlay",
        Rung::DirectStream => "player.method.DirectStream",
        Rung::AudioConversion => "player.method.AudioConversion",
        Rung::VideoConversion => "player.method.VideoConversion",
    }
}

/// Audio and subtitle choices for the menus.
/// Milliseconds from the page clock, for telling a tap from a hold.
fn js_now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

pub(crate) fn tracks_of(p: &Prepared, kind: StreamKind) -> Vec<lumara_core::playback::MediaStream> {
    p.source.streams_of(kind).cloned().collect()
}
