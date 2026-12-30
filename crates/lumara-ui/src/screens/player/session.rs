//! Playback preparation and the small pure rules the player follows.
//!
//! [`prepare`] does everything between "Play" and the first frame: fetch the
//! item, ask the server how to play it with our device profile, run the
//! direct-play ladder, and collect skip segments, trickplay and the next
//! episode. The rest are pure helpers (settings → preferences, segment
//! lookup, time formatting) so they can be unit-tested without a browser.

use std::cell::OnceCell;

use lumara_core::model::{ItemKind, MediaItem};
use lumara_core::playback::{
    MediaSegment, MediaSource, PlaybackRequest, SegmentKind, StreamKind, TrickplayInfo,
    seconds_to_ticks,
};
use lumara_core::server::MediaServer;
use lumara_playback::{
    DeviceCapabilities, Languages, Overrides, Plan, PlanError, PlaybackPrefs, StreamTarget,
    SubtitleRenderers, build_profile, choice, decide, direct_play_holds,
};

use crate::state::AppState;

thread_local! {
    /// The device probe runs once per session; answers don't change while
    /// the app is open.
    static CAPS: OnceCell<DeviceCapabilities> = const { OnceCell::new() };
}

/// What this device can decode (probed on first use).
pub fn capabilities() -> DeviceCapabilities {
    CAPS.with(|c| {
        c.get_or_init(|| DeviceCapabilities::from_probe(&lumara_platform::media::probe()))
            .clone()
    })
}

/// The same with what the viewer set for this TV (Settings > This TV).
pub fn capabilities_for(app: &AppState) -> DeviceCapabilities {
    let mut caps = capabilities();
    let set = Overrides {
        dts: match app.choice("tv.dts", "auto").as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        },
        device_hls: match app.choice("tv.converted_player", "auto").as_str() {
            "tv" => Some(true),
            "page" => Some(false),
            _ => None,
        },
    };
    set.apply(&mut caps);
    caps
}

/// Subtitle formats Lumara can show itself on this platform. PGS uses
/// libpgs. ASS and SSA are listed so the server never burns them into the
/// picture (that would convert the video); Lumara draws them with their own
/// styling (`styled.rs`), or as plain text when styled subtitles are off.
pub const RENDERERS: SubtitleRenderers = SubtitleRenderers {
    ass: true,
    pgs: true,
};

/// Rewrites a text subtitle address to ask for WebVTT (`Stream.ass` →
/// `Stream.vtt`); Jellyfin's subtitle endpoint converts on the fly.
pub fn as_vtt(relative: &str) -> String {
    with_format(relative, "vtt")
}

/// Rewrites a text subtitle address to ask for another format by its file
/// extension (`Stream.srt` → `Stream.ass`).
pub fn with_format(relative: &str, ext: &str) -> String {
    let (path, query) = match relative.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (relative, None),
    };
    let path = match path.rfind('.') {
        Some(dot) if !path[dot..].contains('/') => format!("{}.{ext}", &path[..dot]),
        _ => path.to_string(),
    };
    match query {
        Some(q) => format!("{path}?{q}"),
        None => path,
    }
}

/// Reads the viewer's playback settings.
pub fn prefs(app: &AppState) -> PlaybackPrefs {
    let max_bitrate = match app.choice("playback.max_bitrate", "auto").as_str() {
        "auto" => None,
        mbps => mbps.parse::<u64>().ok().map(|m| m * 1_000_000),
    };
    let max_audio_channels = app
        .choice("playback.audio_channels", "auto")
        .parse::<u32>()
        .ok();
    PlaybackPrefs {
        max_bitrate,
        never_transcode_video: app.flag("playback.never_transcode_video", false),
        max_audio_channels,
        server_tone_mapping: app.choice("playback.hdr_on_sdr", "device") == "server",
        ts_segments: match app.choice("tv.converted_format", "auto").as_str() {
            "ts" => Some(true),
            "mp4" => Some(false),
            _ => None,
        },
    }
}

