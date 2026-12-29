//! Library management for [`JellyfinClient`] (the [`LibraryAdmin`] trait,
//! see `lumara_core::admin::libraries`).
//!
//! Routes and fields checked against Jellyfin 12.2 (its OpenAPI document and
//! live calls on the local test server); the same routes exist on 10.11.
//!
//! - Libraries are "virtual folders", addressed by name:
//!   `GET|POST|DELETE /Library/VirtualFolders`, `POST .../Name`,
//!   `POST|DELETE .../Paths`. Options are saved by item id with
//!   `POST .../LibraryOptions` (`{ Id, LibraryOptions }`).
//! - A library made as "mixed" is listed with no `CollectionType`.
//! - Right after a rename (or while a library is being added) the list can
//!   show it with no `ItemId` and no `LibraryOptions`; it's reported with
//!   `options: None` until the server has registered it.
//! - `RefreshStatus` is "Idle" except while scanning, when `RefreshProgress`
//!   counts up to 100.
//! - Scanning one library is the item refresh the standard dashboard sends
//!   from a library card (`POST /Items/{id}/Refresh`, default modes); "Scan
//!   all" is `POST /Library/Refresh`.
//! - The folder browser lists the server's disk: `/Environment/Drives`,
//!   `/Environment/DirectoryContents`, `/Environment/ParentPath` (JSON
//!   string, empty at a drive's top) and `POST /Environment/ValidatePath`
//!   (204 when it exists, 404 when it doesn't, an error when `ValidateWritable`
//!   fails).

use lumara_core::admin::libraries::{
    AvailableOptions, AvailableType, FsEntry, LibraryAdmin, LibraryFolder, LibraryKind,
    LibraryOptions, NamedCode, ProviderInfo,
};
use lumara_core::http::{BoxFuture, Method, Transport};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::Value;

