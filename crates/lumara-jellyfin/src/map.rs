//! Translation from Jellyfin DTOs to Lumara's server-neutral model.

use std::collections::BTreeMap;

use lumara_core::model::{
    Chapter, Credit, EpisodeInfo, ImageKind, ImageRef, ItemKind, Library, LibraryKind, MediaItem,
    MusicInfo, UserState, Version,
};

use crate::dto::{BaseItemDto, BaseItemPerson};

/// 10,000,000 ticks per second (.NET `TimeSpan` ticks).
const TICKS_PER_SECOND: i64 = 10_000_000;

/// Maps Jellyfin's `Type` string to an [`ItemKind`].
pub fn item_kind(t: &str) -> ItemKind {
    match t {
        "Movie" => ItemKind::Movie,
        "Series" => ItemKind::Series,
        "Season" => ItemKind::Season,
        "Episode" => ItemKind::Episode,
        "MusicAlbum" => ItemKind::Album,
        "MusicArtist" => ItemKind::Artist,
        "Audio" => ItemKind::Track,
        "BoxSet" => ItemKind::Collection,
        "Playlist" => ItemKind::Playlist,
        "Person" => ItemKind::Person,
        "TvChannel" => ItemKind::Channel,
        "Program" | "LiveTvProgram" => ItemKind::Program,
        "Recording" => ItemKind::Recording,
        "Folder" | "CollectionFolder" | "UserView" => ItemKind::Folder,
        _ => ItemKind::Other,
    }
}

/// The Jellyfin `Type` name for an [`ItemKind`] (for `includeItemTypes`).
pub fn kind_name(k: ItemKind) -> Option<&'static str> {
    Some(match k {
        ItemKind::Movie => "Movie",
        ItemKind::Series => "Series",
        ItemKind::Season => "Season",
        ItemKind::Episode => "Episode",
        ItemKind::Album => "MusicAlbum",
        ItemKind::Artist => "MusicArtist",
        ItemKind::Track => "Audio",
        ItemKind::Collection => "BoxSet",
        ItemKind::Playlist => "Playlist",
        ItemKind::Person => "Person",
        ItemKind::Channel => "TvChannel",
        ItemKind::Program => "Program",
        ItemKind::Recording => "Recording",
        ItemKind::Folder | ItemKind::Other => return None,
    })
}

/// Maps a library's `CollectionType`.
pub fn library_kind(collection_type: Option<&str>) -> LibraryKind {
    match collection_type {
        Some("movies") => LibraryKind::Movies,
        Some("tvshows") => LibraryKind::Shows,
        Some("music") => LibraryKind::Music,
        Some("boxsets") => LibraryKind::Collections,
        Some("homevideos") | Some("photos") => LibraryKind::HomeVideos,
        Some("livetv") => LibraryKind::LiveTv,
        _ => LibraryKind::Other,
    }
}

fn blurhash(
    hashes: &BTreeMap<String, BTreeMap<String, Option<String>>>,
    image_type: &str,
    tag: &str,
) -> Option<String> {
    hashes
        .get(image_type)
        .and_then(|m| m.get(tag))
        .cloned()
        .flatten()
}

fn image(
    item_id: &str,
    kind: ImageKind,
    image_type: &str,
    tag: &str,
    hashes: &BTreeMap<String, BTreeMap<String, Option<String>>>,
) -> ImageRef {
    ImageRef {
        item_id: item_id.to_string(),
        kind,
        tag: tag.to_string(),
        blurhash: blurhash(hashes, image_type, tag),
    }
}