/// How far one press jumps, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Steps {
    /// Left.
    pub back: f64,
    /// Right.
    pub forward: f64,
}

/// The viewer's jumps: back is the same as forward unless set apart.
pub fn seek_steps(app: &AppState) -> Steps {
    let seconds = |id: &str, default: &str| app.choice(id, default).parse::<f64>().ok();
    let forward = seconds("playback.seek_step", "10").unwrap_or(10.0);
    Steps {
        back: seconds("playback.seek_back", "same").unwrap_or(forward),
        forward,
    }
}

/// What Left and Right do while the controls are hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sideways {
    /// Jump through the film.
    Jump,
    /// Bring the controls up, to go along their buttons.
    Buttons,
}

/// The viewer's choice for Left and Right.
pub fn sideways(app: &AppState) -> Sideways {
    match app.choice("playback.left_right", "jump").as_str() {
        "buttons" => Sideways::Buttons,
        _ => Sideways::Jump,
    }
}

/// What to do with a part people often skip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Offer a Skip button.
    Button,
    /// Skip it without asking.
    Auto,
    /// Leave it alone.
    Off,
}

/// The viewer's choice for each kind of part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkipRules {
    intros: Skip,
    recaps: Skip,
    credits: Skip,
}

impl SkipRules {
    /// From the settings' option ids; "same" follows the intros.
    pub fn from_ids(intros: &str, recaps: &str, credits: &str) -> Self {
        let read = |id: &str, same: Skip| match id {
            "button" => Skip::Button,
            "auto" => Skip::Auto,
            "off" => Skip::Off,
            _ => same,
        };
        let intros = read(intros, Skip::Button);
        Self {
            intros,
            recaps: read(recaps, intros),
            credits: read(credits, intros),
        }
    }

    /// The current settings.
    pub fn from_settings(app: &AppState) -> Self {
        Self::from_ids(
            &app.choice("playback.skip_segments", "button"),
            &app.choice("playback.skip_recaps", "same"),
            &app.choice("playback.skip_credits", "same"),
        )
    }

    /// What to do with a part of this kind. Commercials go with the intros.
    pub fn of(self, kind: SegmentKind) -> Skip {
        match kind {
            SegmentKind::Intro | SegmentKind::Commercial => self.intros,
            SegmentKind::Recap | SegmentKind::Preview => self.recaps,
            SegmentKind::Outro => self.credits,
        }
    }
}

/// Track choices made in the player (None = use the server's default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tracks {
    /// Audio stream index.
    pub audio: Option<u32>,
    /// Subtitle stream index; `Some(None)` means "off".
    pub subtitle: Option<Option<u32>>,
    /// The original file failed to play here, so ask for a stream instead.
    pub skip_direct_play: bool,
    /// The stream failed too and the viewer asked for a converted one:
    /// no remux either, the server converts video and audio.
    pub convert: bool,
    /// The connection is slow and the viewer asked for a lower quality: the
    /// most the stream may use, in bits per second. Also converted.
    pub limit: Option<u64>,
}

/// Everything the player needs once playback can start.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    /// The item.
    pub item: MediaItem,
    /// The chosen version of it.
    pub source: MediaSource,
    /// How it's delivered.
    pub plan: Plan,
    /// Full URL for the player.
    pub url: String,
    /// For progress reports.
    pub play_session_id: String,
    /// Audio stream in use.
    pub audio: Option<u32>,
    /// Subtitle stream in use (None = off).
    pub subtitle: Option<u32>,
}

/// What a film plays fine without. Fetched once it's being opened, by
/// [`extras`]: asking first kept an episode late in a long series waiting for
/// every season's list before its first picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// Skippable parts.
    pub segments: Vec<MediaSegment>,
    /// Seek previews.
    pub trickplay: Option<TrickplayInfo>,
    /// The episode (or the queue's title) after this one.
    pub next: Option<MediaItem>,
}

