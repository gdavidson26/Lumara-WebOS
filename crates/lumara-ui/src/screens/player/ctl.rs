//! The player's shared state ([`Ctl`]) and the actions the controls and keys
//! run on it: play and pause, seeking, tracks, volume, the controls' hide timer
//! and the pause screen. Split out of `mod.rs`, which keeps the screen itself.

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use lumara_platform::player::Video;
use lumara_playback::{AudioSwitch, DeviceCapabilities, Rung, audio_switch};

use super::jump::{Run, SETTLE_MS};
use super::lanes::Lanes;
use super::session::{self, Extras, Failure, Prepared, Tracks};
use crate::focus::FocusManager;
use crate::i18n::t;
use crate::viewing::{Sleep, Viewing};

/// How long the player sits paused and untouched before the pause screen
/// replaces the controls.
const PAUSE_SCREEN_AFTER: Duration = Duration::from_secs(6);

/// The Play button and the row it's in.
const PLAY: &str = "player-play";
const BUTTONS: &str = "player-buttons";

/// Which side panel is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    Audio,
    Subtitles,
    /// A second set of subtitles next to the first.
    Second,
    /// Looking for subtitles the file doesn't have.
    FindSubtitles,
    Chapters,
    Channels,
    Info,
    Sleep,
}

/// One volume step (keyboard shortcut, arrow keys on the slider).
pub(crate) const VOLUME_STEP: f64 = 0.05;

/// Where the volume starts: the saved `playback.volume` (desktop), else full.
pub(super) fn start_volume(app: &crate::state::AppState) -> f64 {
    app.resolve("playback.volume")
        .and_then(|r| r.value.as_int())
        .map_or(1.0, |p| (p as f64 / 100.0).clamp(0.0, 1.0))
}

/// The setting value for a volume: a percentage on the setting's 5% grid.
pub(super) fn volume_setting(v: f64) -> i64 {
    ((v.clamp(0.0, 1.0) * 20.0).round() as i64) * 5
}

/// "Volume 40%", for the toast and the slider's spoken label.
pub(crate) fn volume_label(v: f64) -> String {
    t("player.volume_level").replace("{n}", &format!("{:.0}", v.clamp(0.0, 1.0) * 100.0))
}

/// Shared player state, passed to the controls through context.
#[derive(Clone, Copy)]
pub(crate) struct Ctl {
    pub video: Signal<Option<Video>>,
    pub prepared: Signal<Option<Result<Prepared, Failure>>>,
    /// Skippable parts, seek previews and what's next. Arrive after the film
    /// has started opening.
    pub extras: Signal<Extras>,
    pub position: Signal<f64>,
    pub duration: Signal<f64>,
    pub buffered: Signal<f64>,
    pub paused: Signal<bool>,
    pub waiting: Signal<bool>,
    /// How far the film being opened has come; covers the picture until it
    /// really moves.
    pub opening: Signal<super::opening::Opening>,
    pub visible: Signal<bool>,
    /// When the controls last went away by themselves (`now_ms`).
    pub hid_at: Signal<f64>,
    /// When they last came up (`now_ms`).
    pub shown_at: Signal<f64>,
    /// Tells slips between the bar and the buttons from presses that are meant.
    pub lanes: Signal<Lanes>,
    pub activity: Signal<u64>,
    pub menu: Signal<Option<Menu>>,
    pub tracks: Signal<Tracks>,
    /// Subtitle being shown right now (None = off). Kept apart from
    /// `prepared` so switching between drawn subtitles never reloads video.
    pub subtitle: Signal<Option<u32>>,
    /// Audio track being played. Lives outside `prepared` because some TVs
    /// switch inside the file, without a new stream.
    pub audio: Signal<Option<u32>>,
    pub resume_at: Signal<f64>,
    pub preview: Signal<Option<f64>>,
    pub up_next_cancelled: Signal<bool>,
    pub needs_gesture: Signal<bool>,
    pub started: Signal<bool>,
    pub error: Signal<Option<String>>,
    /// The picture fills the screen (trimming its edges) instead of fitting.
    pub fill: Signal<bool>,
    /// Height of the control bar in CSS pixels, so the skip and up-next
    /// cards sit above it instead of behind it.
    pub bar_h: Signal<f64>,
    /// Paused and untouched long enough to show the pause screen.
    pub pause_idle: Signal<bool>,
    /// The pause screen setting.
    pub pause_screen: bool,
    /// The chosen subtitles are still on their way. The server may have to
    /// read a large file from start to end to get them out.
    pub subs_loading: Signal<bool>,
    /// The same for the second language.
    pub second_loading: Signal<bool>,
    /// A short message in the middle of the screen ("Muted", "1.5×").
    pub toast: Signal<Option<String>>,
    /// Volume, 0 to 1. Lumara is the only thing that changes the element's
    /// volume (its full-screen view is a div, so the browser draws no volume
    /// control of its own), so there's no `volumechange` listener: Chrome
    /// fires that event synchronously inside our own handler, re-entering
    /// Dioxus mid-event.
    pub volume: Signal<f64>,
    /// Muted.
    pub muted: Signal<bool>,
    /// Shows subtitles this much later (seconds; negative = earlier), for a
    /// file whose subtitles don't match its sound. Starts at 0 for every title:
    /// the next one is off by something else.
    pub sub_delay: Signal<f64>,
    /// The second set of subtitles, once picked by hand; `Some(None)` = off.
    /// Until then [`Ctl::second_now`] goes by the settings.
    pub second_pick: Signal<Option<Option<u32>>>,
    /// The language to look for a second set in, from the settings.
    pub second_language: CopyValue<Option<String>>,
    /// The subtitles being downloaded ([`super::find_subs`]).
    pub fetching: Signal<Option<lumara_core::subtitles::RemoteSubtitle>>,
    /// Where presses that haven't jumped yet will land ([`super::jump`]).
    pub pending: Signal<Option<f64>>,
    /// The presses of the jump going on.
    pub run: CopyValue<Run>,
    /// Controls hide after this long without input while playing.
    pub hide_after: Duration,
    /// What this device plays, with the viewer's own corrections.
    pub caps: CopyValue<Rc<DeviceCapabilities>>,
    /// What outlasts this title: sleep timer and languages picked by hand.
    pub viewing: Viewing,
}

