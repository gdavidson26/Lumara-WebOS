//! Admin dashboard endpoints for [`JellyfinClient`]: server facts and
//! storage, restart and shutdown, scheduled tasks, log files, user names (for
//! log redaction), plugins, the plugin catalogue and its repositories.
//!
//! Every route and field was checked against Jellyfin 12.2 itself (its API
//! XML docs next to `Jellyfin.Api.dll` and live calls on the local test
//! server); the same routes exist on 10.11. All of them need an admin
//! session; the server answers 403 otherwise, which arrives as
//! `CoreError::Forbidden`.
//!
//! Note `/Packages` uses camelCase keys, unlike the rest of the API.

use lumara_core::admin::plugins::{
    CatalogPackage, InstalledPlugin, PackageVersion, PluginPage, PluginStatus, Repository,
};
use lumara_core::admin::system::{FolderKind, LogFile, StorageFolder, StorageInfo, SystemOverview};
use lumara_core::admin::tasks::{ScheduledTask, TaskRun, TaskState, TaskStatus, TaskTrigger};
use lumara_core::http::{Method, Transport};
use lumara_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use url::Url;

use super::JellyfinClient;
use super::manage::id;

/// Jellyfin counts time in 100-nanosecond ticks.
const TICKS_PER_SECOND: i64 = 10_000_000;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SystemInfoDto {
    #[serde(default)]
    server_name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    operating_system_display_name: String,
    #[serde(default)]
    operating_system: String,
    #[serde(default)]
    system_architecture: String,
    #[serde(default)]
    has_pending_restart: bool,
    #[serde(default)]
    can_self_restart: bool,
    #[serde(default)]
    completed_installations: Vec<InstallationDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InstallationDto {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FolderDto {
    #[serde(default)]
    path: String,
    #[serde(default)]
    free_space: Option<i64>,
    #[serde(default)]
    used_space: Option<i64>,
    #[serde(default)]
    device_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LibraryStorageDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    folders: Vec<FolderDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StorageDto {
    program_data_folder: Option<FolderDto>,
    web_folder: Option<FolderDto>,
    image_cache_folder: Option<FolderDto>,
    cache_folder: Option<FolderDto>,
    log_folder: Option<FolderDto>,
    internal_metadata_folder: Option<FolderDto>,
    transcoding_temp_folder: Option<FolderDto>,
    #[serde(default)]
    libraries: Vec<LibraryStorageDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TaskDto {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    current_progress_percentage: Option<f64>,
    #[serde(default)]
    last_execution_result: Option<TaskResultDto>,
    #[serde(default)]
    triggers: Vec<TriggerDto>,
    #[serde(default)]
    is_hidden: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TaskResultDto {
    #[serde(default)]
    status: String,
    #[serde(default)]
    start_time_utc: String,
    #[serde(default)]
    end_time_utc: String,
    #[serde(default)]
    error_message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TriggerDto {
    #[serde(rename = "Type", default)]
    kind: String,
    #[serde(default)]
    time_of_day_ticks: Option<i64>,
    #[serde(default)]
    interval_ticks: Option<i64>,
    #[serde(default)]
    day_of_week: Option<String>,
    #[serde(default)]
    max_runtime_ticks: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LogFileDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: i64,
    #[serde(default)]
    date_modified: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NamedDto {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PluginDto {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    can_uninstall: bool,
    #[serde(default)]
    has_image: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PageDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    plugin_id: Option<String>,
}

/// `/Packages` entries (camelCase on the wire).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackageDto {
    #[serde(default)]
    guid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    versions: Vec<PackageVersionDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackageVersionDto {
    #[serde(default)]
    version: String,
    #[serde(default)]
    target_abi: Option<String>,
    #[serde(default)]
    changelog: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    repository_name: Option<String>,
    #[serde(default)]
    repository_url: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct RepositoryDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    enabled: bool,
}

impl<T: Transport> JellyfinClient<T> {
    pub(super) async fn system_overview_impl(&self) -> CoreResult<SystemOverview> {
        let d: SystemInfoDto = self.get("/System/Info", &[]).await?;
        let os = if d.operating_system_display_name.is_empty() {
            d.operating_system
        } else {
            d.operating_system_display_name
        };
        Ok(SystemOverview {
            name: d.server_name,
            version: d.version,
            os,
            architecture: d.system_architecture,
            pending_restart: d.has_pending_restart,
            can_restart: d.can_self_restart,
            completed_installations: d
                .completed_installations
                .into_iter()
                .map(|i| i.name)
                .filter(|n| !n.is_empty())
                .collect(),
        })
    }

    pub(super) async fn storage_impl(&self) -> CoreResult<StorageInfo> {
        let d: StorageDto = self.get("/System/Info/Storage", &[]).await?;
        Ok(storage(d))
    }

    pub(super) async fn restart_impl(&self) -> CoreResult<()> {
        self.post_empty("/System/Restart", &[]).await
    }

    pub(super) async fn shutdown_impl(&self) -> CoreResult<()> {
        self.post_empty("/System/Shutdown", &[]).await
    }

    pub(super) async fn scheduled_tasks_impl(&self) -> CoreResult<Vec<ScheduledTask>> {
        // isHidden=false leaves out internal ones (Live TV refreshes) the
        // stock dashboard doesn't list either.
        let list: Vec<TaskDto> = self
            .get("/ScheduledTasks", &[("isHidden", "false".into())])
            .await?;
        Ok(list
            .into_iter()
            .filter(|t| !t.is_hidden)
            .map(task)
            .collect())
    }

    pub(super) async fn start_task_impl(&self, task_id: &str) -> CoreResult<()> {
        self.post_empty(&format!("/ScheduledTasks/Running/{}", id(task_id)), &[])
            .await
    }

    pub(super) async fn stop_task_impl(&self, task_id: &str) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            &format!("/ScheduledTasks/Running/{}", id(task_id)),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) async fn log_files_impl(&self) -> CoreResult<Vec<LogFile>> {
        let list: Vec<LogFileDto> = self.get("/System/Logs", &[]).await?;
        let mut out: Vec<LogFile> = list
            .into_iter()
            .map(|l| LogFile {
                name: l.name,
                size: l.size.max(0) as u64,
                modified: l.date_modified,
            })
            .collect();
        // ISO dates sort as text; newest first.
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        Ok(out)
    }

    pub(super) async fn log_file_impl(&self, name: &str) -> CoreResult<String> {
        // The name goes in the query (encoded by `url`), and the server only
        // serves files from its log folder by name.
        self.send_ok(
            Method::Get,
            "/System/Logs/Log",
            &[("name", name.to_string())],
            None,
        )
        .await
    }

    pub(super) async fn user_names_impl(&self) -> CoreResult<Vec<String>> {
        let list: Vec<NamedDto> = self.get("/Users", &[]).await?;
        Ok(list.into_iter().map(|u| u.name).collect())
    }

    pub(super) async fn plugins_impl(&self) -> CoreResult<Vec<InstalledPlugin>> {
        let list: Vec<PluginDto> = self.get("/Plugins", &[]).await?;
        let mut out: Vec<InstalledPlugin> = list.into_iter().map(plugin).collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }

    pub(super) async fn set_plugin_enabled_impl(
        &self,
        plugin_id: &str,
        version: &str,
        enabled: bool,
    ) -> CoreResult<()> {
        let verb = if enabled { "Enable" } else { "Disable" };
        self.post_empty(
            &format!(
                "/Plugins/{}/{}/{verb}",
                id(plugin_id),
                version_part(version)
            ),
            &[],
        )
        .await
    }

    pub(super) async fn uninstall_plugin_impl(
        &self,
        plugin_id: &str,
        version: &str,
    ) -> CoreResult<()> {
        self.send_ok(
            Method::Delete,
            &format!("/Plugins/{}/{}", id(plugin_id), version_part(version)),
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub(super) fn plugin_image_url_impl(&self, plugin_id: &str, version: &str) -> Option<String> {
        // Anonymous on 12.2 (200 without a token), so no token goes in the
        // address, where it would end up in browser history and caches.
        self.url(
            &format!("/Plugins/{}/{}/Image", id(plugin_id), version_part(version)),
            &[],
        )
        .ok()
        .map(|u| u.to_string())
    }

    pub(super) async fn plugin_pages_impl(&self) -> CoreResult<Vec<PluginPage>> {
        let list: Vec<PageDto> = self.get("/web/ConfigurationPages", &[]).await?;
        Ok(list
            .into_iter()
            .filter_map(|p| {
                Some(PluginPage {
                    plugin_id: p.plugin_id.filter(|i| !i.is_empty())?,
                    name: p.name,
                })
            })
            .filter(|p| !p.name.is_empty())
            .collect())
    }

    pub(super) async fn catalog_impl(&self) -> CoreResult<Vec<CatalogPackage>> {
        let list: Vec<PackageDto> = self.get("/Packages", &[]).await?;
        let mut out: Vec<CatalogPackage> = list.into_iter().map(package).collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }

    pub(super) async fn install_package_impl(
        &self,
        name: &str,
        guid: &str,
        repository_url: &str,
    ) -> CoreResult<()> {
        // No `version`: the server picks the newest build it can run (the
        // same rule as `CatalogPackage::newest_compatible`), so a 10.11 server
        // never gets a 12 build.
        let mut url = self.url("/Packages/Installed", &[])?;
        push_segment(&mut url, name)?;
        url.query_pairs_mut()
            .append_pair("assemblyGuid", &id(guid))
            .append_pair("repositoryUrl", repository_url);
        let req = lumara_core::http::HttpRequest::post_json(url, String::new())
            .header("Authorization", &self.auth_header(None));
        let resp = self.http.send(req).await?;
        status(self, resp.status)
    }

    pub(super) async fn repositories_impl(&self) -> CoreResult<Vec<Repository>> {
        let list: Vec<RepositoryDto> = self.get("/Repositories", &[]).await?;
        Ok(list
            .into_iter()
            .map(|r| Repository {
                name: r.name,
                url: r.url,
                enabled: r.enabled,
            })
            .collect())
    }

    pub(super) async fn save_repositories_impl(&self, list: Vec<Repository>) -> CoreResult<()> {
        let body: Vec<RepositoryDto> = list
            .into_iter()
            .map(|r| RepositoryDto {
                name: r.name,
                url: r.url,
                enabled: r.enabled,
            })
            .collect();
        let body = serde_json::to_string(&body).map_err(|e| CoreError::Decode(e.to_string()))?;
        self.send_ok(Method::Post, "/Repositories", &[], Some(body))
            .await
            .map(|_| ())
    }

    /// A POST with an empty body that answers 204.
    async fn post_empty(&self, path: &str, query: &[(&str, String)]) -> CoreResult<()> {
        self.send_ok(Method::Post, path, query, Some(String::new()))
            .await
            .map(|_| ())
    }
}

fn status<T: Transport>(client: &JellyfinClient<T>, code: u16) -> CoreResult<()> {
    match code {
        200..=299 => Ok(()),
        s @ (401 | 403) => Err(client.refused(s)),
        s => Err(CoreError::Http { status: s }),
    }
}

/// Appends one path segment, percent-encoded, so a package name with a
/// slash or `?` can't change the route.
fn push_segment(url: &mut Url, segment: &str) -> CoreResult<()> {
    url.path_segments_mut()
        .map_err(|_| CoreError::Decode("bad server address".into()))?
        .push(segment);
    Ok(())
}

/// Versions are dotted numbers; anything else is dropped so the value can't
/// change the path.
fn version_part(v: &str) -> String {
    let out: String = v
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    // ".." alone would be a path step; a real version starts with a digit.
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out
    } else {
        "0".into()
    }
}

fn ticks_to_secs(t: Option<i64>) -> Option<u32> {
    t.filter(|t| *t > 0)
        .map(|t| (t / TICKS_PER_SECOND).min(u32::MAX as i64) as u32)
}

fn folder(kind: FolderKind, d: FolderDto) -> StorageFolder {
    StorageFolder {
        kind,
        path: d.path,
        // The server reports -1 when it couldn't read the drive.
        free: d.free_space.filter(|n| *n >= 0).map(|n| n as u64),
        used: d.used_space.filter(|n| *n >= 0).map(|n| n as u64),
        device: d.device_id.unwrap_or_default(),
    }
}

fn storage(d: StorageDto) -> StorageInfo {
    let mut folders = Vec::new();
    for (kind, f) in [
        (FolderKind::ProgramData, d.program_data_folder),
        (FolderKind::Metadata, d.internal_metadata_folder),
        (FolderKind::Cache, d.cache_folder),
        (FolderKind::ImageCache, d.image_cache_folder),
        (FolderKind::Transcoding, d.transcoding_temp_folder),
        (FolderKind::Logs, d.log_folder),
        (FolderKind::Web, d.web_folder),
    ] {
        if let Some(f) = f.filter(|f| !f.path.is_empty()) {
            folders.push(folder(kind, f));
        }
    }
    for lib in d.libraries {
        for f in lib.folders {
            folders.push(folder(FolderKind::Library(lib.name.clone()), f));
        }
    }
    StorageInfo { folders }
}

fn task(d: TaskDto) -> ScheduledTask {
    let state = TaskState::parse(&d.state);
    ScheduledTask {
        id: d.id,
        name: d.name,
        description: d.description,
        category: d.category,
        state,
        progress: d
            .current_progress_percentage
            .filter(|_| state != TaskState::Idle)
            .map(|p| p.clamp(0.0, 100.0)),
        last: d.last_execution_result.map(|r| TaskRun {
            status: TaskStatus::parse(&r.status),
            start: r.start_time_utc,
            end: r.end_time_utc,
            error: r.error_message.unwrap_or_default(),
        }),
        triggers: d.triggers.into_iter().filter_map(trigger).collect(),
    }
}

fn trigger(d: TriggerDto) -> Option<TaskTrigger> {
    let limit = ticks_to_secs(d.max_runtime_ticks);
    let at = ticks_to_secs(d.time_of_day_ticks).unwrap_or(0);
    Some(match d.kind.as_str() {
        "DailyTrigger" => TaskTrigger::Daily { at, limit },
        "WeeklyTrigger" => TaskTrigger::Weekly {
            day: d.day_of_week.unwrap_or_default(),
            at,
            limit,
        },
        "IntervalTrigger" => TaskTrigger::Interval {
            every: ticks_to_secs(d.interval_ticks)?,
            limit,
        },
        "StartupTrigger" => TaskTrigger::Startup,
        _ => return None,
    })
}

fn plugin(d: PluginDto) -> InstalledPlugin {
    InstalledPlugin {
        id: d.id,
        name: d.name,
        version: d.version,
        description: d.description,
        status: PluginStatus::parse(&d.status),
        can_uninstall: d.can_uninstall,
        has_image: d.has_image,
    }
}

fn package(d: PackageDto) -> CatalogPackage {
    CatalogPackage {
        guid: d.guid,
        name: d.name,
        overview: d.overview.unwrap_or_default().trim().to_string(),
        description: d.description.unwrap_or_default().trim().to_string(),
        owner: d.owner.unwrap_or_default(),
        category: d.category.unwrap_or_default(),
        versions: d
            .versions
            .into_iter()
            .map(|v| PackageVersion {
                version: v.version,
                target_abi: v.target_abi.unwrap_or_default(),
                changelog: v.changelog.unwrap_or_default(),
                timestamp: v.timestamp.unwrap_or_default(),
                repository_name: v.repository_name.unwrap_or_default(),
                repository_url: v.repository_url.unwrap_or_default(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_a_task_with_triggers() {
        let d: TaskDto = serde_json::from_value(json!({
            "Name": "Scan media library", "State": "Running", "Id": "abc",
            "CurrentProgressPercentage": 41.5,
            "LastExecutionResult": {"StartTimeUtc": "2026-11-12T06:00:00Z",
                "EndTimeUtc": "2026-11-12T06:01:30Z", "Status": "Failed", "ErrorMessage": "Disk full"},
            "Triggers": [
                {"Type": "IntervalTrigger", "IntervalTicks": 432000000000i64},
                {"Type": "DailyTrigger", "TimeOfDayTicks": 72000000000i64, "MaxRuntimeTicks": 144000000000i64},
                {"Type": "WeeklyTrigger", "DayOfWeek": "Sunday", "TimeOfDayTicks": 0},
                {"Type": "StartupTrigger"},
                {"Type": "SomethingNew"}
            ],
            "Description": "", "Category": "Library", "IsHidden": false, "Key": "RefreshLibrary"
        }))
        .unwrap();
        let t = task(d);
        assert_eq!(t.state, TaskState::Running);
        assert_eq!(t.progress, Some(41.5));
        let last = t.last.unwrap();
        assert_eq!(last.status, TaskStatus::Failed);
        assert_eq!(last.duration_secs(), Some(90.0));
        assert_eq!(
            t.triggers,
            vec![
                TaskTrigger::Interval {
                    every: 43_200,
                    limit: None
                },
                TaskTrigger::Daily {
                    at: 7_200,
                    limit: Some(14_400)
                },
                TaskTrigger::Weekly {
                    day: "Sunday".into(),
                    at: 0,
                    limit: None
                },
                TaskTrigger::Startup,
            ]
        );
    }

    #[test]
    fn maps_storage_and_packages() {
        let d: StorageDto = serde_json::from_value(json!({
            "ProgramDataFolder": {"Path": "/config", "FreeSpace": 100, "UsedSpace": 50, "DeviceId": "/dev/sda1"},
            "CacheFolder": {"Path": "/cache", "FreeSpace": -1, "UsedSpace": -1},
            "Libraries": [{"Name": "Films", "Folders": [{"Path": "/media/films", "FreeSpace": 9, "UsedSpace": 1, "DeviceId": "/dev/sdb1"}]}]
        }))
        .unwrap();
        let s = storage(d);
        assert_eq!(s.folders.len(), 3);
        assert_eq!(s.folders[1].free, None);
        assert_eq!(s.folders[2].kind, FolderKind::Library("Films".into()));

        let p: PackageDto = serde_json::from_value(json!({
            "name": "Bookshelf", "guid": "9c4e63f1031b4f25988b4f7d78a8b53e", "overview": "Manage your books\n",
            "owner": "jellyfin", "category": "Books",
            "versions": [{"version": "13.0.0.0", "VersionNumber": "13.0.0.0", "targetAbi": "10.11.0.0",
                "repositoryName": "Jellyfin Stable", "repositoryUrl": "https://repo.jellyfin.org/files/plugin/manifest.json"}]
        }))
        .unwrap();
        let p = package(p);
        assert_eq!(p.overview, "Manage your books");
        assert!(p.is_official());
        assert_eq!(p.versions[0].target_abi, "10.11.0.0");
    }

    #[test]
    fn path_parts_are_sanitised() {
        assert_eq!(version_part("1.0.2.12/../x"), "1.0.2.12..");
        assert_eq!(version_part(".."), "0");
        let mut u = Url::parse("http://127.0.0.1:8097/Packages/Installed").unwrap();
        push_segment(&mut u, "a/b?c").unwrap();
        assert_eq!(u.path(), "/Packages/Installed/a%2Fb%3Fc");
    }
}
