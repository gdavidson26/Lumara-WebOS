//! Which sound and subtitle track a film starts with, from the viewer's
//! languages.
//!
//! Without a preference the server decides, as before. With one, the rules here
//! look at the tracks the file has. They never pick a subtitle that would have
//! to be drawn into the picture (DVD and TV recordings): that means converting
//! the video, which nobody asked for by choosing a language.

use lumara_core::playback::{MediaSource, MediaStream, StreamKind};

use crate::caps::DeviceCapabilities;
use crate::tracks::{playable, two_letters};

/// When to show subtitles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubtitleMode {
    /// What the server picks for this person.
    #[default]
    Server,
    /// Whenever there are any.
    Always,
    /// When the sound isn't in the viewer's language.
    Foreign,
    /// Only those marked as forced: signs and lines in another language.
    Forced,
    /// Never by themselves.
    Off,
}

impl SubtitleMode {
    /// Reads the `playback.subtitle_mode` setting's option id.
    pub fn from_id(id: &str) -> Self {
        match id {
            "always" => Self::Always,
            "foreign" => Self::Foreign,
            "forced" => Self::Forced,
            "off" => Self::Off,
            _ => Self::Server,
        }
    }
}

/// The viewer's languages, as two-letter codes ("en"); `None` = no preference.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Languages {
    /// For the sound.
    pub audio: Option<String>,
    /// For subtitles.
    pub subtitle: Option<String>,
    /// When to show subtitles.
    pub mode: SubtitleMode,
    /// Rather play a track as it is than have the usual one converted.
    pub direct_audio: bool,
}

/// A track's language as a two-letter code, when it's one Lumara knows.
pub fn language_of(stream: &MediaStream) -> Option<&'static str> {
    stream.language.as_deref().and_then(two_letters)
}

fn speaks(stream: &MediaStream, language: &str) -> bool {
    let known = language_of(stream);
    known.is_some_and(|l| Some(l) == two_letters(language))
}

/// Commentary and audio description are tracks in the right language that
/// nobody means by it. Files only say so in the track's title.
fn is_extra(stream: &MediaStream) -> bool {
    let title = stream.display_title.to_lowercase();
    ["comment", "descri", "narrat"]
        .iter()
        .any(|word| title.contains(word))
}

/// The best of `streams`: not a commentary, marked as default, first.
fn best<'a>(streams: impl Iterator<Item = &'a MediaStream>) -> Option<&'a MediaStream> {
    streams.min_by_key(|s| (is_extra(s), !s.is_default))
}

/// The sound track to start with. The server's pick stays when it's already in
/// the viewer's language, and when the file has nothing in it.
pub fn audio(source: &MediaSource, languages: &Languages) -> Option<u32> {
    let server = source.default_audio;
    let Some(language) = languages.audio.as_deref() else {
        return server;
    };
    let kept = server
        .and_then(|i| source.stream(i))
        .is_some_and(|s| speaks(s, language) && !is_extra(s));
    if kept {
        return server;
    }
    let spoken = source
        .streams_of(StreamKind::Audio)
        .filter(|s| speaks(s, language));
    best(spoken).map(|s| s.index).or(server)
}

/// The sound track to use instead of `usual` when this device can't decode
/// that one: same language, not a commentary, and not a step down in speakers
/// (5.1 is as far as a 7.1 track may drop, since converting it gives 5.1 at
/// best too). `usual` when there's nothing like it.
///
/// Many discs carry the same sound twice, as TrueHD or DTS-HD and as Dolby
/// Digital. The second starts at once; converting the first takes the server a
/// few seconds and can't be undone by any TV.
pub fn audio_as_is(
    source: &MediaSource,
    caps: &DeviceCapabilities,
    usual: Option<u32>,
) -> Option<u32> {
    let Some(track) = usual.and_then(|i| source.stream(i)) else {
        return usual;
    };
    if playable(source, caps).any(|s| s.index == track.index) {
        return usual;
    }
    let language = |s: &MediaStream| s.language.as_deref().map(str::to_lowercase);
    let speakers = track.channels.unwrap_or(2).min(6);
    playable(source, caps)
        .filter(|s| language(s) == language(track) && is_extra(s) == is_extra(track))
        .filter(|s| s.channels.unwrap_or(2) >= speakers)
        .max_by_key(|s| (s.channels, std::cmp::Reverse(s.index)))
        .map(|s| s.index)
        .or(usual)
}

