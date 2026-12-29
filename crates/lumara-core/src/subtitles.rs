//! Subtitles the server can fetch from its subtitle providers (OpenSubtitles
//! and the like). The server searches and downloads; a device never contacts a
//! provider itself.

/// One result of a search.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoteSubtitle {
    /// The server's id for it, sent back to download it.
    pub id: String,
    /// The release it was made for, usually a file name.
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
}

/// The most results worth showing: past these nobody scrolls with a remote.
const MOST: usize = 30;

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
    fn long_lists_are_cut() {
        let many = (0..100).map(|i| sub(&i.to_string(), false, false, i));
        assert_eq!(ranked(many.collect()).len(), MOST);
    }
}