/// Album, artists and track number for albums and tracks; `None` otherwise.
fn music_info(kind: ItemKind, d: &BaseItemDto) -> Option<MusicInfo> {
    if !matches!(kind, ItemKind::Album | ItemKind::Track) {
        return None;
    }
    // Albums credit their album artists; tracks their own (featured) artists,
    // falling back to the album artists.
    let source = if kind == ItemKind::Album || d.artist_items.is_empty() {
        &d.album_artists
    } else {
        &d.artist_items
    };
    Some(MusicInfo {
        album_id: d.album_id.clone(),
        album: d.album.clone(),
        artists: source
            .iter()
            .filter(|a| !a.id.is_empty())
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect(),
        track: (kind == ItemKind::Track)
            .then_some(d.index_number)
            .flatten(),
        disc: (kind == ItemKind::Track)
            .then_some(d.parent_index_number)
            .flatten(),
        // 10,000,000 ticks per second.
        seconds: d
            .run_time_ticks
            .filter(|t| *t > 0)
            .map(|t| (t / 10_000_000) as u32),
    })
}

/// Converts an item. Images fall back to the parent's (an episode borrows its
/// series' backdrop and logo), which is how hero banners get a logo for
/// episodes too.
pub fn media_item(d: &BaseItemDto) -> MediaItem {
    let h = &d.image_blur_hashes;
    // Tracks rarely have art of their own; they show their album's cover.
    let primary = d
        .image_tags
        .get("Primary")
        .map(|t| image(&d.id, ImageKind::Primary, "Primary", t, h))
        .or_else(|| match (&d.album_id, &d.album_primary_image_tag) {
            (Some(aid), Some(t)) => Some(image(aid, ImageKind::Primary, "Primary", t, h)),
            _ => None,
        });
    let backdrop = d
        .backdrop_image_tags
        .first()
        .map(|t| image(&d.id, ImageKind::Backdrop, "Backdrop", t, h))
        .or_else(|| {
            match (
                &d.parent_backdrop_item_id,
                d.parent_backdrop_image_tags.first(),
            ) {
                (Some(pid), Some(t)) => Some(image(pid, ImageKind::Backdrop, "Backdrop", t, h)),
                _ => None,
            }
        });
    let logo = d
        .image_tags
        .get("Logo")
        .map(|t| image(&d.id, ImageKind::Logo, "Logo", t, h))
        .or_else(
            || match (&d.parent_logo_item_id, &d.parent_logo_image_tag) {
                (Some(pid), Some(t)) => Some(image(pid, ImageKind::Logo, "Logo", t, h)),
                _ => None,
            },
        );
    let thumb = d
        .image_tags
        .get("Thumb")
        .map(|t| image(&d.id, ImageKind::Thumb, "Thumb", t, h))
        .or_else(
            || match (&d.parent_thumb_item_id, &d.parent_thumb_image_tag) {
                (Some(pid), Some(t)) => Some(image(pid, ImageKind::Thumb, "Thumb", t, h)),
                _ => None,
            },
        );
    let series_primary = match (&d.series_id, &d.series_primary_image_tag) {
        (Some(sid), Some(t)) => Some(image(sid, ImageKind::Primary, "Primary", t, h)),
        _ => None,
    };
    let kind = item_kind(&d.kind);
    let episode = match (kind, &d.series_id) {
        (ItemKind::Episode, Some(sid)) => Some(EpisodeInfo {
            series_id: sid.clone(),
            series_name: d.series_name.clone().unwrap_or_default(),
            season: d.parent_index_number,
            episode: d.index_number,
            season_id: d.season_id.clone(),
        }),
        _ => None,
    };
    let user = d
        .user_data
        .as_ref()
        .map(|u| UserState {
            played: u.played,
            favorite: u.is_favorite,
            progress_percent: u.played_percentage.filter(|p| *p > 0.0),
            resume_seconds: u
                .playback_position_ticks
                .filter(|t| *t > 0)
                .map(|t| (t / TICKS_PER_SECOND) as u64),
            unplayed_count: u.unplayed_item_count,
        })
        .unwrap_or_default();

    MediaItem {
        can_delete: d.can_delete.unwrap_or(false),
        id: d.id.clone(),
        kind,
        title: d.name.clone(),
        year: d.production_year,
        overview: d.overview.clone().filter(|o| !o.trim().is_empty()),
        tagline: d.taglines.first().cloned(),
        official_rating: d.official_rating.clone(),
        community_rating: d.community_rating,
        critic_rating: d.critic_rating,
        runtime_minutes: d
            .run_time_ticks
            .filter(|t| *t > 0)
            .map(|t| (t / TICKS_PER_SECOND / 60) as u32),
        genres: d.genres.clone(),
        primary,
        backdrop,
        logo,
        thumb,
        series_primary,
        episode,
        user,
        people: credits(&d.people),
        child_count: d.child_count,
        streams: d
            .media_streams
            .iter()
            .map(crate::client::playback::stream)
            .collect(),
        width: d.width.filter(|w| *w > 0),
        height: d.height.filter(|h| *h > 0),
        external: lumara_core::model::ExternalIds {
            imdb: provider(&d.provider_ids, "Imdb"),
            tmdb: provider(&d.provider_ids, "Tmdb"),
            tvdb: provider(&d.provider_ids, "Tvdb"),
        },
        premiere: d
            .premiere_date
            .as_deref()
            .and_then(|p| p.get(..10))
            .map(str::to_string),
        studios: d
            .studios
            .iter()
            .map(|s| s.name.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        tags: d
            .tags
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        file_size: d
            .media_sources
            .first()
            .and_then(|m| m.size)
            .filter(|s| *s > 0),
        end_date: d
            .end_date
            .as_deref()
            .and_then(|p| p.get(..10))
            .map(str::to_string),
        music: music_info(kind, d),
        chapters: d
            .chapters
            .iter()
            .enumerate()
            .map(|(i, c)| Chapter {
                // 10,000,000 ticks per second.
                start: c.start_position_ticks.max(0) as f64 / 10_000_000.0,
                name: c
                    .name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("Chapter {}", i + 1)),
                image: c.image_tag.as_ref().map(|t| ImageRef {
                    item_id: d.id.clone(),
                    kind: ImageKind::Chapter(i as u32),
                    tag: t.clone(),
                    blurhash: None,
                }),
            })
            .collect(),
        // Only worth listing when there's a choice.
        versions: if d.media_sources.len() > 1 {
            d.media_sources
                .iter()
                .map(|m| Version {
                    id: m.id.clone(),
                    name: m.name.clone().unwrap_or_default(),
                    size: m.size.filter(|s| *s > 0),
                    height: m
                        .media_streams
                        .iter()
                        .find(|s| s.kind == "Video")
                        .and_then(|s| s.height),
                })
                .collect()
        } else {
            Vec::new()
        },
        places: d
            .production_locations
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect(),
    }
}

