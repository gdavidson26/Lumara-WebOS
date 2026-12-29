//! Server facts for the admin Overview: name, version, OS, whether a
//! restart is waiting, the storage folders with their free space, and the
//! server's log files.
//!
//! Shapes follow Jellyfin 12.2's `/System/Info`, `/System/Info/Storage` and
//! `/System/Logs` (checked against the server's own API docs). Emby's
//! adapter can fill the same types later; anything a server doesn't report
//! stays empty and the screen leaves it out.

/// What `/System/Info` says about the server itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemOverview {
    /// Server name as set in its General settings.
    pub name: String,
    /// Server version, e.g. "12.2.0".
    pub version: String,
    /// Operating system name. Jellyfin 12 often reports an empty string here;
    /// the screen then shows only the architecture.
    pub os: String,
    /// CPU architecture, e.g. "X64" or "Arm64".
    pub architecture: String,
    /// The server needs a restart to finish something (a plugin install,
    /// update or removal, or a settings change).
    pub pending_restart: bool,
    /// The server can restart itself (false when it runs under a service
    /// manager that has to do it, e.g. some Docker setups).
    pub can_restart: bool,
    /// Plugins installed since the last start, by name (they become active
    /// after a restart).
    pub completed_installations: Vec<String>,
}

/// One folder the server uses, with the free space on its drive.
#[derive(Debug, Clone, PartialEq)]
pub struct StorageFolder {
    /// What the folder is for.
    pub kind: FolderKind,
    /// Full path on the server.
    pub path: String,
    /// Free bytes on its drive, when the server could read it.
    pub free: Option<u64>,
    /// Used bytes on its drive, when the server could read it.
    pub used: Option<u64>,
    /// Drive or mount the folder lives on ("C:\", "/dev/sda1"). Folders on
    /// the same device share one free-space bar on screen.
    pub device: String,
}

impl StorageFolder {
    /// Drive size (free + used), when both are known.
    pub fn total(&self) -> Option<u64> {
        Some(self.free? + self.used?)
    }
}

/// The role of a [`StorageFolder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderKind {
    /// Server data (database, config, plugins).
    ProgramData,
    /// The stock web app's files.
    Web,
    /// Resized images.
    ImageCache,
    /// General cache.
    Cache,
    /// Log files.
    Logs,
    /// Downloaded artwork and metadata.
    Metadata,
    /// Temporary files while converting video.
    Transcoding,
    /// A media folder of the named library.
    Library(String),
}

/// Folders from `/System/Info/Storage`: the server's own first, then each
/// library's media folders.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StorageInfo {
    /// All folders, server folders first.
    pub folders: Vec<StorageFolder>,
}

impl StorageInfo {
    /// One entry per drive (by `device`, falling back to the path when the
    /// server didn't name the device), in first-seen order, with the folders
    /// on it. Lets the Overview show each disk's free space once.
    pub fn by_device(&self) -> Vec<(&StorageFolder, Vec<&StorageFolder>)> {
        let mut out: Vec<(&StorageFolder, Vec<&StorageFolder>)> = Vec::new();
        for f in &self.folders {
            let key = device_key(f);
            match out.iter_mut().find(|(head, _)| device_key(head) == key) {
                Some((_, list)) => list.push(f),
                None => out.push((f, vec![f])),
            }
        }
        out
    }
}

fn device_key(f: &StorageFolder) -> &str {
    if f.device.is_empty() {
        &f.path
    } else {
        &f.device
    }
}

/// One of the server's log files.
#[derive(Debug, Clone, PartialEq)]
pub struct LogFile {
    /// File name, e.g. "log_20261112.log" (the only thing sent back to read it).
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Last written, ISO 8601 UTC.
    pub modified: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(kind: FolderKind, device: &str, free: u64) -> StorageFolder {
        StorageFolder {
            kind,
            path: format!("{device}x"),
            free: Some(free),
            used: Some(10),
            device: device.into(),
        }
    }

    #[test]
    fn groups_folders_by_drive() {
        let s = StorageInfo {
            folders: vec![
                folder(FolderKind::ProgramData, "C:\\", 5),
                folder(FolderKind::Library("Films".into()), "D:\\", 7),
                folder(FolderKind::Cache, "C:\\", 5),
            ],
        };
        let g = s.by_device();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].1.len(), 2);
        assert_eq!(g[1].0.total(), Some(17));
    }
}
