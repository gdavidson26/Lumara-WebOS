//! Which sound track of an original file is heard, and how to get another.
//!
//! A `<video>` element plays one track of a file by its own choice. Most
//! browsers offer no way to change it, so any other track needs a stream from
//! the server. LG TVs do let the page switch (`HTMLMediaElement.audioTracks`),
//! which keeps the original file and takes half a second instead of a reload.
//!
//! LG's list says little: a position, a language and which one is on. It also
//! **leaves out tracks the TV can't decode**, so positions in it don't match
//! the file's (measured on a 65UN6950, webOS 5: a file with TrueHD, AC-3, DTS
//! and AAC listed only the AC-3 and AAC ones). The rules here match the two and
//! would rather ask the server for a stream than play the wrong language.

use lumara_core::playback::{MediaSource, MediaStream, StreamKind};

use crate::caps::{AudioCodec, DeviceCapabilities};

/// One entry of the device's own list of sound tracks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListedTrack {
    /// Language as the device names it ("en", "fr"); may be empty.
    pub language: String,
    /// This is the one being played.
    pub enabled: bool,
}

/// How to get to the wanted track of a file that's loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSwitch {
    /// It's the one being played.
    Playing,
    /// Turn on this entry of the device's list.
    To(usize),
    /// The device can't be told reliably: get it from the server as a stream.
    NeedsStream,
}

/// Sound tracks inside the file that this device decodes, in file order.
pub(crate) fn playable<'a>(
    source: &'a MediaSource,
    caps: &'a DeviceCapabilities,
) -> impl Iterator<Item = &'a MediaStream> {
    source.streams_of(StreamKind::Audio).filter(|s| {
        !s.is_external
            && AudioCodec::ALL
                .into_iter()
                .find(|c| c.server_name() == s.codec)
                .is_some_and(|c| caps.direct_audio.contains(&c))
    })
}

/// The track the device plays when nobody chooses: the first it can decode,
/// or in an MP4 the one marked as default. Measured in Chrome (December 2026)
/// with files whose tracks carry different tones: MP4 marks the other tracks as switched
/// off, while the default mark of an MKV is ignored.
fn plays_by_itself(source: &MediaSource, caps: &DeviceCapabilities) -> Option<u32> {
    let mp4 = source
        .container
        .split(',')
        .any(|c| matches!(c.trim(), "mp4" | "m4v" | "mov"));
    playable(source, caps)
        .find(|s| mp4 && s.is_default)
        .or_else(|| playable(source, caps).next())
        .map(|s| s.index)
}

/// Whether the original file can be played with the `wanted` track (None = the
/// server named none).
///
/// `MediaSource::default_audio` can't answer this: the server sends back the
/// track that was asked for in it (`DefaultAudioStreamIndex =
/// streamInfo.AudioStreamIndex` in Jellyfin's `MediaInfoHelper`), or the one
/// this person used last.
pub(crate) fn file_offers(
    source: &MediaSource,
    caps: &DeviceCapabilities,
    wanted: Option<u32>,
) -> bool {
    let Some(wanted) = wanted else { return true };
    // One track (or a file the server hasn't looked into): nothing to choose.
    if source.streams_of(StreamKind::Audio).count() <= 1 {
        return true;
    }
    if caps.switches_audio {
        playable(source, caps).any(|s| s.index == wanted)
    } else {
        plays_by_itself(source, caps) == Some(wanted)
    }
}

/// How to make a loaded file play the `wanted` track, given the device's list.
pub fn audio_switch(
    source: &MediaSource,
    caps: &DeviceCapabilities,
    wanted: Option<u32>,
    listed: &[ListedTrack],
) -> AudioSwitch {
    let Some(wanted) = wanted else {
        return AudioSwitch::Playing;
    };
    // A list that can't be matched is no reason to give up a file that already
    // plays the right track.
    let unsure = if plays_by_itself(source, caps) == Some(wanted) {
        AudioSwitch::Playing
    } else {
        AudioSwitch::NeedsStream
    };
    let all: Vec<&MediaStream> = source
        .streams_of(StreamKind::Audio)
        .filter(|s| !s.is_external)
        .collect();
    let decodable: Vec<&MediaStream> = playable(source, caps).collect();
    let tracks = if listed.len() == decodable.len() {
        decodable
    } else if listed.len() == all.len() {
        all
    } else {
        return unsure;
    };
    let same_order = tracks
        .iter()
        .zip(listed)
        .all(|(t, l)| may_be_same_language(t.language.as_deref().unwrap_or(""), &l.language));
    let Some(at) = tracks.iter().position(|t| t.index == wanted) else {
        return unsure;
    };
    // Listed, but the device's player can't be trusted with it in a film.
    let wants = |c: &AudioCodec| c.server_name() == tracks[at].codec;
    if source.video().is_some() && caps.music_only.iter().any(wants) {
        return AudioSwitch::NeedsStream;
    }
    if !same_order {
        return unsure;
    }
    // More than one can't be on by the standard, but only "this one and no
    // other" is certain.
    let on = |i: usize| listed[i].enabled;
    if on(at) && (0..listed.len()).all(|i| i == at || !on(i)) {
        AudioSwitch::Playing
    } else {
        AudioSwitch::To(at)
    }
}