/// A provider id by name, case-insensitively (servers write "Imdb" or "IMDB").
fn provider(ids: &BTreeMap<String, String>, name: &str) -> Option<String> {
    ids.iter()
        .find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.trim().is_empty())
        .map(|(_, v)| v.trim().to_string())
}

/// The cast and crew, one entry a person: someone who wrote and directed is
/// listed once, with both jobs, instead of twice in the same row.
fn credits(people: &[BaseItemPerson]) -> Vec<Credit> {
    let mut out: Vec<Credit> = Vec::with_capacity(people.len());
    for p in people {
        let c = credit(p);
        let Some(had) = out.iter_mut().find(|o| o.id == c.id) else {
            out.push(c);
            continue;
        };
        // Also a regular: no longer a surprise to hide.
        had.guest &= c.guest;
        match (&mut had.role, c.role) {
            (Some(a), Some(b)) if !a.split(", ").any(|r| r == b) => {
                a.push_str(", ");
                a.push_str(&b);
            }
            (a @ None, b) => *a = b,
            _ => {}
        }
    }
    out
}

fn credit(p: &BaseItemPerson) -> Credit {
    Credit {
        guest: p.kind.as_deref() == Some("GuestStar"),
        id: p.id.clone(),
        name: p.name.clone(),
        role: p
            .role
            .clone()
            .filter(|r| !r.is_empty())
            .or_else(|| p.kind.clone()),
        image: p.primary_image_tag.as_ref().map(|t| {
            image(
                &p.id,
                ImageKind::Primary,
                "Primary",
                t,
                &p.image_blur_hashes,
            )
        }),
    }
}