use super::JellyfinClient;
use super::accounts::encode;
use super::manage::id;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FolderDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    item_id: String,
    #[serde(default)]
    collection_type: Option<String>,
    #[serde(default)]
    locations: Vec<String>,
    #[serde(default)]
    library_options: Option<LibraryOptions>,
    #[serde(default)]
    refresh_status: Option<String>,
    #[serde(default)]
    refresh_progress: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProviderDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    default_enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TypeDto {
    #[serde(default, rename = "Type")]
    type_name: String,
    #[serde(default)]
    metadata_fetchers: Vec<ProviderDto>,
    #[serde(default)]
    image_fetchers: Vec<ProviderDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AvailableDto {
    #[serde(default)]
    metadata_savers: Vec<ProviderDto>,
    #[serde(default)]
    subtitle_fetchers: Vec<ProviderDto>,
    #[serde(default)]
    lyric_fetchers: Vec<ProviderDto>,
    #[serde(default)]
    media_segment_providers: Vec<ProviderDto>,
    #[serde(default)]
    type_options: Vec<TypeDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FsDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CultureDto {
    #[serde(default)]
    display_name: String,
    #[serde(default, rename = "TwoLetterISOLanguageName")]
    two_letter: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CountryDto {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default, rename = "TwoLetterISORegionName")]
    two_letter: Option<String>,
}

fn providers(list: Vec<ProviderDto>) -> Vec<ProviderInfo> {
    list.into_iter()
        .filter(|p| !p.name.is_empty())
        .map(|p| ProviderInfo {
            name: p.name,
            default_enabled: p.default_enabled,
        })
        .collect()
}

fn folder(f: FolderDto) -> LibraryFolder {
    let scanning = match f.refresh_status.as_deref() {
        None | Some("Idle") => None,
        Some(_) => Some(f.refresh_progress.unwrap_or(0.0).clamp(0.0, 100.0)),
    };
    let ready = !f.item_id.is_empty();
    LibraryFolder {
        name: f.name,
        item_id: f.item_id,
        kind: LibraryKind::from_api(f.collection_type.as_deref()),
        locations: f.locations,
        // Missing right after a rename until the server has registered it
        // again; `None` keeps the editor from saving empty options over it.
        options: f.library_options.filter(|_| ready),
        scanning,
    }
}

/// The answer of `/Environment/ParentPath`: a JSON string, or JSON `null` at
/// a drive's top (12.2 sends `null` for "D:\"). Plain text from an older
/// server is taken as the path.
fn parent_from(body: &str, path: &str) -> Option<String> {
    let parent = match serde_json::from_str::<Option<String>>(body) {
        Ok(p) => p,
        Err(_) => Some(body.trim().to_string()),
    };
    parent.filter(|p| !p.is_empty() && p != path)
}

/// Sorted by name, one entry per code, entries without a code dropped.
fn named(mut list: Vec<NamedCode>) -> Vec<NamedCode> {
    list.retain(|c| !c.code.is_empty() && !c.name.is_empty());
    list.sort_by_key(|c| c.name.to_lowercase());
    let mut seen = std::collections::HashSet::new();
    list.retain(|c| seen.insert(c.code.clone()));
    list
}

impl<T: Transport> JellyfinClient<T> {
    async fn library_folders_impl(&self) -> CoreResult<Vec<LibraryFolder>> {
        let list: Vec<FolderDto> = self.get("/Library/VirtualFolders", &[]).await?;
        Ok(list.into_iter().map(folder).collect())
    }

    async fn available_options_impl(
        &self,
        kind: &LibraryKind,
        new_library: bool,
    ) -> CoreResult<AvailableOptions> {
        let mut q = vec![("isNewLibrary", new_library.to_string())];
        if *kind != LibraryKind::Mixed {
            q.push(("libraryContentType", kind.api().to_string()));
        }
        let a: AvailableDto = self.get("/Libraries/AvailableOptions", &q).await?;
        Ok(AvailableOptions {
            savers: providers(a.metadata_savers),
            subtitles: providers(a.subtitle_fetchers),
            lyrics: providers(a.lyric_fetchers),
            segments: providers(a.media_segment_providers),
            types: a
                .type_options
                .into_iter()
                .filter(|t| !t.type_name.is_empty())
                .map(|t| AvailableType {
                    type_name: t.type_name,
                    metadata: providers(t.metadata_fetchers),
                    images: providers(t.image_fetchers),
                })
                .collect(),
        })
    }

    async fn create_library_impl(
        &self,
        name: &str,
        kind: &LibraryKind,
        paths: &[String],
        options: &LibraryOptions,
    ) -> CoreResult<()> {
        let mut o = options.clone();
        o.extra.insert(
            "PathInfos".into(),
            Value::Array(
                paths
                    .iter()
                    .map(|p| serde_json::json!({ "Path": p }))
                    .collect(),
            ),
        );
        let mut q = vec![
            ("name", name.to_string()),
            ("collectionType", kind.api().to_string()),
            ("refreshLibrary", "true".to_string()),
        ];
        for p in paths {
            q.push(("paths", p.clone()));
        }
        let body = encode(&serde_json::json!({ "LibraryOptions": o }))?;
        self.send_ok(Method::Post, "/Library/VirtualFolders", &q, Some(body))
            .await
            .map(|_| ())
    }

    async fn scan_library_impl(&self, item_id: &str) -> CoreResult<()> {
        self.send_ok(
            Method::Post,
            &format!("/Items/{}/Refresh", id(item_id)),
            &[
                ("metadataRefreshMode", "Default".into()),
                ("imageRefreshMode", "Default".into()),
                ("replaceAllMetadata", "false".into()),
                ("replaceAllImages", "false".into()),
            ],
            None,
        )
        .await
        .map(|_| ())
    }

    async fn parent_folder_impl(&self, path: &str) -> CoreResult<Option<String>> {
        let text = self
            .send_ok(
                Method::Get,
                "/Environment/ParentPath",
                &[("path", path.to_string())],
                None,
            )
            .await?;
        Ok(parent_from(&text, path))
    }

    async fn folder_ok_impl(&self, path: &str, writable: bool) -> CoreResult<bool> {
        let body = encode(&serde_json::json!({
            "Path": path, "ValidateWritable": writable, "IsFile": false
        }))?;
        match self
            .send_ok(Method::Post, "/Environment/ValidatePath", &[], Some(body))
            .await
        {
            Ok(_) => Ok(true),
            Err(CoreError::Http { .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn languages_impl(&self) -> CoreResult<Vec<NamedCode>> {
        let list: Vec<CultureDto> = self.get("/Localization/Cultures", &[]).await?;
        Ok(named(
            list.into_iter()
                .map(|c| NamedCode {
                    code: c.two_letter,
                    name: c.display_name,
                })
                .collect(),
        ))
    }

    async fn countries_impl(&self) -> CoreResult<Vec<NamedCode>> {
        let list: Vec<CountryDto> = self.get("/Localization/Countries", &[]).await?;
        Ok(named(
            list.into_iter()
                .map(|c| NamedCode {
                    code: c.two_letter.unwrap_or_default(),
                    name: c.display_name.unwrap_or_default(),
                })
                .collect(),
        ))
    }

    async fn fs_list(&self, path: &str, query: &[(&str, String)]) -> CoreResult<Vec<FsEntry>> {
        let list: Vec<FsDto> = self.get(path, query).await?;
        let mut out: Vec<FsEntry> = list
            .into_iter()
            .filter(|e| !e.path.is_empty())
            .map(|e| FsEntry {
                name: if e.name.is_empty() {
                    e.path.clone()
                } else {
                    e.name
                },
                path: e.path,
            })
            .collect();
        out.sort_by_key(|e| e.name.to_lowercase());
        Ok(out)
    }
}

impl<T: Transport> LibraryAdmin for JellyfinClient<T> {
    fn library_folders(&self) -> BoxFuture<'_, CoreResult<Vec<LibraryFolder>>> {
        Box::pin(self.library_folders_impl())
    }
    fn available_options<'a>(
        &'a self,
        kind: &'a LibraryKind,
        new_library: bool,
    ) -> BoxFuture<'a, CoreResult<AvailableOptions>> {
        Box::pin(self.available_options_impl(kind, new_library))
    }
    fn create_library<'a>(
        &'a self,
        name: &'a str,
        kind: &'a LibraryKind,
        paths: &'a [String],
        options: &'a LibraryOptions,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.create_library_impl(name, kind, paths, options))
    }
    fn rename_library<'a>(
        &'a self,
        name: &'a str,
        new_name: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let q = [
                ("name", name.to_string()),
                ("newName", new_name.to_string()),
                // As the standard dashboard does: without a refresh the
                // renamed library is listed with no id or options until the
                // next scan.
                ("refreshLibrary", "true".to_string()),
            ];
            self.send_ok(Method::Post, "/Library/VirtualFolders/Name", &q, None)
                .await
                .map(|_| ())
        })
    }
    fn delete_library<'a>(&'a self, name: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let q = [
                ("name", name.to_string()),
                ("refreshLibrary", "true".to_string()),
            ];
            self.send_ok(Method::Delete, "/Library/VirtualFolders", &q, None)
                .await
                .map(|_| ())
        })
    }
    fn add_library_path<'a>(
        &'a self,
        name: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let body = encode(&serde_json::json!({ "Name": name, "PathInfo": { "Path": path } }))?;
            self.send_ok(
                Method::Post,
                "/Library/VirtualFolders/Paths",
                &[("refreshLibrary", "true".to_string())],
                Some(body),
            )
            .await
            .map(|_| ())
        })
    }
    fn remove_library_path<'a>(
        &'a self,
        name: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let q = [
                ("name", name.to_string()),
                ("path", path.to_string()),
                ("refreshLibrary", "true".to_string()),
            ];
            self.send_ok(Method::Delete, "/Library/VirtualFolders/Paths", &q, None)
                .await
                .map(|_| ())
        })
    }
    fn save_library_options<'a>(
        &'a self,
        item_id: &'a str,
        options: &'a LibraryOptions,
    ) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let body = encode(&serde_json::json!({ "Id": item_id, "LibraryOptions": options }))?;
            self.send_ok(
                Method::Post,
                "/Library/VirtualFolders/LibraryOptions",
                &[],
                Some(body),
            )
            .await
            .map(|_| ())
        })
    }
    fn scan_all_libraries(&self) -> BoxFuture<'_, CoreResult<()>> {
        Box::pin(async move {
            self.send_ok(Method::Post, "/Library/Refresh", &[], None)
                .await
                .map(|_| ())
        })
    }
    fn scan_library<'a>(&'a self, item_id: &'a str) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.scan_library_impl(item_id))
    }
    fn drives(&self) -> BoxFuture<'_, CoreResult<Vec<FsEntry>>> {
        Box::pin(self.fs_list("/Environment/Drives", &[]))
    }
    fn folders_in<'a>(&'a self, path: &'a str) -> BoxFuture<'a, CoreResult<Vec<FsEntry>>> {
        Box::pin(async move {
            let q = [
                ("path", path.to_string()),
                ("includeFiles", "false".to_string()),
                ("includeDirectories", "true".to_string()),
            ];
            self.fs_list("/Environment/DirectoryContents", &q).await
        })
    }
    fn parent_folder<'a>(&'a self, path: &'a str) -> BoxFuture<'a, CoreResult<Option<String>>> {
        Box::pin(self.parent_folder_impl(path))
    }
    fn folder_ok<'a>(&'a self, path: &'a str, writable: bool) -> BoxFuture<'a, CoreResult<bool>> {
        Box::pin(self.folder_ok_impl(path, writable))
    }
    fn metadata_languages(&self) -> BoxFuture<'_, CoreResult<Vec<NamedCode>>> {
        Box::pin(self.languages_impl())
    }
    fn metadata_countries(&self) -> BoxFuture<'_, CoreResult<Vec<NamedCode>>> {
        Box::pin(self.countries_impl())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_folders_and_scan_state() {
        let list: Vec<FolderDto> = serde_json::from_str(
            r#"[{"Name":"Films","ItemId":"a1","CollectionType":"movies","Locations":["D:\\Films"],
                 "LibraryOptions":{"EnableRealtimeMonitor":true,"PathInfos":[{"Path":"D:\\Films"}]},
                 "RefreshStatus":"Idle"},
                {"Name":"Everything","ItemId":"b2","Locations":[],"RefreshStatus":"Active","RefreshProgress":42.5}]"#,
        )
        .unwrap();
        let f: Vec<LibraryFolder> = list.into_iter().map(folder).collect();
        assert_eq!(f[0].kind, LibraryKind::Movies);
        assert!(
            f[0].options
                .as_ref()
                .is_some_and(|o| o.enable_realtime_monitor)
        );
        assert_eq!(f[0].scanning, None);
        assert_eq!(f[1].kind, LibraryKind::Mixed);
        assert_eq!(f[1].scanning, Some(42.5));
    }

    #[test]
    fn parent_path_answers() {
        assert_eq!(parent_from("null", "D:\\"), None);
        assert_eq!(parent_from("", "D:\\"), None);
        assert_eq!(
            parent_from(r#""D:\\""#, "D:\\Lumara").as_deref(),
            Some("D:\\")
        );
        assert_eq!(parent_from("/srv", "/srv/media").as_deref(), Some("/srv"));
        assert_eq!(parent_from(r#""/""#, "/").as_deref(), None);
    }

    #[test]
    fn names_are_sorted_and_deduplicated() {
        let n = named(vec![
            NamedCode {
                code: "fr".into(),
                name: "French".into(),
            },
            NamedCode {
                code: "en".into(),
                name: "English".into(),
            },
            NamedCode {
                code: "en".into(),
                name: "English (again)".into(),
            },
            NamedCode {
                code: "".into(),
                name: "Invariant".into(),
            },
        ]);
        let codes: Vec<&str> = n.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, vec!["en", "fr"]);
    }
}
