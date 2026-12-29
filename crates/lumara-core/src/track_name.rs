//! What a sound or subtitle track is called in the player's menus.
//!
//! Jellyfin joins everything it knows into one line, the title the file gives
//! first: "SDH SRT - English - Hearing Impaired - SUBRIP". From a sofa only
//! the language matters, so that becomes the name and the rest a quieter line
//! under it. The order comes from `MediaStream.DisplayTitle`:
//! <https://github.com/jellyfin/jellyfin/blob/master/MediaBrowser.Model/Entities/MediaStream.cs>

use crate::playback::{MediaStream, StreamKind};

/// Marks the menus show in their own words, or not at all.
const FLAGS: [&str; 3] = ["Default", "Forced", "External"];
/// The server's mark for subtitles that describe sounds too.
const HEARING: &str = "Hearing Impaired";

/// A track's name and what else is worth knowing about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackName {
    /// The language where it's known, else the title the file gives.
    pub name: String,
    /// "Hearing impaired", "SRT", "Dolby Digital+", "5.1"...
    pub detail: Vec<String>,
}

impl TrackName {
    /// Everything in one line, for notes and screen readers.
    pub fn line(&self) -> String {
        let mut all = vec![self.name.clone()];
        all.extend(self.detail.iter().cloned());
        all.join(" · ")
    }
}

/// A subtitle format as people know it.
fn format_name(codec: &str) -> String {
    match codec {
        "subrip" => "SRT".into(),
        "pgssub" | "hdmv_pgs_subtitle" => "PGS".into(),
        "dvdsub" | "dvd_subtitle" => "DVD".into(),
        "dvbsub" | "dvb_subtitle" => "DVB".into(),
        "webvtt" => "VTT".into(),
        // MP4's own text subtitles have no name anyone would know.
        "mov_text" => String::new(),
        other => other.to_uppercase(),
    }
}