/// One press on the subtitle timing buttons, in seconds, and the most either
/// way.
const SUB_DELAY_STEP: f64 = 0.25;
const SUB_DELAY_MOST: f64 = 60.0;

/// The subtitle timing after one press.
pub(super) fn step_sub_delay(now: f64, later: bool) -> f64 {
    let step = if later {
        SUB_DELAY_STEP
    } else {
        -SUB_DELAY_STEP
    };
    (now + step).clamp(-SUB_DELAY_MOST, SUB_DELAY_MOST)
}

impl Ctl {
    /// Switches between fitting the picture and filling the screen, and
    /// remembers the choice for next time.
    pub fn toggle_fill(mut self, app: &mut crate::state::AppState) -> bool {
        let fill = !*self.fill.peek();
        self.fill.set(fill);
        app.set(
            "playback.picture_fit",
            lumara_core::settings::SettingValue::Choice(if fill { "fill" } else { "fit" }.into()),
        );
        fill
    }

    /// Sets the volume (0 to 1). Raising it above zero also unmutes, as in
    /// every other player: dragging the slider up while muted should be heard.
    pub fn set_volume(mut self, v: f64) {
        let v = v.clamp(0.0, 1.0);
        if let Some(video) = self.video.peek().as_ref() {
            video.set_volume(v);
            if v > 0.0 && video.muted() {
                video.set_muted(false);
            }
        }
        self.volume.set(v);
        if v > 0.0 {
            self.muted.set(false);
        }
    }

    /// Mutes or unmutes; returns whether it's muted now.
    pub fn toggle_mute(mut self) -> bool {
        let now = !*self.muted.peek();
        if let Some(video) = self.video.peek().as_ref() {
            video.set_muted(now);
        }
        self.muted.set(now);
        now
    }

    /// Keeps the current volume as where the next video starts
    /// (`playback.volume`, in steps of 5%). Called when a change ends, not
    /// on every slider move, so storage isn't written dozens of times.
    pub fn save_volume(self, app: &mut crate::state::AppState) {
        let v = *self.volume.peek();
        app.set(
            "playback.volume",
            lumara_core::settings::SettingValue::Int(volume_setting(v)),
        );
    }

    /// Shows `text` as a toast for a moment.
    pub fn flash(self, text: String) {
        self.flash_for(text, Duration::from_millis(1200));
    }