/// Why playback couldn't start.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// Plain message for the viewer.
    Message(String),
    /// "Never convert video" blocked it; the reasons explain why it would.
    Refused(Vec<lumara_playback::Reason>),
}

/// The catalogue key for why the video element stopped. `detail` is the
/// player bridge's message: "media error N" for the element's own
/// `MediaError` codes (2 network, 3 decode, 4 format not supported, see
/// <https://developer.mozilla.org/en-US/docs/Web/API/MediaError/code>), or a
/// stream library's own text (hls.js), which only says the stream broke.
pub fn problem_key(detail: &str) -> &'static str {
    match detail.trim() {
        "media error 2" => "player.problem_network",
        "media error 3" => "player.problem_decode",
        "media error 4" => "player.problem_format",
        _ => "player.problem_stream",
    }
}

/// The file version that's open, to name when asking the server again.
/// Jellyfin only looks at the audio and subtitle choice when the request names
/// the version they belong to (`MediaInfoHelper.SetDeviceSpecificData`: "if
/// mediaSourceId equals mediaSource.Id"); without it, the choice is ignored
/// and the default track comes back. Not for live TV, whose source is made
/// anew each time.
pub fn version_in_use(prepared: Option<&Result<Prepared, Failure>>) -> Option<String> {
    let p = prepared?.as_ref().ok()?;
    (p.item.kind != ItemKind::Channel).then(|| p.source.id.clone())
}

/// The tracks to start with: what the viewer chose in the player, else what
/// their languages say, else the server's pick.
fn starting_tracks(
    source: &MediaSource,
    tracks: Tracks,
    languages: &Languages,
    caps: &DeviceCapabilities,
) -> (Option<u32>, Option<u32>) {
    let audio = tracks.audio.or_else(|| {
        let usual = choice::audio(source, languages);
        if languages.direct_audio {
            choice::audio_as_is(source, caps, usual)
        } else {
            usual
        }
    });
    let subtitle = tracks
        .subtitle
        .unwrap_or_else(|| choice::subtitle(source, languages, audio, |s| !needs_burn_in(s)));
    (audio, subtitle)
}

/// How many times the server is asked at most (see [`ask_again`]): once for
/// the file, once with the viewer's tracks, once for a stream instead.
const MOST_QUESTIONS: usize = 4;

/// What to ask the server when its answer won't do, `None` when it does.
///
/// - "Direct play" for a file our own probe says this device can't play (see
///   `direct_play_holds`): ask for a stream.
/// - A stream carries only the sound track it was made for, and may have the
///   server's subtitles drawn into it. When the viewer's languages mean others,
///   ask for those.
///
/// Every question names the version, or the tracks don't count
/// ([`version_in_use`]).
fn ask_again(
    asked: &PlaybackRequest,
    answer: &MediaSource,
    caps: &DeviceCapabilities,
    (audio, subtitle): (Option<u32>, Option<u32>),
    live: bool,
) -> Option<PlaybackRequest> {
    let mut next = PlaybackRequest {
        media_source_id: (!live)
            .then(|| answer.id.clone())
            .or(asked.media_source_id.clone()),
        ..asked.clone()
    };
    if answer.supports_direct_play && asked.allow_direct_play {
        if direct_play_holds(answer, caps, audio) {
            return None;
        }
        next.allow_direct_play = false;
        next.audio_index = audio;
        return Some(next);
    }
    let other_sound = asked.audio_index.is_none() && audio != answer.default_audio;
    let drawn_in = answer
        .default_subtitle
        .and_then(|i| answer.stream(i))
        .is_some_and(needs_burn_in);
    let other_subtitles = asked.subtitle_index.is_none()
        && !asked.subtitles_off
        && drawn_in
        && subtitle != answer.default_subtitle;
    if !other_sound && !other_subtitles {
        return None;
    }
    next.audio_index = audio;
    next.subtitle_index = subtitle;
    next.subtitles_off = subtitle.is_none();
    Some(next)
}

