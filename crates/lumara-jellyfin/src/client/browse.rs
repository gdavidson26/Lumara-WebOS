//! Browsing: the `/Items` query behind every grid (library, genre, studio,
//! person pages), the filter values a library offers, and a title's extras.
//!
//! The query builder is a pure function so the mapping from Lumara's
//! [`ItemQuery`] to Jellyfin's parameters is unit-tested without a server.

use lumara_core::CoreResult;
use lumara_core::http::Transport;
use lumara_core::model::{FilterOptions, ItemKind, ItemQuery, MediaItem, SortOrder};
use serde::Deserialize;

use super::JellyfinClient;
use super::manage::id;
use crate::dto::BaseItemDto;
use crate::map;

/// Jellyfin's `/Items` parameters for `query`, apart from the common ones
/// (user, fields, images) the caller adds. Empty values are dropped by the
/// URL builder, so unset filters simply don't appear.
pub(super) fn items_query(query: &ItemQuery) -> Vec<(&'static str, String)> {
    let kinds: Vec<&str> = query
        .kinds
        .iter()
        .filter_map(|k| map::kind_name(*k))
        .collect();
    // Each order lists its natural direction; the title is a tie-breaker so
    // pages stay stable (otherwise equal dates could swap between pages).
    let (sort_by, natural) = match query.sort {
        SortOrder::Title => ("SortName", "Ascending"),
        SortOrder::DateAdded => ("DateCreated,SortName", "Descending"),
        SortOrder::ReleaseDate => ("PremiereDate,ProductionYear,SortName", "Descending"),
        SortOrder::Rating => ("CommunityRating,SortName", "Descending"),
        SortOrder::Runtime => ("Runtime,SortName", "Descending"),
        SortOrder::DatePlayed => ("DatePlayed,SortName", "Descending"),
        SortOrder::Random => ("Random", "Ascending"),
    };
    let first = match (natural, query.reverse) {
        ("Ascending", false) | ("Descending", true) => "Ascending",
        _ => "Descending",
    };
    // One direction per sort key: the first key gets the chosen direction,
    // the tie-breakers stay A–Z.
    let order = sort_by
        .split(',')
        .enumerate()
        .map(|(i, _)| if i == 0 { first } else { "Ascending" })
        .collect::<Vec<_>>()
        .join(",");

    let mut filters = Vec::new();
    if query.favorites {
        filters.push("IsFavorite");
    }
    if query.resumable {
        filters.push("IsResumable");
    }
    // '#' = names starting with a digit or symbol: everything sorting before
    // "A". Letters filter on the sort name's first letter.
    let (starts, less_than) = match query.starts_with {
        Some('#') => (String::new(), "A".to_string()),
        Some(c) if c.is_alphabetic() => (c.to_uppercase().to_string(), String::new()),
        _ => (String::new(), String::new()),
    };

    vec![
        (
            "parentId",
            query.parent_id.as_deref().map(id).unwrap_or_default(),
        ),
        ("includeItemTypes", kinds.join(",")),
        ("searchTerm", query.search.clone().unwrap_or_default()),
        ("recursive", "true".into()),
        ("sortBy", sort_by.into()),
        ("sortOrder", order),
        ("startIndex", query.start.to_string()),
        ("limit", query.limit.max(1).to_string()),
        ("enableTotalRecordCount", "true".into()),
        // Item ids are hex; anything else is dropped so it can't change the
        // query.
        ("ids", super::manage::ids(&query.ids)),
        ("filters", filters.join(",")),
        (
            "isPlayed",
            query.played.map(|p| p.to_string()).unwrap_or_default(),
        ),
        // Genre and studio names are pipe-separated (names can contain
        // commas, e.g. "Action, Adventure"). A name containing a pipe would
        // split in two, so those are left out rather than mangled.
        ("genres", pipe_list(&query.genres)),
        ("studios", pipe_list(&query.studios)),
        (
            "years",
            query
                .years
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ),
        (
            "personIds",
            query.person_id.as_deref().map(id).unwrap_or_default(),
        ),
        (
            "artistIds",
            query.artist_id.as_deref().map(id).unwrap_or_default(),
        ),
        ("nameStartsWith", starts),
        ("nameLessThan", less_than),
    ]
}

fn pipe_list(names: &[String]) -> String {
    names
        .iter()
        .filter(|n| !n.contains('|') && !n.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("|")
}

/// `/Items/Filters` (still current in Jellyfin 12, despite the "legacy"
/// schema name): what a library can be filtered by.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct QueryFiltersLegacy {
    genres: Option<Vec<String>>,
    years: Option<Vec<i32>>,
}

/// One entry of `/Genres` or `/Years`. A year is named by its number.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Named {
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct NamedList {
    items: Vec<Named>,
}

impl<T: Transport> JellyfinClient<T> {
    /// The genres and years of one library, or of all of them (`parent_id`:
    /// `None`).
    pub(super) async fn filter_options_impl(
        &self,
        parent_id: Option<&str>,
        kinds: &[ItemKind],
    ) -> CoreResult<FilterOptions> {
        let kinds: Vec<&str> = kinds.iter().filter_map(|k| map::kind_name(*k)).collect();
        let Some(parent) = parent_id else {
            return self.all_filter_options(&kinds.join(",")).await;
        };
        let q = vec![
            ("userId", self.user_id()?),
            ("parentId", id(parent)),
            ("includeItemTypes", kinds.join(",")),
        ];
        let r: QueryFiltersLegacy = self.get("/Items/Filters", &q).await?;
        let mut genres = r.genres.unwrap_or_default();
        genres.sort_by_key(|g| g.to_lowercase());
        let mut years = r.years.unwrap_or_default();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        Ok(FilterOptions { genres, years })
    }