    /// Shows `text` as a toast for `time`: a sentence needs longer than "Muted".
    pub fn flash_for(mut self, text: String, time: Duration) {
        self.toast.set(Some(text.clone()));
        spawn(async move {
            crate::time::sleep(time).await;
            if self.toast.peek().as_deref() == Some(text.as_str()) {
                self.toast.set(None);
            }
        });
    }

    /// Sets the sleep timer and says what it will do.
    pub fn set_sleep(self, to: Sleep) {
        let mut sleep = self.viewing.sleep;
        sleep.set(to);
        self.flash(match to {
            Sleep::Off => t("player.sleep.cleared").to_string(),
            Sleep::At { minutes, .. } => t("player.sleep.set").replace("{n}", &minutes.to_string()),
            Sleep::EndOfTitle => t("player.sleep.set_end").to_string(),
        });
    }

    /// Play or Pause from the bare picture. The controls come up with Play
    /// selected, so the next OK undoes it, whichever button was used last;
    /// that one is still remembered ([`Self::back_to_buttons`]).
    pub fn toggle_bare(self, focus: &FocusManager) {
        self.toggle_play();
        self.poke();
        if focus.current().as_deref() == Some(PLAY) {
            return;
        }
        let last = focus.remembered(BUTTONS);
        focus.focus(PLAY);
        let focus = focus.clone();
        spawn(async move {
            crate::time::sleep(Duration::from_millis(32)).await;
            // Unless the viewer has gone on from there already.
            if focus.current().as_deref() == Some(PLAY)
                && let Some(last) = last
            {
                focus.remember(BUTTONS, &last);
            }
        });
    }

    /// The controls come up for an arrow, on the button that was used last.
    pub fn back_to_buttons(self, focus: &FocusManager) {
        self.poke();
        let last = focus.remembered(BUTTONS);
        if !last.is_some_and(|id| focus.focus(&id)) {
            focus.focus(PLAY);
        }
    }

    /// Shows the controls and restarts the hide timer.
    pub fn poke(mut self) {
        if !*self.visible.peek() {
            self.shown_at.set(crate::time::now_ms());
        }
        self.visible.set(true);
        if *self.pause_idle.peek() {
            self.pause_idle.set(false);
        }
        let mine = *self.activity.peek() + 1;
        self.activity.set(mine);
        spawn(async move {
            crate::time::sleep(self.hide_after).await;
            if *self.activity.peek() == mine && !*self.paused.peek() && self.menu.peek().is_none() {
                self.visible.set(false);
                self.hid_at.set(crate::time::now_ms());
            }
        });
        // Paused and left alone: the pause screen takes over from the controls.
        if self.pause_screen {
            spawn(async move {
                crate::time::sleep(PAUSE_SCREEN_AFTER).await;
                if *self.activity.peek() == mine
                    && *self.paused.peek()
                    && self.menu.peek().is_none()
                    && *self.started.peek()
                {
                    self.pause_idle.set(true);
                    self.visible.set(false);
                }
            });
        }
    }

    pub fn toggle_play(mut self) {
        let Some(v) = self.video.peek().clone() else {
            return;
        };
        if v.paused() {
            self.needs_gesture.set(false);
            spawn(async move {
                let _ = v.play().await;
            });
        } else {
            v.pause();
        }
    }

    pub fn seek_to(mut self, seconds: f64) {
        let Some(v) = self.video.peek().clone() else {
            return;
        };
        let end = v.duration().unwrap_or(f64::MAX);
        let target = seconds.clamp(0.0, (end - 0.5).max(0.0));
        self.pending.set(None);
        v.seek(target);
        self.position.set(target);
    }

    /// One press of a jump button or arrow: goes there at once, or together
    /// with the presses around it (see [`super::jump`]).
    pub fn jump(mut self, delta: f64) {
        let live = matches!(self.prepared.peek().as_ref(), Some(Ok(p)) if super::live::is_live(p));
        let Some(v) = self.video.peek().clone().filter(|_| !live) else {
            return;
        };
        let (together, steps) = self.run.write().press(crate::time::now_ms());
        let waiting = *self.pending.peek();
        let from = waiting.unwrap_or_else(|| v.position());
        let end = v.duration().unwrap_or(f64::MAX);
        let target = (from + delta * steps).clamp(0.0, (end - 0.5).max(0.0));
        self.show_preview(target);
        if !together {
            self.seek_to(target);
            return;
        }
        self.pending.set(Some(target));
        self.position.set(target);
        let mine = self.run.peek().presses;
        spawn(async move {
            crate::time::sleep(Duration::from_millis(SETTLE_MS)).await;
            let waiting = *self.pending.peek();
            if self.run.peek().presses == mine
                && let Some(to) = waiting
            {
                self.seek_to(to);
            }
        });
    }

