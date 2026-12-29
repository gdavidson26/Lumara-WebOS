//! Managing the library for [`JellyfinClient`]: account permissions,
//! favorites, collections, playlists, similar titles, and the admin tools
//! (Identify, refresh, edit details, delete). Routes and bodies checked
//! against the Jellyfin 12.2 OpenAPI document.
//!
//! Editing details is a read-modify-write of the server's own item JSON: only
//! the fields in [`MetadataEdit`] are changed and everything else goes back
//! exactly as the server sent it, so Lumara never drops fields it doesn't
//! model. (`Trickplay` is removed first: Jellyfin 12.2 can't read its own
//! trickplay block back and answers 500.)

use lumara_core::http::{HttpRequest, Method, Transport};
use lumara_core::manage::{MetadataEdit, PlaylistEntry, RemoteMatch, UserPolicy};
use lumara_core::model::{ItemKind, MediaItem};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::{Value, json};

use super::JellyfinClient;
use crate::dto::ItemsResult;
use crate::map;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MeDto {
    #[serde(default)]
    policy: Option<PolicyDto>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct PolicyDto {
    is_administrator: bool,
    enable_collection_management: bool,
    enable_content_deletion: bool,
    enable_subtitle_management: bool,
    enable_live_tv_access: bool,
    enable_live_tv_management: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CreatedDto {
    id: String,
}

impl<T: Transport> JellyfinClient<T> {
    /// Sends a request that answers with no useful body (204/200).
    pub(super) async fn send_ok(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<String>,
    ) -> CoreResult<String> {
        let url = self.url(path, query)?;
        let mut req = match body {
            Some(b) => HttpRequest::post_json(url, b),
            None => HttpRequest::get(url),
        }
        .header("Authorization", &self.auth_header(None));
        req.method = method;
        let resp = self.http.send(req).await?;
        match resp.status {
            200..=299 => Ok(resp.body),
            s @ (401 | 403) => Err(self.refused(s)),
            s => Err(CoreError::Http { status: s }),
        }
    }

    /// Approves a Quick Connect code shown on another device, signing that
    /// device in as this account. Only digits are sent (codes are numeric),
    /// so typed text can't change the request.
    pub(super) async fn quick_connect_authorize_impl(&self, code: &str) -> CoreResult<()> {
        let code: String = code.chars().filter(char::is_ascii_digit).collect();
        if code.is_empty() {
            return Err(CoreError::Http { status: 400 });
        }
        let q = [("code", code), ("userId", self.user_id()?)];
        self.send_ok(
            Method::Post,
            "/QuickConnect/Authorize",
            &q,
            Some(String::new()),
        )
        .await
        .map(|_| ())
    }

    /// A user-scoped `/Items` list with the usual card fields.
    async fn item_list(&self, extra: &[(&'static str, String)]) -> CoreResult<Vec<MediaItem>> {
        let mut q = self.common_list_query(self.user_id()?);
        q.extend(extra.iter().cloned());
        let r: ItemsResult = self.get("/Items", &q).await?;
        Ok(r.items.iter().map(map::media_item).collect())
    }

    pub(super) async fn user_policy_impl(&self) -> CoreResult<UserPolicy> {
        let me: MeDto = self.get("/Users/Me", &[]).await?;
        let p = me.policy.unwrap_or_default();
        Ok(UserPolicy {
            is_admin: p.is_administrator,
            manage_collections: p.enable_collection_management,
            delete_content: p.enable_content_deletion,
            manage_subtitles: p.enable_subtitle_management,
            live_tv: p.enable_live_tv_access || p.is_administrator,
            record: p.enable_live_tv_management || p.is_administrator,
        })
    }

    pub(super) async fn set_favorite_impl(&self, item_id: &str, favorite: bool) -> CoreResult<()> {
        let method = if favorite {
            Method::Post
        } else {
            Method::Delete
        };
        self.send_ok(
            method,
            &format!("/UserFavoriteItems/{}", id(item_id)),
            &[("userId", self.user_id()?)],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn collections_impl(&self) -> CoreResult<Vec<MediaItem>> {
        self.item_list(&[
            ("includeItemTypes", "BoxSet".into()),
            ("recursive", "true".into()),
            ("sortBy", "SortName".into()),
            ("sortOrder", "Ascending".into()),
        ])
        .await
    }

    pub(super) async fn item_collections_impl(&self, item_id: &str) -> CoreResult<Vec<MediaItem>> {
        let r: ItemsResult = self
            .get(
                &format!("/Items/{}/Collections", id(item_id)),
                &[("userId", self.user_id()?)],
            )
            .await?;
        Ok(r.items.iter().map(map::media_item).collect())
    }

    pub(super) async fn collection_items_impl(
        &self,
        collection_id: &str,
    ) -> CoreResult<Vec<MediaItem>> {
        // Box sets list their titles as children; release order reads best.
        self.item_list(&[
            ("parentId", id(collection_id)),
            ("sortBy", "PremiereDate,ProductionYear,SortName".into()),
            ("sortOrder", "Ascending".into()),
        ])
        .await
    }

    pub(super) async fn create_collection_impl(
        &self,
        name: &str,
        item_ids: &[String],
    ) -> CoreResult<String> {
        let body = self
            .send_ok(
                Method::Post,
                "/Collections",
                &[("name", name.trim().to_string()), ("ids", ids(item_ids))],
                None,
            )
            .await?;
        let created: CreatedDto =
            serde_json::from_str(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        Ok(created.id)
    }

    pub(super) async fn collection_change_impl(
        &self,
        collection_id: &str,
        item_ids: &[String],
        add: bool,
    ) -> CoreResult<()> {
        let method = if add { Method::Post } else { Method::Delete };
        self.send_ok(
            method,
            &format!("/Collections/{}/Items", id(collection_id)),
            &[("ids", ids(item_ids))],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn playlists_impl(&self) -> CoreResult<Vec<MediaItem>> {
        self.item_list(&[
            ("includeItemTypes", "Playlist".into()),
            ("recursive", "true".into()),
            ("sortBy", "SortName".into()),
            ("sortOrder", "Ascending".into()),
        ])
        .await
    }

    pub(super) async fn create_playlist_impl(
        &self,
        name: &str,
        item_ids: &[String],
    ) -> CoreResult<String> {
        let body = json!({
            "Name": name.trim(),
            "Ids": item_ids.iter().map(|i| id(i)).collect::<Vec<_>>(),
            "UserId": self.user_id()?,
        })
        .to_string();
        let resp = self
            .send_ok(Method::Post, "/Playlists", &[], Some(body))
            .await?;
        let created: CreatedDto =
            serde_json::from_str(&resp).map_err(|e| CoreError::Decode(e.to_string()))?;
        Ok(created.id)
    }

    pub(super) async fn add_to_playlist_impl(
        &self,
        playlist_id: &str,
        item_ids: &[String],
    ) -> CoreResult<()> {
        self.send_ok(
            Method::Post,
            &format!("/Playlists/{}/Items", id(playlist_id)),
            &[("ids", ids(item_ids)), ("userId", self.user_id()?)],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn playlist_entries_impl(
        &self,
        playlist_id: &str,
    ) -> CoreResult<Vec<PlaylistEntry>> {
        let mut q = self.common_list_query(self.user_id()?);
        q.retain(|(k, _)| *k != "fields");
        q.push((
            "fields",
            "Overview,Genres,PrimaryImageAspectRatio,Width,Height".into(),
        ));
        let r: ItemsResult = self
            .get(&format!("/Playlists/{}/Items", id(playlist_id)), &q)
            .await?;
        Ok(r.items
            .iter()
            .map(|d| PlaylistEntry {
                // Entries carry their own id; old servers without one fall
                // back to the item id (removing then works per title).
                entry_id: d.playlist_item_id.clone().unwrap_or_else(|| d.id.clone()),
                item: map::media_item(d),
            })
            .collect())
    }

    pub(super) async fn remove_from_playlist_impl(
        &self,
        playlist_id: &str,
        entry_ids: &[String],
    ) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            &format!("/Playlists/{}/Items", id(playlist_id)),
            &[("entryIds", ids(entry_ids))],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn move_playlist_entry_impl(
        &self,
        playlist_id: &str,
        entry_id: &str,
        index: u32,
    ) -> CoreResult<()> {
        self.send_ok(
            Method::Post,
            &format!(
                "/Playlists/{}/Items/{}/Move/{index}",
                id(playlist_id),
                id(entry_id)
            ),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn similar_impl(
        &self,
        item_id: &str,
        limit: u32,
    ) -> CoreResult<Vec<MediaItem>> {
        let mut q = self.common_list_query(self.user_id()?);
        q.push(("limit", limit.to_string()));
        let r: ItemsResult = self
            .get(&format!("/Items/{}/Similar", id(item_id)), &q)
            .await?;
        Ok(r.items.iter().map(map::media_item).collect())
    }

    pub(super) async fn identify_search_impl(
        &self,
        item: &MediaItem,
        name: &str,
        year: Option<i32>,
    ) -> CoreResult<Vec<RemoteMatch>> {
        let kind = match item.kind {
            ItemKind::Series => "Series",
            ItemKind::Collection => "BoxSet",
            ItemKind::Person => "Person",
            ItemKind::Album => "MusicAlbum",
            ItemKind::Artist => "MusicArtist",
            _ => "Movie",
        };
        let body = json!({
            "SearchInfo": { "Name": name.trim(), "Year": year, "ProviderIds": {} },
            "ItemId": item.id,
            "IncludeDisabledProviders": true,
        })
        .to_string();
        let resp = self
            .send_ok(
                Method::Post,
                &format!("/Items/RemoteSearch/{kind}"),
                &[],
                Some(body),
            )
            .await?;
        let list: Vec<Value> =
            serde_json::from_str(&resp).map_err(|e| CoreError::Decode(e.to_string()))?;
        let urls: Vec<Option<String>> = list
            .iter()
            .map(|v| {
                v.get("ImageUrl")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        let mut matches: Vec<RemoteMatch> = list.into_iter().map(remote_match).collect();
        // Posters: the results point at TMDB/TheTVDB directly, which a device
        // must never load. The Companion plugin signs them into addresses it
        // serves itself. Without the plugin (or on any error) the results stay
        // text only, as before.
        if urls.iter().any(Option::is_some)
            && let Ok(images) = self.sign_provider_images(&urls).await
        {
            for (m, img) in matches.iter_mut().zip(images) {
                m.image = img.and_then(|rel| self.companion_asset_url_impl(&rel));
            }
        }
        Ok(matches)
    }

    /// `POST /Lumara/Img/Sign`: provider image addresses in, signed
    /// `Lumara/Img/...` addresses out (same order, `None` where refused).
    async fn sign_provider_images(
        &self,
        urls: &[Option<String>],
    ) -> CoreResult<Vec<Option<String>>> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Signed {
            #[serde(default)]
            images: Vec<Option<String>>,
        }
        // The plugin accepts at most 50 per call; Identify returns far fewer.
        let urls: Vec<&Option<String>> = urls.iter().take(50).collect();
        let body = json!({ "Urls": urls }).to_string();
        let resp = self
            .companion_call_impl(Method::Post, "Img/Sign", Some(body))
            .await?;
        let signed: Signed =
            serde_json::from_str(&resp).map_err(|e| CoreError::Decode(e.to_string()))?;
        Ok(signed.images)
    }

    pub(super) async fn identify_apply_impl(
        &self,
        item_id: &str,
        choice: &RemoteMatch,
    ) -> CoreResult<()> {
        self.send_ok(
            Method::Post,
            &format!("/Items/RemoteSearch/Apply/{}", id(item_id)),
            &[("replaceAllImages", "true".into())],
            Some(choice.raw.clone()),
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn refresh_metadata_impl(
        &self,
        item_id: &str,
        replace_all: bool,
    ) -> CoreResult<()> {
        let mode = if replace_all {
            "FullRefresh"
        } else {
            "Default"
        };
        self.send_ok(
            Method::Post,
            &format!("/Items/{}/Refresh", id(item_id)),
            &[
                ("metadataRefreshMode", mode.into()),
                ("imageRefreshMode", mode.into()),
                ("replaceAllMetadata", replace_all.to_string()),
                ("replaceAllImages", replace_all.to_string()),
            ],
            None,
        )
        .await
        .map(|_| ())
    }

    /// The server's full JSON for an item, as the edit endpoint wants it back.
    async fn raw_item(&self, item_id: &str) -> CoreResult<Value> {
        self.get(
            &format!("/Items/{}", id(item_id)),
            &[("userId", self.user_id()?)],
        )
        .await
    }

    pub(super) async fn metadata_impl(&self, item_id: &str) -> CoreResult<MetadataEdit> {
        Ok(metadata_from(&self.raw_item(item_id).await?))
    }

    pub(super) async fn save_metadata_impl(
        &self,
        item_id: &str,
        edit: &MetadataEdit,
    ) -> CoreResult<()> {
        let mut raw = self.raw_item(item_id).await?;
        apply_metadata(&mut raw, edit);
        self.send_ok(
            Method::Post,
            &format!("/Items/{}", id(item_id)),
            &[],
            Some(raw.to_string()),
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn delete_item_impl(&self, item_id: &str) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            &format!("/Items/{}", id(item_id)),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }
}

/// Item ids are hex (with or without dashes); anything else is dropped so a
/// strange id can never change the request path or query.
/// Keeps only the characters an item id can contain, so an id can never
/// change a path or query it is put into.
pub(super) fn id(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

pub(super) fn ids(list: &[String]) -> String {
    list.iter().map(|i| id(i)).collect::<Vec<_>>().join(",")
}

fn remote_match(v: Value) -> RemoteMatch {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let mut ids: Vec<(String, String)> = v
        .get("ProviderIds")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, val)| val.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    RemoteMatch {
        name: s("Name").unwrap_or_default(),
        year: v
            .get("ProductionYear")
            .and_then(Value::as_i64)
            .and_then(|y| i32::try_from(y).ok()),
        provider: s("SearchProviderName").unwrap_or_default(),
        overview: s("Overview").filter(|o| !o.trim().is_empty()),
        ids,
        image: None,
        raw: v.to_string(),
    }
}

fn metadata_from(raw: &Value) -> MetadataEdit {
    let s = |k: &str| raw.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let list = |k: &str| -> Vec<String> {
        raw.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    MetadataEdit {
        name: s("Name"),
        original_title: s("OriginalTitle"),
        sort_name: s("ForcedSortName"),
        overview: s("Overview"),
        year: raw
            .get("ProductionYear")
            .and_then(Value::as_i64)
            .and_then(|y| i32::try_from(y).ok()),
        official_rating: s("OfficialRating"),
        community_rating: raw
            .get("CommunityRating")
            .and_then(Value::as_f64)
            .map(|r| r as f32),
        genres: list("Genres"),
        tags: list("Tags"),
        lock_data: raw
            .get("LockData")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Writes the edit onto the server's JSON, leaving every other field alone.
fn apply_metadata(raw: &mut Value, e: &MetadataEdit) {
    let Some(obj) = raw.as_object_mut() else {
        return;
    };
    // Jellyfin 12.2 rejects its own Trickplay block on the way back in.
    obj.remove("Trickplay");
    obj.insert("Name".into(), json!(e.name.trim()));
    obj.insert("OriginalTitle".into(), json!(e.original_title.trim()));
    obj.insert("ForcedSortName".into(), json!(e.sort_name.trim()));
    obj.insert("Overview".into(), json!(e.overview.trim()));
    obj.insert("ProductionYear".into(), json!(e.year));
    obj.insert("OfficialRating".into(), json!(e.official_rating.trim()));
    obj.insert("CommunityRating".into(), json!(e.community_rating));
    obj.insert("Genres".into(), json!(e.genres));
    obj.insert("Tags".into(), json!(e.tags));
    obj.insert("LockData".into(), json!(e.lock_data));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_sanitised() {
        assert_eq!(id("abc-123"), "abc-123");
        assert_eq!(id("../x?y=1"), "xy1");
        assert_eq!(ids(&["a".into(), "b/c".into()]), "a,bc");
    }

    #[test]
    fn metadata_round_trip_keeps_other_fields() {
        let mut raw = json!({
            "Name": "Old", "Overview": "x", "ProductionYear": 1999, "Genres": ["Drama"],
            "Tags": [], "CommunityRating": 7.5, "LockData": false,
            "Trickplay": {"a": 1}, "ProviderIds": {"Tmdb": "603"}, "Path": "/m/old.mkv"
        });
        let mut e = metadata_from(&raw);
        assert_eq!(e.name, "Old");
        assert_eq!(e.year, Some(1999));
        assert_eq!(e.community_rating, Some(7.5));
        e.name = " New ".into();
        e.genres = vec!["Drama".into(), "Crime".into()];
        e.lock_data = true;
        apply_metadata(&mut raw, &e);
        assert_eq!(raw["Name"], "New");
        assert_eq!(raw["Genres"], json!(["Drama", "Crime"]));
        assert_eq!(raw["LockData"], true);
        assert!(raw.get("Trickplay").is_none());
        assert_eq!(raw["ProviderIds"]["Tmdb"], "603");
        assert_eq!(raw["Path"], "/m/old.mkv");
    }

    #[test]
    fn matches_parse() {
        let m = remote_match(json!({
            "Name": "The Matrix", "ProductionYear": 1999, "SearchProviderName": "TheMovieDb",
            "Overview": "Neo...", "ProviderIds": {"Tmdb": "603", "Imdb": "tt0133093"}
        }));
        assert_eq!(m.name, "The Matrix");
        assert_eq!(m.year, Some(1999));
        assert_eq!(m.ids[0], ("Imdb".into(), "tt0133093".into()));
        assert!(m.raw.contains("\"Tmdb\":\"603\""));
    }
}