/// Prepares playback of `item_id` from `start` seconds. `languages` gives the
/// viewer's languages for the title, once it's known which show it belongs to.
#[allow(clippy::too_many_arguments)] // Every one is a different question.
pub async fn prepare(
    server: &dyn MediaServer,
    item_id: &str,
    start: f64,
    tracks: Tracks,
    prefs: &PlaybackPrefs,
    caps: &DeviceCapabilities,
    languages: impl Fn(&MediaItem) -> Languages,
    version: Option<String>,
) -> Result<Prepared, Failure> {
    let msg = |e: lumara_core::CoreError| Failure::Message(crate::fault::error_text(&e));
    let item = server.item(item_id).await.map_err(msg)?;
    let languages = languages(&item);
    // Live TV: HLS with TS segments (see `live_tv_profile`), always from
    // "now", and no "next" to offer.
    let live = item.kind == ItemKind::Channel;
    // A quality lowered in the player is a cap like the one in Settings.
    let prefs = &PlaybackPrefs {
        max_bitrate: super::slow::capped(prefs.max_bitrate, tracks.limit),
        ..prefs.clone()
    };
    let convert = tracks.convert || tracks.limit.is_some();
    let mut profile = build_profile(caps, prefs, RENDERERS);
    if live {
        profile = lumara_playback::live_tv_profile(profile);
    }
    let mut request = PlaybackRequest {
        item_id: item_id.to_string(),
        profile,
        max_bitrate: prefs.max_bitrate,
        start_ticks: (start > 0.0 && !live).then(|| seconds_to_ticks(start)),
        audio_index: tracks.audio,
        subtitle_index: tracks.subtitle.flatten(),
        subtitles_off: tracks.subtitle == Some(None),
        // The version the viewer picked on the title's page, if any.
        media_source_id: version.clone(),
        allow_direct_play: !tracks.skip_direct_play && !convert,
        allow_stream_copy: !convert,
        allow_video_transcode: !prefs.never_transcode_video,
        allow_audio_transcode: true,
    };
    let mut info = server.playback_info(&request).await.map_err(msg)?;
    let picked = |sources: &[MediaSource]| {
        sources
            .iter()
            .find(|s| version.as_deref() == Some(s.id.as_str()))
            .or(sources.first())
            .cloned()
    };
    for _ in 1..MOST_QUESTIONS {
        let Some(answer) = picked(&info.sources) else {
            break;
        };
        let wanted = starting_tracks(&answer, tracks, &languages, caps);
        let Some(next) = ask_again(&request, &answer, caps, wanted, live) else {
            break;
        };
        info = server.playback_info(&next).await.map_err(msg)?;
        request = next;
    }
    let Some(source) = picked(&info.sources) else {
        return Err(Failure::Message(crate::i18n::t("player.error").to_string()));
    };
    let plan = match decide(&source, prefs) {
        Ok(p) => p,
        Err(PlanError::VideoConversionRefused(reasons)) => return Err(Failure::Refused(reasons)),
        Err(PlanError::NoPlayableStream) => {
            return Err(Failure::Message(crate::i18n::t("player.error").to_string()));
        }
    };
    let url = match &plan.target {
        StreamTarget::File => server.file_stream_url(item_id, &source, &info.play_session_id),
        StreamTarget::Hls(rel) | StreamTarget::Progressive(rel) => server.absolute_url(rel),
    };

    let (audio, subtitle) = starting_tracks(&source, tracks, &languages, caps);
    Ok(Prepared {
        item,
        source,
        plan,
        url,
        play_session_id: info.play_session_id,
        audio,
        subtitle,
    })
}