    /// Whether the arrow press being handled was meant rather than a slip (see
    /// [`super::lanes`]). `along`: Left or Right.
    pub fn meant(mut self, along: bool) -> bool {
        let at = crate::time::pressed_at();
        self.lanes.write().press(along, at)
    }

    /// Shows the preview picture over the bar at `t` for a moment.
    pub fn show_preview(mut self, t: f64) {
        self.preview.set(Some(t));
        spawn(async move {
            crate::time::sleep(Duration::from_millis(1200)).await;
            if *self.preview.peek() == Some(t) {
                self.preview.set(None);
            }
        });
    }

    /// The second set of subtitles to show: what was picked by hand, else the
    /// first text track in the language from the settings. None while the
    /// first set is off, or when both would be the same track.
    pub fn second_now(&self) -> Option<u32> {
        let first = (self.subtitle)()?;
        let prepared = self.prepared.read();
        let Some(Ok(p)) = prepared.as_ref() else {
            return None;
        };
        match (self.second_pick)() {
            Some(picked) => picked.filter(|i| *i != first),
            None => {
                let language = self.second_language.read();
                let language = language.as_deref()?;
                lumara_playback::choice::second_subtitle(&p.source, language, Some(first))
            }
        }
    }

    /// Picks an audio track: inside the file where the TV can do that,
    /// otherwise with a new stream from the server, resumed at the current
    /// position.
    pub fn set_audio(mut self, index: u32) {
        if *self.audio.peek() == Some(index) {
            return;
        }
        if let Some(Ok(p)) = self.prepared.peek().as_ref()
            && let Some(stream) = p.source.stream(index)
        {
            self.viewing.picked_audio(&p.item, stream);
        }
        if *self.started.peek() && self.switch_in_file(index) {
            self.audio.set(Some(index));
            return;
        }
        let pos = self
            .video
            .peek()
            .as_ref()
            .map(|v| v.position())
            .unwrap_or(0.0);
        self.resume_at.set(pos);
        let mut tr = *self.tracks.peek();
        tr.audio = Some(index);
        tr.subtitle = Some(self.current_subtitle());
        self.tracks.set(tr);
    }

    /// Picks a subtitle track. Text and PGS are drawn on the device without
    /// touching the video; anything else needs the server to burn it in.
    pub fn set_subtitle(mut self, index: Option<u32>) {
        if let Some(Ok(p)) = self.prepared.peek().as_ref() {
            let stream = index.and_then(|i| p.source.stream(i));
            self.viewing.picked_subtitle(&p.item, stream);
        }
        let burn = match (index, self.prepared.peek().as_ref()) {
            (Some(i), Some(Ok(p))) => p.source.stream(i).is_some_and(session::needs_burn_in),
            _ => false,
        };
        let was_burned = self.burned_in();
        let mut tr = *self.tracks.peek();
        tr.subtitle = Some(index);
        if burn || was_burned {
            let pos = self
                .video
                .peek()
                .as_ref()
                .map(|v| v.position())
                .unwrap_or(0.0);
            self.resume_at.set(pos);
            tr.audio = self.audio.peek().or(tr.audio);
            self.tracks.set(tr);
        } else {
            // No reload: just change what's drawn on top. The track choice is
            // remembered for the next reload (audio change) via `subtitle`.
            self.subtitle.set(index);
        }
    }

    /// Shows a subtitle track the server has just added (`new`), or whose file
    /// it has just replaced, from where the film is. That takes asking the
    /// server again: the film was opened before that.
    pub fn show_fetched_subtitle(mut self, index: u32, new: bool) {
        let pos = self
            .video
            .peek()
            .as_ref()
            .map(|v| v.position())
            .unwrap_or(0.0);
        self.resume_at.set(pos);
        // The server numbers a new one among the others, so the ones after it move up.
        let moved = |i: u32| if new && i >= index { i + 1 } else { i };
        let second = *self.second_pick.peek();
        self.second_pick.set(second.map(|picked| picked.map(moved)));
        let mut tr = *self.tracks.peek();
        tr.subtitle = Some(Some(index));
        tr.audio = self.audio.peek().or(tr.audio).map(moved);
        self.tracks.set(tr);
    }

