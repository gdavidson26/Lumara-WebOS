//! Music that keeps playing while you browse.
//!
//! Films and episodes play in the full-screen player route, which owns its
//! own `<video>` element and goes away when you leave it. Songs are
//! different: you start an album and keep browsing. So music plays through
//! one hidden media element rendered by the app root ([`MusicElement`]),
//! outside the router, which survives every screen change. Its state lives
//! in the [`MusicPlayer`] context; the mini player bar (see [`mini`]) and
//! the Now playing screen read and drive it.
//!
//! Playback reuses the video player's preparation (`session::prepare`:
//! device profile, direct play first, MP3 conversion when needed) and sends
//! the same Started / Progress / Stopped reports, so Jellyfin's play counts,
//! "recently played" and the admin's session list stay right.
//!
//! The element is a `<video>` with no picture rather than an `<audio>`: the
//! platform player wrapper (`lumara_platform::player::Video`) and its
//! hls.js bridge already handle every source type for it.

pub mod mini;

use std::time::Duration;

use dioxus::prelude::*;
use lumara_core::model::MediaItem;
use lumara_core::playback::{ProgressEvent, ProgressReport, seconds_to_ticks};
use lumara_platform::player::{Video, VideoSource};
use lumara_playback::StreamTarget;

use crate::screens::player::session::{self, Failure, Prepared, Tracks};
use crate::session::{Connection, Server};
use crate::state::AppState;

/// Seconds between progress reports while a song plays (Jellyfin's own
/// clients report about every 10 seconds).
const REPORT_EVERY: f64 = 10.0;

/// "Previous" within this many seconds of a song's start goes to the song
/// before; later, it restarts the current one (how every music app works).
const RESTART_AFTER: f64 = 3.0;

/// The app-wide music player (a context; see [`use_music`]).
#[derive(Clone, Copy, PartialEq)]
pub struct MusicPlayer {
    /// Songs in play order.
    pub queue: Signal<Vec<MediaItem>>,
    /// The playing (or loading) song's place in `queue`.
    pub index: Signal<usize>,
    /// The playing song, once its stream is prepared.
    pub current: Signal<Option<Prepared>>,
    /// Paused (or not started).
    pub paused: Signal<bool>,
    /// Position in seconds.
    pub position: Signal<f64>,
    /// Length in seconds (0 until known).
    pub duration: Signal<f64>,
    /// Preparing or buffering the next song.
    pub loading: Signal<bool>,
    /// Why the last song couldn't play.
    pub error: Signal<Option<String>>,
    element: Signal<Option<Video>>,
    /// A Started report went out for `current` (so a Stopped one is due).
    started: Signal<bool>,
    /// Position of the last Progress report.
    last_report: Signal<f64>,
    /// Bumped on every new song, so a slow load for an old one is dropped.
    generation: Signal<u32>,
    /// The current song failed to direct play and is being retried as a
    /// converted stream (only once per song).
    retried: Signal<bool>,
}

impl MusicPlayer {
    /// Creates the idle player. Called once by the root component.
    pub fn init() -> Self {
        Self {
            queue: Signal::new(Vec::new()),
            index: Signal::new(0),
            current: Signal::new(None),
            paused: Signal::new(true),
            position: Signal::new(0.0),
            duration: Signal::new(0.0),
            loading: Signal::new(false),
            error: Signal::new(None),
            element: Signal::new(None),
            started: Signal::new(false),
            last_report: Signal::new(0.0),
            generation: Signal::new(0),
            retried: Signal::new(false),
        }
    }

    /// Something is playing, paused or loading (the mini player shows).
    pub fn active(&self) -> bool {
        self.current.read().is_some() || *self.loading.read()
    }

    /// The song at the queue position, even before its stream is ready.
    pub fn song(&self) -> Option<MediaItem> {
        self.queue.read().get(*self.index.read()).cloned()
    }

    /// Replaces the queue with `songs` and plays from `index`.
    pub fn play(mut self, songs: Vec<MediaItem>, index: usize) {
        if songs.is_empty() {
            return;
        }
        let index = index.min(songs.len() - 1);
        self.queue.set(songs);
        self.index.set(index);
        self.load();
    }

    /// Jumps to another song in the queue.
    pub fn jump(mut self, index: usize) {
        if index < self.queue.peek().len() {
            self.index.set(index);
            self.load();
        }
    }