/// The extras of a title that's being opened, asked for side by side. One that
/// fails is left out; it never stops playback. A play queue (Play all,
/// Shuffle) decides what's next through `queued`, even at its end; otherwise
/// it's the next episode.
pub async fn extras(
    server: &dyn MediaServer,
    item: &MediaItem,
    source_id: &str,
    queued: Option<Option<MediaItem>>,
) -> Extras {
    let next = async {
        match queued {
            Some(q) => q,
            None => next_episode(server, item).await,
        }
    };
    let (segments, trickplay, next) = futures_util::future::join3(
        server.media_segments(&item.id),
        server.trickplay(&item.id, source_id, 240),
        next,
    )
    .await;
    Extras {
        segments: segments.unwrap_or_default(),
        trickplay: trickplay.ok().flatten(),
        next,
    }
}

/// The episode after `item` in its season, then the first of the next season.
async fn next_episode(server: &dyn MediaServer, item: &MediaItem) -> Option<MediaItem> {
    if item.kind != ItemKind::Episode {
        return None;
    }
    let ep = item.episode.as_ref()?;
    let seasons = server.seasons(&ep.series_id).await.ok()?;
    let mut found = false;
    for season in seasons {
        let episodes = server.episodes(&ep.series_id, &season.id).await.ok()?;
        for e in episodes {
            if found {
                return Some(e);
            }
            if e.id == item.id {
                found = true;
            }
        }
    }
    None
}

/// The segment (intro, credits...) covering `t`, if the viewer wants to skip
/// it. Ends within the last second don't count, so the button doesn't flash.
pub fn segment_at(segments: &[MediaSegment], t: f64) -> Option<&MediaSegment> {
    segments.iter().find(|s| t >= s.start && t < s.end - 1.0)
}

/// i18n key for a segment's skip button.
pub fn skip_label(kind: SegmentKind) -> &'static str {
    match kind {
        SegmentKind::Intro => "player.skip.intro",
        SegmentKind::Outro => "player.skip.outro",
        SegmentKind::Recap => "player.skip.recap",
        SegmentKind::Preview => "player.skip.preview",
        SegmentKind::Commercial => "player.skip.commercial",
    }
}

/// When to offer the next episode: during the credits segment if there is
/// one, else in the last 30 seconds.
///
/// `before_end` is the viewer's own choice, in seconds before the end.
pub fn up_next_from(segments: &[MediaSegment], duration: f64, before_end: Option<f64>) -> f64 {
    let credits = || {
        segments
            .iter()
            .find(|s| s.kind == SegmentKind::Outro)
            .map(|s| s.start)
    };
    match before_end {
        Some(seconds) => duration - seconds,
        None => credits().unwrap_or(duration - 30.0),
    }
    .max(0.0)
}

/// `1:02:03` or `2:03`.
pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Subtitle streams that can be shown: text (drawn by us), PGS (libpgs), or
/// anything the server can burn in.
pub fn subtitle_streams(
    source: &MediaSource,
) -> impl Iterator<Item = &lumara_core::playback::MediaStream> {
    source.streams_of(StreamKind::Subtitle)
}