/// A second set of subtitles in `language`, drawn next to the first. Only text
/// tracks (pictures can't be moved out of the first one's way), never the
/// track already showing, and nothing when that one is in the same language.
pub fn second_subtitle(source: &MediaSource, language: &str, first: Option<u32>) -> Option<u32> {
    let showing = source.stream(first?)?;
    if speaks(showing, language) {
        return None;
    }
    source
        .streams_of(StreamKind::Subtitle)
        .filter(|s| s.is_text && !s.is_forced && speaks(s, language))
        .min_by_key(|s| (is_extra(s), !s.is_default))
        .map(|s| s.index)
}

/// The subtitle track to start with, `None` for no subtitles. `audio` is the
/// sound track in use; `drawable` says whether the device shows a track by
/// itself, without the server converting the picture.
pub fn subtitle(
    source: &MediaSource,
    languages: &Languages,
    audio: Option<u32>,
    drawable: impl Fn(&MediaStream) -> bool,
) -> Option<u32> {
    let server = source.default_subtitle;
    let pick = |forced: bool, language: Option<&str>| {
        let fits = source
            .streams_of(StreamKind::Subtitle)
            .filter(|s| s.is_forced == forced && drawable(s))
            .filter(|s| language.is_none_or(|l| speaks(s, l)));
        // Text before pictures: it follows the viewer's size and color.
        fits.min_by_key(|s| (is_extra(s), !s.is_text, !s.is_default))
            .map(|s| s.index)
    };
    let wanted = languages.subtitle.as_deref();
    let spoken = audio
        .and_then(|i| source.stream(i))
        .and_then(|s| s.language.as_deref())
        .and_then(two_letters);
    match languages.mode {
        SubtitleMode::Off => None,
        // The server decides whether, the viewer in which language.
        SubtitleMode::Server => {
            let shown = server.and_then(|i| source.stream(i))?;
            wanted
                .filter(|l| !speaks(shown, l))
                .and_then(|l| pick(shown.is_forced, Some(l)))
                .or(server)
        }
        SubtitleMode::Always => pick(false, wanted).or_else(|| pick(false, None)).or(server),
        // Forced subtitles translate what isn't in the film's own sound, so
        // they come in the language being spoken unless asked otherwise.
        SubtitleMode::Forced => pick(true, wanted).or_else(|| pick(true, spoken)),
        SubtitleMode::Foreign => {
            let mine = wanted.or(languages.audio.as_deref());
            let Some(mine) = mine.and_then(two_letters) else {
                // No language to compare with.
                return server;
            };
            match spoken {
                Some(l) if l == mine => pick(true, Some(mine)),
                // Silent about its language: leave it to the server.
                None => server,
                Some(_) => pick(false, Some(mine)).or(server),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracks::tests::film;

    /// `(kind, language, title, default, forced)`, numbered from 1.
    fn file(tracks: &[(StreamKind, &str, &str, bool, bool)]) -> MediaSource {
        let mut source = film("mkv", &vec![("aac", "", false); tracks.len()]);
        for (s, (kind, language, title, is_default, is_forced)) in
            source.streams.iter_mut().zip(tracks)
        {
            s.kind = *kind;
            s.language = (!language.is_empty()).then(|| language.to_string());
            s.display_title = title.to_string();
            s.is_default = *is_default;
            s.is_forced = *is_forced;
            s.is_text = *title != "picture";
        }
        source
    }

    const A: StreamKind = StreamKind::Audio;
    const S: StreamKind = StreamKind::Subtitle;

    fn langs(audio: &str, subtitle: &str, mode: SubtitleMode) -> Languages {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Languages {
            audio: some(audio),
            subtitle: some(subtitle),
            mode,
            direct_audio: false,
        }
    }

    #[test]
    fn sound_in_the_viewers_language() {
        let mut f = file(&[
            (A, "jpn", "Japanese", true, false),
            (A, "eng", "Director's commentary", false, false),
            (A, "eng", "English 5.1", false, false),
        ]);
        f.default_audio = Some(1);
        let pick = |l: &str| audio(&f, &langs(l, "", SubtitleMode::Server));
        assert_eq!(pick(""), Some(1), "no preference: the server's pick");
        assert_eq!(pick("en"), Some(3), "not the commentary");
        assert_eq!(pick("ja"), Some(1));
        assert_eq!(pick("fr"), Some(1), "not in this file");
    }

    #[test]
    fn sound_that_plays_as_it_is_comes_first() {
        let caps = DeviceCapabilities {
            direct_audio: vec![crate::caps::AudioCodec::Aac, crate::caps::AudioCodec::Ac3],
            ..Default::default()
        };
        let mut f = film(
            "mkv",
            &[
                ("truehd", "eng", true),
                ("aac", "eng", false),
                ("ac3", "eng", false),
                ("ac3", "fre", false),
            ],
        );
        for (s, channels) in f.streams.iter_mut().zip([8, 2, 6, 6]) {
            s.channels = Some(channels);
        }
        assert_eq!(audio_as_is(&f, &caps, Some(1)), Some(3), "5.1, not stereo");
        assert_eq!(audio_as_is(&f, &caps, Some(2)), Some(2), "plays already");
        assert_eq!(audio_as_is(&f, &caps, None), None);
        // Only a commentary, or another language: convert instead.
        f.streams[2].display_title = "Director's commentary".into();
        assert_eq!(audio_as_is(&f, &caps, Some(1)), Some(1));
        f.streams.remove(2);
        assert_eq!(audio_as_is(&f, &caps, Some(1)), Some(1));
    }

    #[test]
    fn a_second_language_next_to_the_first() {
        let f = file(&[
            (A, "eng", "English", true, false),
            (S, "eng", "English", true, false),
            (S, "spa", "picture", false, false),
            (S, "spa", "Forced", false, true),
            (S, "spa", "Spanish", false, false),
        ]);
        assert_eq!(second_subtitle(&f, "es", Some(2)), Some(5));
        assert_eq!(second_subtitle(&f, "es", None), None, "subtitles are off");
        assert_eq!(
            second_subtitle(&f, "en", Some(2)),
            None,
            "the same language"
        );
        assert_eq!(second_subtitle(&f, "fr", Some(2)), None, "not in this file");
    }

    #[test]
    fn the_servers_pick_stays_when_it_fits() {
        // The server remembers which of two English tracks was used last.
        let mut f = file(&[
            (A, "eng", "Atmos", true, false),
            (A, "eng", "Stereo", false, false),
        ]);
        f.default_audio = Some(2);
        assert_eq!(audio(&f, &langs("en", "", SubtitleMode::Server)), Some(2));
    }

    #[test]
    fn subtitles_by_mode() {
        let mut f = file(&[
            (A, "eng", "English", true, false),
            (A, "jpn", "Japanese", false, false),
            (S, "eng", "English", false, false),
            (S, "eng", "Forced", false, true),
            (S, "fre", "French", false, false),
            (S, "spa", "picture", false, false),
        ]);
        let pick = |f: &MediaSource, sub: &str, mode, audio| {
            subtitle(f, &langs("en", sub, mode), Some(audio), |s| s.is_text)
        };
        use SubtitleMode::*;
        // The server shows none.
        assert_eq!(pick(&f, "", Server, 1), None);
        assert_eq!(pick(&f, "fr", Server, 1), None);
        // Watching in English: only what's in another language.
        assert_eq!(pick(&f, "en", Foreign, 1), Some(4));
        assert_eq!(
            pick(&f, "", Foreign, 1),
            Some(4),
            "the sound's language counts"
        );
        assert_eq!(pick(&f, "en", Foreign, 2), Some(3));
        assert_eq!(pick(&f, "en", Forced, 1), Some(4));
        assert_eq!(pick(&f, "fr", Always, 1), Some(5));
        assert_eq!(pick(&f, "de", Always, 1), Some(3), "better than nothing");
        assert_eq!(pick(&f, "es", Always, 1), Some(3), "never one to burn in");
        assert_eq!(pick(&f, "en", Off, 2), None);
        // The server shows English ones: the viewer's language instead.
        f.default_subtitle = Some(3);
        assert_eq!(pick(&f, "fr", Server, 1), Some(5));
        assert_eq!(pick(&f, "de", Server, 1), Some(3));
        assert_eq!(pick(&f, "", Server, 1), Some(3));
    }

    #[test]
    fn unknown_languages_are_left_to_the_server() {
        let mut f = file(&[(A, "", "Sound", true, false), (S, "eng", "", false, false)]);
        let foreign = langs("en", "en", SubtitleMode::Foreign);
        assert_eq!(subtitle(&f, &foreign, Some(1), |_| true), None);
        f.default_subtitle = Some(2);
        assert_eq!(subtitle(&f, &foreign, Some(1), |_| true), Some(2));
        let none = langs("", "", SubtitleMode::Foreign);
        assert_eq!(subtitle(&f, &none, Some(1), |_| true), Some(2));
    }
}