    /// `/Items/Filters` without a library answers with empty lists (seen on
    /// 12.4), so everything at once comes from the lists of genres and years.
    async fn all_filter_options(&self, kinds: &str) -> CoreResult<FilterOptions> {
        let q = vec![
            ("userId", self.user_id()?),
            ("includeItemTypes", kinds.to_string()),
            ("recursive", "true".to_string()),
            ("enableImages", "false".to_string()),
            ("enableUserData", "false".to_string()),
            ("enableTotalRecordCount", "false".to_string()),
        ];
        let genres: NamedList = self.get("/Genres", &q).await?;
        // Genres are still worth showing when the years don't come.
        let years: NamedList = self.get("/Years", &q).await.unwrap_or_default();
        let mut genres: Vec<String> = genres.items.into_iter().filter_map(|n| n.name).collect();
        genres.sort_by_key(|g| g.to_lowercase());
        let mut years: Vec<i32> = years
            .items
            .into_iter()
            .filter_map(|n| n.name?.parse().ok())
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        Ok(FilterOptions { genres, years })
    }

    /// An album's tracks in disc and track order.
    pub(super) async fn album_tracks_impl(&self, album_id: &str) -> CoreResult<Vec<MediaItem>> {
        let mut q = self.common_list_query(self.user_id()?);
        q.extend([
            ("parentId", id(album_id)),
            ("includeItemTypes", "Audio".to_string()),
            ("recursive", "true".to_string()),
            (
                "sortBy",
                "ParentIndexNumber,IndexNumber,SortName".to_string(),
            ),
            ("sortOrder", "Ascending".to_string()),
        ]);
        self.list("/Items", &q).await
    }

    /// Special features first, then local trailers (the official web client
    /// shows them in the same order).
    pub(super) async fn extras_impl(&self, item_id: &str) -> CoreResult<Vec<MediaItem>> {
        let q = [("userId", self.user_id()?)];
        let item = id(item_id);
        // Both endpoints return a bare array, not an ItemsResult.
        let features: Vec<BaseItemDto> = self
            .get(&format!("/Items/{item}/SpecialFeatures"), &q)
            .await
            .unwrap_or_default();
        let trailers: Vec<BaseItemDto> = self
            .get(&format!("/Items/{item}/LocalTrailers"), &q)
            .await
            .unwrap_or_default();
        Ok(features
            .iter()
            .chain(trailers.iter())
            .map(map::media_item)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(q: &'a [(&'static str, String)], key: &str) -> &'a str {
        q.iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }

    #[test]
    fn default_query_is_title_ascending_without_filters() {
        let q = items_query(&ItemQuery::default());
        assert_eq!(get(&q, "sortBy"), "SortName");
        assert_eq!(get(&q, "sortOrder"), "Ascending");
        for key in ["filters", "isPlayed", "genres", "years", "nameStartsWith"] {
            assert_eq!(get(&q, key), "", "{key} should be unset");
        }
    }

    #[test]
    fn reverse_flips_only_the_first_key() {
        let q = items_query(&ItemQuery {
            sort: SortOrder::DateAdded,
            reverse: true,
            ..Default::default()
        });
        assert_eq!(get(&q, "sortBy"), "DateCreated,SortName");
        assert_eq!(get(&q, "sortOrder"), "Ascending,Ascending");
        let q = items_query(&ItemQuery {
            sort: SortOrder::Rating,
            ..Default::default()
        });
        assert_eq!(get(&q, "sortOrder"), "Descending,Ascending");
    }

    #[test]
    fn filters_map_to_jellyfin_parameters() {
        let q = items_query(&ItemQuery {
            favorites: true,
            resumable: true,
            played: Some(false),
            genres: vec!["Drama".into(), "Sci-Fi & Fantasy".into(), "Bad|Name".into()],
            years: vec![1999, 1998],
            studios: vec!["A24".into()],
            person_id: Some("abc123".into()),
            starts_with: Some('m'),
            ..Default::default()
        });
        assert_eq!(get(&q, "filters"), "IsFavorite,IsResumable");
        assert_eq!(get(&q, "isPlayed"), "false");
        assert_eq!(get(&q, "genres"), "Drama|Sci-Fi & Fantasy");
        assert_eq!(get(&q, "years"), "1999,1998");
        assert_eq!(get(&q, "studios"), "A24");
        assert_eq!(get(&q, "personIds"), "abc123");
        assert_eq!(get(&q, "nameStartsWith"), "M");
        assert_eq!(get(&q, "nameLessThan"), "");
    }

    #[test]
    fn hash_means_before_a() {
        let q = items_query(&ItemQuery {
            starts_with: Some('#'),
            ..Default::default()
        });
        assert_eq!(get(&q, "nameStartsWith"), "");
        assert_eq!(get(&q, "nameLessThan"), "A");
    }

    #[test]
    fn person_and_parent_ids_are_sanitised() {
        let q = items_query(&ItemQuery {
            parent_id: Some("lib&x=1".into()),
            person_id: Some("p/../q".into()),
            ..Default::default()
        });
        assert!(!get(&q, "parentId").contains('&'));
        assert!(!get(&q, "personIds").contains('/'));
    }
}