    /// Play/pause.
    pub fn toggle(self) {
        let Some(v) = self.element.peek().clone() else {
            return;
        };
        if v.paused() {
            dioxus::core::spawn_forever(async move {
                let _ = v.play().await;
            });
        } else {
            v.pause();
        }
    }

    /// Goes on, if it's paused.
    pub fn resume(self) {
        if self.element.peek().as_ref().is_some_and(|v| v.paused()) {
            self.toggle();
        }
    }

    /// Pauses, e.g. when a film starts in the full-screen player.
    pub fn pause(self) {
        if let Some(v) = self.element.peek().clone()
            && !v.paused()
        {
            v.pause();
        }
    }

    /// The next song, if there is one.
    pub fn next(self) {
        let next = *self.index.peek() + 1;
        if next < self.queue.peek().len() {
            self.jump(next);
        }
    }

    /// The song before, or back to the start of this one.
    pub fn previous(self) {
        let i = *self.index.peek();
        if *self.position.peek() > RESTART_AFTER || i == 0 {
            self.seek(0.0);
        } else {
            self.jump(i - 1);
        }
    }

    /// Moves to `seconds` in the current song.
    pub fn seek(mut self, seconds: f64) {
        let Some(v) = self.element.peek().clone() else {
            return;
        };
        let end = v.duration().unwrap_or(f64::MAX);
        let t = seconds.clamp(0.0, (end - 0.5).max(0.0));
        v.seek(t);
        self.position.set(t);
    }

    /// Stops and clears everything (the mini player's close button).
    pub fn stop(mut self) {
        self.report(ProgressEvent::Stopped);
        self.started.set(false);
        *self.generation.write() += 1;
        if let Some(v) = self.element.peek().clone() {
            v.unload();
        }
        self.current.set(None);
        self.queue.set(Vec::new());
        self.index.set(0);
        self.loading.set(false);
        self.paused.set(true);
        self.position.set(0.0);
        self.duration.set(0.0);
    }

    /// Prepares and starts the song at `index`, closing the previous one's
    /// playback on the server first.
    fn load(mut self) {
        let (Some(conn), Some(app)) = (
            try_consume_context::<Connection>(),
            try_consume_context::<AppState>(),
        ) else {
            return;
        };
        self.report(ProgressEvent::Stopped);
        self.started.set(false);
        self.retried.set(false);
        *self.generation.write() += 1;
        self.start(conn, app, Tracks::default());
    }

    /// The work behind [`Self::load`]; `tracks` asks for a converted stream
    /// on the retry after a direct-play failure.
    fn start(mut self, conn: Connection, app: AppState, tracks: Tracks) {
        let generation = *self.generation.peek();
        let Some(song) = self.queue.peek().get(*self.index.peek()).cloned() else {
            return;
        };
        self.loading.set(true);
        self.error.set(None);
        self.position.set(0.0);
        self.duration.set(0.0);
        let prefs = session::prefs(&app);
        dioxus::core::spawn_forever(async move {
            let Some(server) = conn.server() else { return };
            let result = session::prepare(
                server.as_ref(),
                &song.id,
                0.0,
                tracks,
                &prefs,
                &session::capabilities(),
                |_| lumara_playback::Languages::default(),
                None,
            )
            .await;
            if *self.generation.peek() != generation {
                return;
            }
            let prepared = match result {
                Ok(p) => p,
                Err(Failure::Message(m)) => return self.fail(m),
                Err(Failure::Refused(_)) => {
                    return self.fail(crate::i18n::t("player.error").to_string());
                }
            };
            // Wait briefly for the element on a cold start (the root renders
            // it, but a song can be started in the same frame).
            let mut element = self.element.peek().clone();
            for _ in 0..20 {
                if element.is_some() {
                    break;
                }
                crate::time::sleep(Duration::from_millis(25)).await;
                element = self.element.peek().clone();
            }
            let Some(v) = element else {
                return self.fail(crate::i18n::t("player.error").to_string());
            };
            let src = VideoSource {
                url: prepared.url.clone(),
                hls: matches!(prepared.plan.target, StreamTarget::Hls(_)),
                device_hls: crate::screens::player::session::capabilities().device_hls,
                opens_at_place: false,
                start_seconds: 0.0,
            };
            self.current.set(Some(prepared));
            if let Err(e) = v.load(&src, &crate::screens::player::libraries()).await {
                if *self.generation.peek() == generation {
                    self.retry_or_fail(conn, app, e);
                }
                return;
            }
            if *self.generation.peek() != generation {
                return;
            }
            let _ = v.play().await;
            self.loading.set(false);
            self.started.set(true);
            self.last_report.set(0.0);
            self.report_to(server, ProgressEvent::Started);
        });
    }

