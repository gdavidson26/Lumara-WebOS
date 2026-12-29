//! Managing what's on the server: favorites, collections, playlists, and the
//! admin tools for a title (identify, refresh, edit details, delete).
//!
//! What a person may do comes from their server account ([`UserPolicy`]) and,
//! for deleting, from the server's per-item answer (`MediaItem::can_delete`).
//! The UI only offers actions the account allows, and the server checks again
//! on every call, so a hidden button is a convenience, never the protection.

use serde::{Deserialize, Serialize};

use crate::model::MediaItem;

/// What the signed-in account is allowed to manage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UserPolicy {
    /// Server administrator: identify, refresh and edit details, and manage
    /// everything below.
    pub is_admin: bool,
    /// May create collections and change what's in them.
    pub manage_collections: bool,
    /// May delete media (the server still decides per item).
    pub delete_content: bool,
    /// May search for and download subtitles.
    pub manage_subtitles: bool,
    /// May watch live TV.
    pub live_tv: bool,
    /// May schedule and delete recordings.
    pub record: bool,
}

impl UserPolicy {
    /// Collections can be changed by admins or accounts allowed to.
    pub fn can_manage_collections(&self) -> bool {
        self.is_admin || self.manage_collections
    }
}

/// One entry of a playlist. The entry id is what removes it (the same title
/// can be in a playlist twice).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    /// The playlist's own id for this entry.
    pub entry_id: String,
    /// The title.
    pub item: MediaItem,
}

/// A possible match for a title from the server's metadata providers
/// (Identify). `raw` is the provider's answer exactly as the server sent it;
/// applying a match sends it back unchanged so nothing is lost on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMatch {
    /// Title as the provider knows it.
    pub name: String,
    /// Release year.
    pub year: Option<i32>,
    /// Which provider found it (e.g. "TheMovieDb").
    pub provider: String,
    /// Short summary, if the provider gave one.
    pub overview: Option<String>,
    /// Provider ids, e.g. ("Tmdb", "603"), for telling similar matches apart.
    pub ids: Vec<(String, String)>,
    /// Poster address on the user's own server, when the Companion plugin
    /// could proxy the provider's image (TMDB, TheTVDB). Never the provider's
    /// own address: devices don't contact third parties.
    pub image: Option<String>,
    /// The server's JSON for this match, sent back to apply it.
    pub raw: String,
}

/// The editable details of a title (Edit details). Fields left as they are
/// stay untouched on the server: Lumara patches only these on the server's
/// own copy of the item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MetadataEdit {
    /// Title.
    pub name: String,
    /// Original title (e.g. in another language).
    pub original_title: String,
    /// Title used for sorting ("Matrix, The").
    pub sort_name: String,
    /// Summary.
    pub overview: String,
    /// Release year.
    pub year: Option<i32>,
    /// Content rating, e.g. "PG-13".
    pub official_rating: String,
    /// Community rating out of 10.
    pub community_rating: Option<f32>,
    /// Genres.
    pub genres: Vec<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// Locks the details so metadata refreshes don't overwrite the edit.
    pub lock_data: bool,
}

/// Splits a comma-separated list typed into a field ("Drama, Crime") into
/// tidy entries, dropping blanks and duplicates (case-insensitive).
pub fn split_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',') {
        let p = part.trim();
        if !p.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(p)) {
            out.push(p.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_split_cleanly() {
        assert_eq!(
            split_list(" Drama, crime ,, Drama , Thriller"),
            vec!["Drama", "crime", "Thriller"]
        );
        assert!(split_list(" , ").is_empty());
    }

    #[test]
    fn collection_permission() {
        assert!(!UserPolicy::default().can_manage_collections());
        assert!(
            UserPolicy {
                manage_collections: true,
                ..Default::default()
            }
            .can_manage_collections()
        );
        assert!(
            UserPolicy {
                is_admin: true,
                ..Default::default()
            }
            .can_manage_collections()
        );
    }
}