    /// Makes the original file play track `index`. False when that takes a
    /// stream from the server, which carries only the track asked for.
    pub fn switch_in_file(&self, index: u32) -> bool {
        let (Some(Ok(p)), Some(v)) = (self.prepared.peek().clone(), self.video.peek().clone())
        else {
            return false;
        };
        if p.plan.rung != Rung::DirectPlay {
            return false;
        }
        let caps = self.caps.read();
        match audio_switch(&p.source, &caps, Some(index), &v.audio_tracks()) {
            AudioSwitch::Playing => true,
            AudioSwitch::To(at) => v.select_audio(at),
            AudioSwitch::NeedsStream => false,
        }
    }

    /// Direct play failed on this device (error or no progress): ask the
    /// server for a stream instead, resuming at the same spot. Happens at most
    /// once per item; returns false if it already did, or if this wasn't
    /// direct play, so the caller shows the error instead.
    pub fn fall_back_to_stream(mut self) -> bool {
        let direct =
            matches!(self.prepared.peek().as_ref(), Some(Ok(p)) if p.plan.rung == Rung::DirectPlay);
        if !direct || self.tracks.peek().skip_direct_play {
            return false;
        }
        let pos = self
            .video
            .peek()
            .as_ref()
            .map(|v| v.position())
            .unwrap_or(0.0);
        let at = pos.max(*self.resume_at.peek());
        self.resume_at.set(at);
        let subtitle = self.current_subtitle();
        let mut tracks = self.tracks.write();
        tracks.skip_direct_play = true;
        // Tracks switched to inside the file aren't in `tracks` yet.
        tracks.audio = self.audio.peek().or(tracks.audio);
        tracks.subtitle = Some(subtitle);
        true
    }

    /// Whether "Try a converted stream" could help after a playback error:
    /// what failed wasn't already a video conversion, and the viewer allows
    /// converting video.
    pub fn can_convert(&self, never_convert_video: bool) -> bool {
        !never_convert_video
            && !self.tracks.peek().convert
            && matches!(self.prepared.peek().as_ref(), Some(Ok(p)) if p.plan.rung != Rung::VideoConversion)
    }

    /// Asks the server again, for a stream it converts (no original file, no
    /// remux), from where playback stopped. Changing the tracks reruns the
    /// player's preparation.
    pub fn convert(mut self) {
        let pos = self
            .video
            .peek()
            .as_ref()
            .map(|v| v.position())
            .unwrap_or(0.0);
        let at = pos.max(*self.resume_at.peek());
        self.resume_at.set(at);
        self.error.set(None);
        let subtitle = self.current_subtitle();
        let mut tracks = self.tracks.write();
        tracks.skip_direct_play = true;
        tracks.convert = true;
        tracks.subtitle = Some(subtitle);
        tracks.audio = self.audio.peek().or(tracks.audio);
    }

    /// Asks the server again, for a stream of at most `limit` bits per second,
    /// from `resume_at`.
    pub fn lower_quality(mut self, limit: u64) {
        let subtitle = self.current_subtitle();
        let mut tracks = self.tracks.write();
        tracks.limit = Some(limit);
        tracks.subtitle = Some(subtitle);
        tracks.audio = self.audio.peek().or(tracks.audio);
    }

    fn current_subtitle(&self) -> Option<u32> {
        *self.subtitle.peek()
    }

    fn burned_in(&self) -> bool {
        self.prepared
            .peek()
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .and_then(|p| {
                p.subtitle
                    .and_then(|i| p.source.stream(i))
                    .map(session::needs_burn_in)
            })
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::{step_sub_delay, volume_setting};

    #[test]
    fn subtitles_move_a_quarter_second_at_a_time() {
        assert_eq!(step_sub_delay(0.0, true), 0.25);
        assert_eq!(step_sub_delay(0.25, false), 0.0);
        assert_eq!(step_sub_delay(-60.0, false), -60.0);
    }

    #[test]
    fn volume_is_saved_on_the_five_percent_grid() {
        assert_eq!(volume_setting(1.0), 100);
        assert_eq!(volume_setting(0.0), 0);
        assert_eq!(volume_setting(0.42), 40);
        assert_eq!(volume_setting(0.43), 45);
        assert_eq!(volume_setting(1.7), 100);
        assert_eq!(volume_setting(-0.2), 0);
    }
}