/// Whether picking this subtitle needs a new stream from the server (burned
/// in) rather than a separate file.
pub fn needs_burn_in(stream: &lumara_core::playback::MediaStream) -> bool {
    !stream.is_text && !(RENDERERS.pgs && stream.codec == "pgssub")
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumara_core::playback::MediaStream;

    fn stream(index: u32, kind: StreamKind, codec: &str, language: &str) -> MediaStream {
        MediaStream {
            index,
            kind,
            codec: codec.into(),
            language: Some(language.into()),
            display_title: String::new(),
            title: None,
            channels: Some(2),
            bitrate: None,
            width: None,
            height: None,
            bit_depth: None,
            frame_rate: None,
            profile: None,
            range: lumara_core::playback::VideoRange::Sdr,
            dolby: None,
            is_default: index == 1,
            is_forced: false,
            is_external: false,
            is_text: codec == "subrip",
            delivery_url: None,
        }
    }

    /// The server's answer for a film with English and Japanese sound, and
    /// English subtitles as DVD pictures and as text.
    fn answer(direct: bool, default_subtitle: Option<u32>) -> MediaSource {
        MediaSource {
            id: "v1".into(),
            name: "File".into(),
            container: "mkv".into(),
            bitrate: None,
            size: None,
            runtime_ticks: None,
            streams: vec![
                stream(1, StreamKind::Audio, "aac", "eng"),
                stream(2, StreamKind::Audio, "aac", "jpn"),
                stream(3, StreamKind::Subtitle, "dvdsub", "eng"),
                stream(4, StreamKind::Subtitle, "subrip", "eng"),
            ],
            default_audio: Some(1),
            default_subtitle,
            supports_direct_play: direct,
            supports_direct_stream: true,
            transcoding_url: None,
            transcode_reasons: Vec::new(),
            attachments: Vec::new(),
            live_stream_id: None,
        }
    }

    fn question() -> PlaybackRequest {
        let caps = DeviceCapabilities::default();
        PlaybackRequest {
            item_id: "i".into(),
            profile: build_profile(&caps, &PlaybackPrefs::default(), RENDERERS),
            max_bitrate: None,
            start_ticks: None,
            audio_index: None,
            subtitle_index: None,
            subtitles_off: false,
            media_source_id: None,
            allow_direct_play: true,
            allow_stream_copy: true,
            allow_video_transcode: true,
            allow_audio_transcode: true,
        }
    }

    fn japanese() -> Languages {
        Languages {
            audio: Some("ja".into()),
            subtitle: Some("en".into()),
            mode: lumara_playback::SubtitleMode::Foreign,
            direct_audio: false,
        }
    }

    #[test]
    fn a_stream_is_asked_for_in_the_viewers_language() {
        let caps = DeviceCapabilities::default();
        let first = answer(false, None);
        let wanted = starting_tracks(&first, Tracks::default(), &japanese(), &capabilities());
        assert_eq!(wanted.0, Some(2));
        let next = ask_again(&question(), &first, &caps, wanted, false).expect("asks again");
        assert_eq!(next.audio_index, Some(2));
        assert_eq!(next.media_source_id.as_deref(), Some("v1"));
        // The answer to that is taken, whatever it says.
        assert!(ask_again(&next, &first, &caps, wanted, false).is_none());
    }

    #[test]
    fn nothing_is_asked_twice_without_a_reason() {
        let caps = DeviceCapabilities::default();
        let first = answer(false, None);
        let wanted = starting_tracks(
            &first,
            Tracks::default(),
            &Languages::default(),
            &capabilities(),
        );
        assert!(ask_again(&question(), &first, &caps, wanted, false).is_none());
    }

    #[test]
    fn subtitles_drawn_into_the_picture_make_way_for_text() {
        let caps = DeviceCapabilities::default();
        let first = answer(false, Some(3));
        let always = Languages {
            subtitle: Some("en".into()),
            mode: lumara_playback::SubtitleMode::Always,
            ..Languages::default()
        };
        let wanted = starting_tracks(&first, Tracks::default(), &always, &capabilities());
        assert_eq!(wanted.1, Some(4), "text, not DVD pictures");
        let next = ask_again(&question(), &first, &caps, wanted, false).expect("asks again");
        assert_eq!((next.subtitle_index, next.subtitles_off), (Some(4), false));
        let off = Languages {
            mode: lumara_playback::SubtitleMode::Off,
            ..Languages::default()
        };
        let wanted = starting_tracks(&first, Tracks::default(), &off, &capabilities());
        let next = ask_again(&question(), &first, &caps, wanted, false).expect("asks again");
        assert_eq!((next.subtitle_index, next.subtitles_off), (None, true));
    }

    #[test]
    fn a_track_picked_in_the_player_beats_the_languages() {
        let picked = Tracks {
            audio: Some(1),
            subtitle: Some(None),
            ..Tracks::default()
        };
        let got = starting_tracks(&answer(true, Some(4)), picked, &japanese(), &capabilities());
        assert_eq!(got, (Some(1), None));
    }

    fn seg(kind: SegmentKind, start: f64, end: f64) -> MediaSegment {
        MediaSegment { kind, start, end }
    }

    #[test]
    fn vtt_addresses() {
        assert_eq!(
            as_vtt("/Videos/a/b/Subtitles/4/0/Stream.ass?ApiKey=x"),
            "/Videos/a/b/Subtitles/4/0/Stream.vtt?ApiKey=x"
        );
        assert_eq!(
            as_vtt("/Videos/a/b/Subtitles/3/0/Stream.vtt"),
            "/Videos/a/b/Subtitles/3/0/Stream.vtt"
        );
        assert_eq!(
            as_vtt("/Videos/a.b/Subtitles/3/0/Stream.srt"),
            "/Videos/a.b/Subtitles/3/0/Stream.vtt"
        );
        assert_eq!(
            as_vtt("/Videos/a.b/Subtitles/3/0/Stream"),
            "/Videos/a.b/Subtitles/3/0/Stream"
        );
        assert_eq!(
            with_format("/Videos/a/b/Subtitles/4/0/Stream.vtt?x=1", "ssa"),
            "/Videos/a/b/Subtitles/4/0/Stream.ssa?x=1"
        );
    }

    #[test]
    fn problem_reasons() {
        assert_eq!(problem_key("media error 3"), "player.problem_decode");
        assert_eq!(problem_key("media error 4"), "player.problem_format");
        assert_eq!(problem_key("media error 2"), "player.problem_network");
        assert_eq!(problem_key("fragLoadError"), "player.problem_stream");
        for key in [
            "player.problem_decode",
            "player.problem_format",
            "player.problem_network",
            "player.problem_stream",
        ] {
            assert!(crate::i18n::has(key), "{key}");
        }
    }

    #[test]
    fn times() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(3723.0), "1:02:03");
        assert_eq!(format_time(-4.0), "0:00");
    }

    #[test]
    fn segments() {
        let s = vec![
            seg(SegmentKind::Intro, 10.0, 40.0),
            seg(SegmentKind::Outro, 1300.0, 1400.0),
        ];
        assert!(segment_at(&s, 5.0).is_none());
        assert_eq!(segment_at(&s, 12.0).unwrap().kind, SegmentKind::Intro);
        assert!(
            segment_at(&s, 39.5).is_none(),
            "last second doesn't flash the button"
        );
        assert_eq!(up_next_from(&s, 1400.0, None), 1300.0);
        assert_eq!(up_next_from(&[], 1400.0, None), 1370.0);
        assert_eq!(up_next_from(&[], 10.0, None), 0.0);
        // Set by the viewer: the credits no longer matter.
        assert_eq!(up_next_from(&s, 1400.0, Some(15.0)), 1385.0);
    }

    #[test]
    fn each_kind_of_part_has_its_own_rule() {
        let r = SkipRules::from_ids("auto", "same", "off");
        assert_eq!(r.of(SegmentKind::Intro), Skip::Auto);
        assert_eq!(r.of(SegmentKind::Commercial), Skip::Auto);
        assert_eq!(r.of(SegmentKind::Recap), Skip::Auto, "follows the intros");
        assert_eq!(r.of(SegmentKind::Preview), Skip::Auto);
        assert_eq!(r.of(SegmentKind::Outro), Skip::Off);
        // An option from a newer version falls back instead of failing.
        let r = SkipRules::from_ids("?", "?", "auto");
        assert_eq!(r.of(SegmentKind::Recap), Skip::Button);
        assert_eq!(r.of(SegmentKind::Outro), Skip::Auto);
    }
}