/// False only when both languages are known and differ. Servers use three
/// letters (some languages have two such codes), devices mostly two.
fn may_be_same_language(a: &str, b: &str) -> bool {
    match (two_letters(a), two_letters(b)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

/// The two-letter code (ISO 639-1) of the languages films are usually in.
/// Anything else is "unknown", which never counts against a match.
/// Codes: <https://www.loc.gov/standards/iso639-2/php/code_list.php>.
pub(crate) fn two_letters(code: &str) -> Option<&'static str> {
    // "pt-BR" is Portuguese here.
    let code = code.split(['-', '_']).next()?.to_ascii_lowercase();
    CODES
        .iter()
        .find(|(two, three)| *two == code || three.contains(&code.as_str()))
        .map(|(two, _)| *two)
}

/// Whether two codes ("pt-BR", "fre", "en") name the same language. Codes
/// that aren't known never do.
pub fn same_language(a: &str, b: &str) -> bool {
    two_letters(a).is_some_and(|a| two_letters(b) == Some(a))
}

/// The three-letter code servers search subtitles by (the bibliographic one,
/// "ger", which is what Jellyfin's own list uses).
pub fn three_letters(code: &str) -> Option<&'static str> {
    let two = two_letters(code)?;
    let (_, three) = CODES.iter().find(|(t, _)| *t == two)?;
    three.first().copied()
}

