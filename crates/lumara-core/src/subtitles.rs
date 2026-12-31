//! Subtitles the server can fetch: from its own subtitle providers
//! (OpenSubtitles and the like), or through Bazarr, which the Companion plugin
//! asks. The server searches and downloads; a device never contacts a provider
//! itself.

use serde::Deserialize;

/// Who found a subtitle file, and so who has to download it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubtitleSource {
    /// One of the server's own subtitle plugins.
    #[default]
    Server,
    /// Bazarr, through the Companion plugin.
    Bazarr,
}

/// One result of a search.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoteSubtitle {
    /// The server's id for it, sent back to download it.
    pub id: String,
    /// The release it was made for, usually a file name. Empty when unknown.
    pub name: String,
    /// Which provider has it.
    pub provider: String,
    /// How often it was downloaded, where the provider says.
    pub downloads: Option<u64>,
    /// Made for exactly this file, so its timing fits.
    pub exact: bool,
    /// Only the lines in another language.
    pub forced: bool,
    /// Describes sounds as well, for people who can't hear them.
    pub hearing_impaired: bool,
    /// Translated by a machine.
    pub machine: bool,
    /// Its language, where the answer says ("en", "pt-BR"). The server's own
    /// search is for one language and doesn't repeat it.
    pub language: String,
    /// How well it fits, 0 to 100, where that's known.
    pub score: Option<u8>,
    /// Who found it.
    pub source: SubtitleSource,
}

/// Why Bazarr couldn't search for a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BazarrProblem {
    /// Radarr or Sonarr, where Bazarr gets its titles from, doesn't have it.
    NotInArr,
    /// Radarr or Sonarr has another file of it.
    OtherFile,
    /// Bazarr doesn't have the title yet.
    NotInBazarr,
    /// The title has no language profile there.
    NoProfile,
    /// Bazarr can't find the file.
    FileMissing,
    /// No provider is on, or they're all resting.
    Providers,
    /// The providers took too long.
    Slow,
    /// Anything else, including reasons a newer plugin knows.
    #[serde(other)]
    Failed,
}

/// Where Bazarr's search for a title stands.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BazarrSearch {
    /// Still looking: ask again.
    pub searching: bool,
    /// What it found, best first, in every language it looks for.
    pub items: Vec<BazarrHit>,
    /// Why it couldn't search.
    pub problem: Option<BazarrProblem>,
}

/// One of Bazarr's results, as the plugin sends it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct BazarrHit {
    /// The plugin's id for it.
    pub id: String,
    /// The release it was made for; empty when the provider doesn't say.
    pub name: String,
    /// Bazarr's name for the provider.
    pub provider: String,
    /// Language code.
    pub language: String,
    /// How well it fits, 0 to 100.
    pub score: u8,
    /// Made for exactly this file.
    pub exact: bool,
    /// Only the lines in another language.
    pub forced: bool,
    /// Describes sounds as well.
    pub hearing_impaired: bool,
}

impl From<BazarrHit> for RemoteSubtitle {
    fn from(h: BazarrHit) -> Self {
        Self {
            id: h.id,
            name: h.name,
            provider: h.provider,
            exact: h.exact,
            forced: h.forced,
            hearing_impaired: h.hearing_impaired,
            language: h.language,
            score: Some(h.score.min(100)),
            source: SubtitleSource::Bazarr,
            ..Self::default()
        }
    }
}

/// How a download through Bazarr is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FetchState {
    /// Not there yet: ask again.
    Working,
    /// Saved, and the server is looking at the title again.
    Done,
    /// It didn't work.
    #[serde(other)]
    Failed,
}

/// The plugin's answer about a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BazarrFetch {
    /// How it's going.
    pub state: FetchState,
}

/// The most results worth showing: past these nobody scrolls with a remote.
pub const MOST: usize = 30;

/// Best first: made for this file, then people's translations before machine
/// ones, then what others downloaded most. Ones that can't be asked for (no
/// id) are left out.
pub fn ranked(mut list: Vec<RemoteSubtitle>) -> Vec<RemoteSubtitle> {
    list.retain(|s| !s.id.is_empty());
    list.sort_by_key(|s| {
        (
            !s.exact,
            s.machine,
            std::cmp::Reverse(s.downloads.unwrap_or(0)),
        )
    });
    list.truncate(MOST);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(id: &str, exact: bool, machine: bool, downloads: u64) -> RemoteSubtitle {
        RemoteSubtitle {
            id: id.into(),
            exact,
            machine,
            downloads: Some(downloads),
            ..Default::default()
        }
    }

    #[test]
    fn best_first() {
        let list = ranked(vec![
            sub("popular", false, false, 900),
            sub("robot", false, true, 5000),
            sub("fits", true, false, 3),
            sub("", true, false, 9000),
            sub("rare", false, false, 1),
        ]);
        let ids: Vec<_> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["fits", "popular", "rare", "robot"]);
    }

    #[test]
    fn reads_what_the_plugin_sends() {
        let s: BazarrSearch = serde_json::from_str(
            r#"{"Searching":false,"Problem":null,"Items":[
                {"Id":"a","Name":"","Provider":"podnapisi","Language":"pt-BR","Score":61,
                 "Exact":false,"Forced":true,"HearingImpaired":false}]}"#,
        )
        .unwrap();
        let r = RemoteSubtitle::from(s.items[0].clone());
        assert_eq!((r.provider.as_str(), r.score), ("podnapisi", Some(61)));
        assert_eq!(r.source, SubtitleSource::Bazarr);
        assert!(r.forced);

        let of = |p: &str| {
            serde_json::from_str::<BazarrSearch>(&format!(r#"{{"Problem":"{p}"}}"#))
                .unwrap()
                .problem
        };
        assert_eq!(of("no_profile"), Some(BazarrProblem::NoProfile));
        assert_eq!(of("not_in_arr"), Some(BazarrProblem::NotInArr));
        assert_eq!(of("from_a_newer_plugin"), Some(BazarrProblem::Failed));

        let f: BazarrFetch = serde_json::from_str(r#"{"State":"done"}"#).unwrap();
        assert_eq!(f.state, FetchState::Done);
    }

    #[test]
    fn long_lists_are_cut() {
        let many = (0..100).map(|i| sub(&i.to_string(), false, false, i));
        assert_eq!(ranked(many.collect()).len(), MOST);
    }
}