/// `title` without the words said elsewhere on the line.
fn without(title: &str, said: &[&str]) -> String {
    title
        .split_whitespace()
        .filter(|word| {
            let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
            !said.iter().any(|s| s.eq_ignore_ascii_case(bare))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether part of a sound track's description is its format or speakers
/// ("Dolby TrueHD + Dolby Atmos", "7.1", "Stereo") rather than its language.
fn is_sound_format(part: &str, codec: &str) -> bool {
    const FORMATS: [&str; 14] = [
        "dolby", "dts", "truehd", "atmos", "aac", "ac3", "eac3", "flac", "alac", "opus", "vorbis",
        "mp3", "mp2", "pcm",
    ];
    let low = part.to_lowercase();
    low.starts_with(|c: char| c.is_ascii_digit())
        || matches!(low.as_str(), "mono" | "stereo")
        || low == codec.to_lowercase()
        || FORMATS.iter().any(|f| low.starts_with(f))
}

impl MediaStream {
    /// The track's name, split into what to read first and the rest.
    pub fn track_name(&self) -> TrackName {
        let shown = self.display_title.trim();
        let own = self.title.as_deref().unwrap_or("").trim();
        let (mut own, rest) = match shown.strip_prefix(own) {
            Some(rest) => (own.to_string(), rest),
            None => (String::new(), shown),
        };
        let subtitle = self.kind == StreamKind::Subtitle;
        let mut hearing = false;
        let mut parts: Vec<String> = Vec::new();
        for part in rest.split(" - ").map(str::trim) {
            if part.eq_ignore_ascii_case(HEARING) {
                hearing = true;
            } else if !part.is_empty()
                && !FLAGS.iter().any(|f| f.eq_ignore_ascii_case(part))
                && !(subtitle && part.eq_ignore_ascii_case(&self.codec))
            {
                parts.push(part.to_string());
            }
        }

        // The server leaves the language out when the file's title says it.
        // For sound, format and speakers come after it.
        // The server leaves out whatever the title says already, the language or
        // the "7.1" alike, so only what the first part says tells them apart.
        let has_language = own.is_empty()
            || self.language.is_some()
                && parts
                    .first()
                    .is_some_and(|p| subtitle || !is_sound_format(p, &self.codec));
        let language = (has_language && !parts.is_empty()).then(|| parts.remove(0));

        let format = if subtitle {
            format_name(&self.codec)
        } else {
            String::new()
        };
        if subtitle && !own.is_empty() {
            let mut said = vec![format.as_str(), self.codec.as_str()];
            if hearing {
                said.extend(["SDH", "CC"]);
            }
            let shorter = without(&own, &said);
            // Never down to nothing when it's all there is to go by.
            if !shorter.is_empty() || language.is_some() {
                own = shorter;
            }
        }

        let mut detail = Vec::new();
        let name = match language {
            Some(l) => {
                if !own.is_empty() && !own.eq_ignore_ascii_case(&l) {
                    detail.push(own);
                }
                l
            }
            None if !own.is_empty() => own,
            None => match &self.language {
                Some(code) => code.clone(),
                None if !format.is_empty() => format.clone(),
                None => self.codec.to_uppercase(),
            },
        };
        if hearing {
            // The server's own words, in the case the menus use.
            detail.push("Hearing impaired".into());
        }
        detail.append(&mut parts);
        if !format.is_empty() && !name.eq_ignore_ascii_case(&format) {
            detail.push(format);
        }
        TrackName { name, detail }
    }

    /// The whole name in one line.
    pub fn label(&self) -> String {
        self.track_name().line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(kind: &str, codec: &str, language: &str, title: &str, shown: &str) -> String {
        let track: MediaStream = serde_json::from_value(serde_json::json!({
            "index": 1, "kind": kind, "codec": codec,
            "language": (!language.is_empty()).then_some(language),
            "title": (!title.is_empty()).then_some(title),
            "display_title": shown, "channels": null, "width": null, "height": null,
            "bit_depth": null, "frame_rate": null, "profile": null, "range": "Sdr",
            "is_default": false, "is_forced": false, "is_external": false,
            "is_text": true, "delivery_url": null
        }))
        .unwrap();
        track.label()
    }

    #[test]
    fn subtitles_lead_with_the_language() {
        let sub = |codec, language, title, shown| named("Subtitle", codec, language, title, shown);
        // The first three are from a real film.
        assert_eq!(
            sub(
                "subrip",
                "eng",
                "SDH SRT",
                "SDH SRT - English - Hearing Impaired - SUBRIP"
            ),
            "English · Hearing impaired · SRT"
        );
        assert_eq!(
            sub(
                "pgssub",
                "eng",
                "SDH PGS",
                "SDH PGS - English - Hearing Impaired - Default - PGSSUB"
            ),
            "English · Hearing impaired · PGS"
        );
        assert_eq!(
            sub("subrip", "ara", "iTunes", "iTunes - Arabic - SUBRIP"),
            "Arabic · iTunes · SRT"
        );
        assert_eq!(
            sub("subrip", "eng", "", "English - SUBRIP"),
            "English · SRT"
        );
        // The language is in the file's own title, so the server left it out.
        assert_eq!(
            sub("ass", "eng", "English (Signs)", "English (Signs) - ASS"),
            "English (Signs) · ASS"
        );
        assert_eq!(
            sub(
                "subrip",
                "eng",
                "English [SDH]",
                "English [SDH] - Hearing Impaired - SUBRIP"
            ),
            "English · Hearing impaired · SRT"
        );
    }

    #[test]
    fn sound_keeps_its_format_and_speakers() {
        let audio = |language, title, shown| named("Audio", "eac3", language, title, shown);
        assert_eq!(
            audio("eng", "", "English - Dolby Digital+ - 7.1 - Default"),
            "English · Dolby Digital+ · 7.1"
        );
        assert_eq!(
            audio(
                "eng",
                "Director's commentary",
                "Director's commentary - English - AAC - Stereo"
            ),
            "English · Director's commentary · AAC · Stereo"
        );
        // A real film: its title says "7.1", so the server doesn't.
        assert_eq!(
            audio(
                "eng",
                "Anglais TrueHD Atmos 7.1",
                "Anglais TrueHD Atmos 7.1 - English - Dolby TrueHD + Dolby Atmos - Default"
            ),
            "English · Anglais TrueHD Atmos 7.1 · Dolby TrueHD + Dolby Atmos"
        );
        assert_eq!(
            audio("eng", "English Stereo", "English Stereo - AAC"),
            "English Stereo · AAC"
        );
    }

    #[test]
    fn little_to_go_by_still_gives_a_name() {
        assert_eq!(named("Audio", "aac", "", "", ""), "AAC");
        assert_eq!(named("Subtitle", "subrip", "fre", "", ""), "fre · SRT");
        assert_eq!(named("Subtitle", "subrip", "", "", "SUBRIP"), "SRT");
        assert_eq!(
            named("Subtitle", "subrip", "", "SRT", "SRT - SUBRIP"),
            "SRT"
        );
        assert_eq!(
            named("Subtitle", "subrip", "spa", "", "Spanish"),
            "Spanish · SRT"
        );
    }
}