const CODES: &[(&str, &[&str])] = &[
    ("ar", &["ara"]),
    ("cs", &["cze", "ces"]),
    ("da", &["dan"]),
    ("de", &["ger", "deu"]),
    ("el", &["gre", "ell"]),
    ("en", &["eng"]),
    ("es", &["spa"]),
    ("fi", &["fin"]),
    ("fr", &["fre", "fra"]),
    ("he", &["heb"]),
    ("hi", &["hin"]),
    ("hu", &["hun"]),
    ("id", &["ind"]),
    ("it", &["ita"]),
    ("ja", &["jpn"]),
    ("ko", &["kor"]),
    ("nl", &["dut", "nld"]),
    // "nb" is Bokmål, which is what Bazarr calls Norwegian.
    ("no", &["nor", "nob", "nb"]),
    ("pl", &["pol"]),
    ("pt", &["por"]),
    ("ro", &["rum", "ron"]),
    ("ru", &["rus"]),
    ("sv", &["swe"]),
    ("th", &["tha"]),
    ("tr", &["tur"]),
    ("uk", &["ukr"]),
    ("vi", &["vie"]),
    ("zh", &["chi", "zho"]),
];
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn languages_are_the_same_however_they_are_written() {
        assert!(same_language("pt-BR", "pt"));
        assert!(same_language("fre", "fr") && same_language("fra", "fre"));
        assert!(same_language("nb", "no"));
        assert_eq!(three_letters("no"), Some("nor"));
        assert!(!same_language("en", "fr"));
        assert!(!same_language("xx", "xx") && !same_language("", ""));
    }
    use AudioSwitch::{NeedsStream, Playing, To};
    use lumara_core::playback::VideoRange;

    /// `(codec, language, marked as default)`, numbered from 1 (0 = picture).
    pub(crate) fn film(container: &str, tracks: &[(&str, &str, bool)]) -> MediaSource {
        let streams = (1..)
            .zip(tracks)
            .map(|(index, (codec, language, is_default))| MediaStream {
                index,
                kind: StreamKind::Audio,
                codec: codec.to_string(),
                language: Some(language.to_string()),
                display_title: String::new(),
                title: None,
                channels: Some(2),
                bitrate: None,
                width: None,
                height: None,
                bit_depth: None,
                frame_rate: None,
                profile: None,
                range: VideoRange::Sdr,
                dolby: None,
                is_default: *is_default,
                is_forced: false,
                is_external: false,
                is_text: false,
                delivery_url: None,
            })
            .collect();
        MediaSource {
            id: "s".into(),
            name: "File".into(),
            container: container.into(),
            bitrate: None,
            size: None,
            runtime_ticks: None,
            streams,
            default_audio: None,
            default_subtitle: None,
            supports_direct_play: true,
            supports_direct_stream: false,
            transcoding_url: None,
            transcode_reasons: Vec::new(),
            attachments: Vec::new(),
            live_stream_id: None,
        }
    }

    fn device(switches_audio: bool) -> DeviceCapabilities {
        DeviceCapabilities {
            direct_audio: vec![AudioCodec::Aac, AudioCodec::Ac3, AudioCodec::Eac3],
            switches_audio,
            ..DeviceCapabilities::from_probe(&crate::ProbeReport::default())
        }
    }

    /// The device's list; `*` marks the one that's on.
    fn list(tracks: &[&str]) -> Vec<ListedTrack> {
        tracks
            .iter()
            .map(|t| ListedTrack {
                language: t.trim_end_matches('*').into(),
                enabled: t.ends_with('*'),
            })
            .collect()
    }

    /// Main, French, commentary.
    fn three() -> MediaSource {
        film(
            "mkv",
            &[
                ("ac3", "eng", true),
                ("aac", "fre", false),
                ("eac3", "eng", false),
            ],
        )
    }

    #[test]
    fn a_browser_only_plays_the_track_it_starts_with() {
        let (film3, browser) = (three(), device(false));
        assert!(file_offers(&film3, &browser, Some(1)));
        assert!(!file_offers(&film3, &browser, Some(2)));
        assert!(file_offers(&film3, &browser, None));
        // Sending back the asked-for track as the default changes nothing.
        let mut echoed = three();
        echoed.default_audio = Some(2);
        assert!(!file_offers(&echoed, &browser, Some(2)));
    }

    #[test]
    fn the_default_mark_counts_in_mp4_only() {
        let tracks = [("aac", "eng", false), ("aac", "fre", true)];
        let browser = device(false);
        assert!(file_offers(
            &film("mov,mp4,m4a", &tracks),
            &browser,
            Some(2)
        ));
        assert!(file_offers(&film("mkv", &tracks), &browser, Some(1)));
        assert!(!file_offers(&film("mkv", &tracks), &browser, Some(2)));
    }

    #[test]
    fn tracks_the_device_cannot_decode_are_skipped() {
        let f = film("mkv", &[("truehd", "eng", true), ("ac3", "eng", false)]);
        assert!(file_offers(&f, &device(false), Some(2)));
        assert!(!file_offers(&f, &device(true), Some(1)));
    }

    #[test]
    fn a_tv_that_switches_offers_every_track_it_decodes() {
        let tv = device(true);
        assert!((1..=3).all(|i| file_offers(&three(), &tv, Some(i))));
    }

    #[test]
    fn matches_by_position() {
        let (f, tv) = (three(), device(true));
        let on = list(&["en*", "fr", "en"]);
        assert_eq!(audio_switch(&f, &tv, Some(1), &on), Playing);
        assert_eq!(audio_switch(&f, &tv, Some(2), &on), To(1));
        assert_eq!(audio_switch(&f, &tv, Some(3), &on), To(2));
        let third = list(&["en", "fr", "en*"]);
        assert_eq!(audio_switch(&f, &tv, Some(1), &third), To(0));
        assert_eq!(audio_switch(&f, &tv, None, &third), Playing);
    }

    #[test]
    fn undecodable_tracks_missing_from_the_list_do_not_shift_it() {
        // The file and the list measured on the 65UN6950.
        let f = film(
            "mkv",
            &[
                ("truehd", "eng", true),
                ("ac3", "eng", false),
                ("dts", "ger", false),
                ("aac", "fre", false),
            ],
        );
        let tv = device(true);
        let on = list(&["en*", "fr"]);
        assert_eq!(audio_switch(&f, &tv, Some(2), &on), Playing);
        assert_eq!(audio_switch(&f, &tv, Some(4), &on), To(1));
        // A TV that lists everything works too.
        let all = list(&["en", "en*", "de", "fr"]);
        assert_eq!(audio_switch(&f, &tv, Some(4), &all), To(3));
    }

    #[test]
    fn a_list_that_makes_no_sense_needs_a_stream() {
        let (f, tv) = (three(), device(true));
        for odd in [list(&["en*", "fr"]), list(&["fr*", "en", "en"]), list(&[])] {
            assert_eq!(audio_switch(&f, &tv, Some(2), &odd), NeedsStream, "{odd:?}");
            // The track it plays anyway is never taken away.
            assert_eq!(audio_switch(&f, &tv, Some(1), &odd), Playing, "{odd:?}");
        }
        // The wrong track is on, or two are.
        assert_eq!(
            audio_switch(&f, &tv, Some(1), &list(&["en*", "fr*", "en"])),
            To(0)
        );
    }

    #[test]
    fn languages_match_across_codes_and_unknown_ones_never_block() {
        for (a, b) in [
            ("ger", "de"),
            ("deu", "de"),
            ("chi", "zh"),
            ("por", "pt-BR"),
        ] {
            assert!(may_be_same_language(a, b), "{a} {b}");
        }
        for (a, b) in [("", "en"), ("und", "en"), ("tlh", "en"), ("eng", "")] {
            assert!(may_be_same_language(a, b), "{a} {b}");
        }
        assert!(!may_be_same_language("eng", "fr"));
    }

    #[test]
    fn a_track_in_a_separate_file_needs_a_stream() {
        let mut f = three();
        f.streams[1].is_external = true;
        assert!(!file_offers(&f, &device(true), Some(2)));
        assert_eq!(
            audio_switch(&f, &device(true), Some(2), &list(&["en*", "en"])),
            NeedsStream
        );
    }
}