    /// A direct play the browser couldn't open is tried once more as a
    /// converted stream, like the video player does.
    fn retry_or_fail(mut self, conn: Connection, app: AppState, message: String) {
        if *self.retried.peek() {
            return self.fail(message);
        }
        self.retried.set(true);
        self.start(
            conn,
            app,
            Tracks {
                skip_direct_play: true,
                ..Tracks::default()
            },
        );
    }

    fn fail(mut self, message: String) {
        self.loading.set(false);
        self.paused.set(true);
        self.error.set(Some(message));
    }

    /// Sends a playback report for the current song (in the background),
    /// to the server of the account in use.
    fn report(&self, event: ProgressEvent) {
        if let Some(server) = try_consume_context::<Connection>().and_then(|c| c.server()) {
            self.report_to(server, event);
        }
    }

    /// [`Self::report`] with the server already in hand (from inside a
    /// background task, where the app's contexts aren't reachable).
    fn report_to(&self, server: Server, event: ProgressEvent) {
        if !*self.started.peek() {
            return;
        }
        let Some(p) = self.current.peek().clone() else {
            return;
        };
        let v = self.element.peek().clone();
        let r = ProgressReport {
            event,
            item_id: p.item.id.clone(),
            media_source_id: p.source.id.clone(),
            play_session_id: p.play_session_id.clone(),
            position_ticks: seconds_to_ticks(*self.position.peek()),
            paused: v.as_ref().map(|v| v.paused()).unwrap_or(true),
            muted: v.as_ref().map(|v| v.muted()).unwrap_or(false),
            volume: v
                .as_ref()
                .map(|v| (v.volume() * 100.0).round() as u32)
                .unwrap_or(100),
            audio_index: p.audio,
            subtitle_index: None,
            method: p.plan.rung.method(),
            live_stream_id: None,
        };
        dioxus::core::spawn_forever(async move {
            let _ = server.report_playback(&r).await;
        });
    }

    fn on_time(mut self) {
        let Some(v) = self.element.peek().clone() else {
            return;
        };
        let t = v.position();
        self.position.set(t);
        if let Some(d) = v.duration().filter(|d| d.is_finite()) {
            self.duration.set(d);
        }
        if (t - *self.last_report.peek()).abs() >= REPORT_EVERY {
            self.last_report.set(t);
            self.report(ProgressEvent::Progress);
        }
    }

    /// End of a song: the next one, or stop at the end of the queue.
    fn on_ended(self) {
        let next = *self.index.peek() + 1;
        if next < self.queue.peek().len() {
            self.jump(next);
        } else {
            self.stop();
        }
    }
}

/// The app's music player.
pub fn use_music() -> MusicPlayer {
    use_context::<MusicPlayer>()
}

/// The hidden media element music plays through. Rendered once by the app
/// root, outside the router, so it outlives every screen.
#[component]
pub fn MusicElement() -> Element {
    let mut music = use_music();
    rsx! {
        video {
            class: "lm-music-element",
            "aria-hidden": "true",
            "playsinline": "true",
            onmounted: move |evt: MountedEvent| {
                #[cfg(target_arch = "wasm32")]
                if let Some(el) = evt.data().downcast::<web_sys::Element>().cloned() {
                    music.element.set(Video::from_element(el));
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = evt;
            },
            ontimeupdate: move |_| music.on_time(),
            ondurationchange: move |_| music.on_time(),
            onplay: move |_| { music.paused.set(false); music.report(ProgressEvent::Progress); },
            onpause: move |_| { music.paused.set(true); music.report(ProgressEvent::Progress); },
            onseeked: move |_| music.report(ProgressEvent::Progress),
            onended: move |_| music.on_ended(),
            onerror: move |_| {
                // Errors after a song started (a dropped connection) end up
                // here; load-time errors are handled in `start`.
                if *music.started.peek() && let Some(v) = music.element.peek().clone() {
                    music.fail(v.error_message().unwrap_or_else(|| crate::i18n::t("player.error").to_string()));
                }
            },
        }
    }
}
