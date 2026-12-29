//! Server configuration and backups for [`JellyfinClient`] (the
//! [`ConfigAdmin`] trait, see `lumara_core::admin::config`).
//!
//! Checked against Jellyfin 12.2 (OpenAPI document and live calls on the
//! local test server):
//!
//! - The main configuration is `GET|POST /System/Configuration`; the named
//!   documents are `GET|POST /System/Configuration/{encoding|network}`. Each
//!   POST replaces the whole document, which is why the core types carry the
//!   fields they don't edit.
//! - `encoding` leaves `EncoderAppPath` out of its answer and the server
//!   ignores a changed one (it can only be set on the server since 10.8.10);
//!   posting the document back without it keeps the configured FFmpeg.
//! - Backups (10.11+): `GET /Backup` lists them, `POST /Backup/Create` with
//!   `{ Metadata, Trickplay, Subtitles, Database }` makes one and answers with
//!   its manifest when it's done, `POST /Backup/Restore` with
//!   `{ ArchiveFileName }` (the archive's path, which must be inside the
//!   server's backup folder) schedules the restore and restarts the server.
//!   There's no API to delete a backup. A server without the routes answers
//!   404, reported as `Unsupported`.

use lumara_core::admin::config::{
    Backup, BackupContents, ConfigAdmin, EncodingConfig, NetworkConfig, ServerConfig,
};
use lumara_core::http::{BoxFuture, Method, Transport};
use lumara_core::{CoreError, CoreResult};
use serde::Deserialize;

use super::JellyfinClient;
use super::accounts::encode;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BackupDto {
    #[serde(default)]
    path: String,
    #[serde(default)]
    date_created: String,
    #[serde(default)]
    server_version: String,
    #[serde(default)]
    options: Option<BackupContents>,
}

fn backup(b: BackupDto) -> Backup {
    Backup {
        path: b.path,
        created: b.date_created,
        server_version: b.server_version,
        contents: b.options.unwrap_or(BackupContents {
            metadata: false,
            trickplay: false,
            subtitles: false,
        }),
    }
}

/// A 404 from a server without backups means "not offered here".
fn no_backups(e: CoreError) -> CoreError {
    match e {
        CoreError::Http { status: 404 } => CoreError::Unsupported { platform: "server" },
        other => other,
    }
}

impl<T: Transport> JellyfinClient<T> {
    async fn save_doc(&self, path: &str, body: &impl serde::Serialize) -> CoreResult<()> {
        let body = encode(body)?;
        self.send_ok(Method::Post, path, &[], Some(body))
            .await
            .map(|_| ())
    }

    async fn backups_impl(&self) -> CoreResult<Vec<Backup>> {
        let list: Vec<BackupDto> = self.get("/Backup", &[]).await.map_err(no_backups)?;
        let mut out: Vec<Backup> = list
            .into_iter()
            .filter(|b| !b.path.is_empty())
            .map(backup)
            .collect();
        // ISO dates sort as text.
        out.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(out)
    }

    async fn create_backup_impl(&self, c: BackupContents) -> CoreResult<Backup> {
        // The database is always included: a backup without it can't restore
        // users, watch history or settings.
        let body = encode(&serde_json::json!({
            "Metadata": c.metadata, "Trickplay": c.trickplay,
            "Subtitles": c.subtitles, "Database": true
        }))?;
        let text = self
            .send_ok(Method::Post, "/Backup/Create", &[], Some(body))
            .await
            .map_err(no_backups)?;
        serde_json::from_str::<BackupDto>(&text)
            .map(backup)
            .map_err(|e| CoreError::Decode(e.to_string()))
    }
}

impl<T: Transport> ConfigAdmin for JellyfinClient<T> {
    fn server_config(&self) -> BoxFuture<'_, CoreResult<ServerConfig>> {
        Box::pin(self.get("/System/Configuration", &[]))
    }
    fn save_server_config<'a>(&'a self, c: &'a ServerConfig) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.save_doc("/System/Configuration", c))
    }
    fn encoding_config(&self) -> BoxFuture<'_, CoreResult<EncodingConfig>> {
        Box::pin(self.get("/System/Configuration/encoding", &[]))
    }
    fn save_encoding_config<'a>(&'a self, c: &'a EncodingConfig) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.save_doc("/System/Configuration/encoding", c))
    }
    fn network_config(&self) -> BoxFuture<'_, CoreResult<NetworkConfig>> {
        Box::pin(self.get("/System/Configuration/network", &[]))
    }
    fn save_network_config<'a>(&'a self, c: &'a NetworkConfig) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(self.save_doc("/System/Configuration/network", c))
    }
    fn backups(&self) -> BoxFuture<'_, CoreResult<Vec<Backup>>> {
        Box::pin(self.backups_impl())
    }
    fn create_backup(&self, contents: BackupContents) -> BoxFuture<'_, CoreResult<Backup>> {
        Box::pin(self.create_backup_impl(contents))
    }
    fn restore_backup<'a>(&'a self, b: &'a Backup) -> BoxFuture<'a, CoreResult<()>> {
        Box::pin(async move {
            let body = encode(&serde_json::json!({ "ArchiveFileName": b.path }))?;
            self.send_ok(Method::Post, "/Backup/Restore", &[], Some(body))
                .await
                .map(|_| ())
                .map_err(no_backups)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_backup_manifest() {
        let b: BackupDto = serde_json::from_str(
            r#"{"ServerVersion":"12.2.0","BackupEngineVersion":"0.2.0","DateCreated":"2026-11-18T09:00:00Z",
                "Path":"/config/data/backups/jellyfin-backup-x.zip",
                "Options":{"Metadata":true,"Trickplay":false,"Subtitles":true,"Database":true}}"#,
        )
        .unwrap();
        let b = backup(b);
        assert_eq!(b.file_name(), "jellyfin-backup-x.zip");
        assert!(b.contents.metadata && b.contents.subtitles && !b.contents.trickplay);
        assert!(matches!(
            no_backups(CoreError::Http { status: 404 }),
            CoreError::Unsupported { .. }
        ));
    }
}