/// Converts a user view into a [`Library`].
pub fn library(d: &BaseItemDto) -> Library {
    Library {
        id: d.id.clone(),
        name: d.name.clone(),
        kind: library_kind(d.collection_type.as_deref()),
        image: d.image_tags.get("Primary").map(|t| {
            image(
                &d.id,
                ImageKind::Primary,
                "Primary",
                t,
                &d.image_blur_hashes,
            )
        }),
    }
}

/// Parses "10.11.3" / "12.2.0" and checks it's at least 10.11.
pub fn version_supported(v: &str) -> bool {
    let mut parts = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    major > 10 || (major == 10 && minor >= 11)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_entry_a_person_with_every_job() {
        let json = r#"{"Id":"m1","Name":"Film","Type":"Movie","People":[
            {"Id":"a","Name":"Ann","Role":"Mara","Type":"GuestStar"},
            {"Id":"b","Name":"Bo","Type":"Director"},
            {"Id":"b","Name":"Bo","Type":"Writer"},
            {"Id":"b","Name":"Bo","Type":"Writer"},
            {"Id":"a","Name":"Ann","Role":"Ada","Type":"Actor"}]}"#;
        let d: BaseItemDto = serde_json::from_str(json).unwrap();
        let got: Vec<_> = credits(&d.people)
            .into_iter()
            .map(|c| (c.id, c.role.unwrap_or_default(), c.guest))
            .collect();
        assert_eq!(
            got,
            [
                ("a".to_string(), "Mara, Ada".to_string(), false),
                ("b".to_string(), "Director, Writer".to_string(), false)
            ]
        );
    }

    #[test]
    fn episode_borrows_series_images_and_blurhash() {
        let json = r#"{
            "Id":"ep1","Name":"Pilot","Type":"Episode","SeriesId":"s1","SeriesName":"Show",
            "IndexNumber":1,"ParentIndexNumber":2,"RunTimeTicks":27000000000,
            "ImageTags":{"Primary":"p1"},
            "ParentBackdropItemId":"s1","ParentBackdropImageTags":["b1"],
            "ParentLogoItemId":"s1","ParentLogoImageTag":"l1",
            "SeriesPrimaryImageTag":"sp",
            "ImageBlurHashes":{"Primary":{"p1":"LEHV6nWB2yk8"},"Backdrop":{"b1":"L00000fQ"}},
            "UserData":{"Played":false,"PlayedPercentage":42.5,"PlaybackPositionTicks":12000000000}
        }"#;
        let d: BaseItemDto = serde_json::from_str(json).unwrap();
        let m = media_item(&d);
        assert_eq!(m.kind, ItemKind::Episode);
        assert_eq!(m.runtime_minutes, Some(45));
        assert_eq!(
            m.primary.as_ref().and_then(|i| i.blurhash.as_deref()),
            Some("LEHV6nWB2yk8")
        );
        assert_eq!(m.backdrop.as_ref().map(|i| i.item_id.as_str()), Some("s1"));
        assert_eq!(
            m.backdrop.as_ref().and_then(|i| i.blurhash.as_deref()),
            Some("L00000fQ")
        );
        assert_eq!(m.logo.as_ref().map(|i| i.tag.as_str()), Some("l1"));
        assert_eq!(
            m.series_primary.as_ref().map(|i| i.item_id.as_str()),
            Some("s1")
        );
        assert_eq!(
            m.episode.as_ref().map(|e| (e.season, e.episode)),
            Some((Some(2), Some(1)))
        );
        assert_eq!(m.user.resume_seconds, Some(1200));
    }

    #[test]
    fn unknown_fields_and_types_are_tolerated() {
        let d: BaseItemDto =
            serde_json::from_str(r#"{"Id":"x","Name":"y","Type":"FutureThing","Brand":"New"}"#)
                .unwrap();
        assert_eq!(media_item(&d).kind, ItemKind::Other);
    }

    #[test]
    fn versions() {
        assert!(version_supported("10.11.0"));
        assert!(version_supported("12.2.0"));
        assert!(!version_supported("10.10.7"));
        assert!(!version_supported("garbage"));
    }
}
