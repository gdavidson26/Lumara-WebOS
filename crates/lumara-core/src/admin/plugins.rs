//! Plugins for the admin Plugins tab: what's installed, the catalogue from
//! the server's plugin repositories, and the repositories themselves.
//!
//! Shapes follow Jellyfin 12.2's `PluginInfo` (`/Plugins`), `PackageInfo`
//! (`/Packages`, which uses camelCase keys unlike the rest of the API) and
//! `RepositoryInfo` (`/Repositories`). The server downloads and installs
//! plugins itself; the device only asks it to.
//!
//! Catalogue artwork (`imageUrl`) points at third-party hosts (GitHub, the
//! Jellyfin repo), so Lumara doesn't load it: the device only talks to the
//! user's own server (CLAUDE.md §9). Installed plugins' images come from the
//! server instead.

use std::cmp::Ordering;

/// An installed plugin.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledPlugin {
    /// Plugin id (32 hex), the catalogue's `guid`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Installed version, e.g. "1.0.2.12".
    pub version: String,
    /// Description from its manifest.
    pub description: String,
    /// Loaded, disabled, waiting for a restart...
    pub status: PluginStatus,
    /// False for plugins bundled with the server (TMDb, MusicBrainz...).
    pub can_uninstall: bool,
    /// The server has an image for it.
    pub has_image: bool,
}

/// A plugin's state on the server (`MediaBrowser.Model.Plugins.PluginStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginStatus {
    /// Loaded and running.
    Active,
    /// Changes take effect after a restart.
    Restart,
    /// Turned off by an admin.
    Disabled,
    /// Built for a different server version.
    NotSupported,
    /// Failed to load.
    Malfunctioned,
    /// A newer version of the same plugin is installed.
    Superseded,
    /// Removed; goes away at the next restart.
    Deleted,
    /// A value this version doesn't know.
    Unknown,
}

impl PluginStatus {
    /// From the server's `Status` string ("Superceded" is the server's own
    /// old spelling, kept as an alias in Jellyfin 12).
    pub fn parse(s: &str) -> Self {
        match s {
            "Active" => Self::Active,
            "Restart" => Self::Restart,
            "Disabled" => Self::Disabled,
            "NotSupported" => Self::NotSupported,
            "Malfunctioned" => Self::Malfunctioned,
            "Superseded" | "Superceded" => Self::Superseded,
            "Deleted" => Self::Deleted,
            _ => Self::Unknown,
        }
    }

    /// The plugin can be turned off (it's running or failing to).
    pub fn can_disable(self) -> bool {
        matches!(
            self,
            Self::Active | Self::Malfunctioned | Self::NotSupported
        )
    }

    /// A change to the plugin takes effect at the next restart.
    pub fn waits_for_restart(self) -> bool {
        matches!(self, Self::Restart | Self::Deleted)
    }

    /// The plugin can be turned back on.
    pub fn can_enable(self) -> bool {
        self == Self::Disabled
    }
}

/// A plugin in a repository's catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogPackage {
    /// Plugin id (matches [`InstalledPlugin::id`] once installed).
    pub guid: String,
    /// Display name (also the install path segment).
    pub name: String,
    /// One-line summary.
    pub overview: String,
    /// Longer description.
    pub description: String,
    /// Who publishes it.
    pub owner: String,
    /// Catalogue group, e.g. "Metadata" or "General".
    pub category: String,
    /// Every version listed, newest first as the repository sends them.
    pub versions: Vec<PackageVersion>,
}

impl CatalogPackage {
    /// The newest version this server can run: its `targetAbi` is no newer
    /// than the server. Same rule as Jellyfin's
    /// `InstallationManager.GetCompatibleVersions`, which the server applies
    /// again when it installs.
    pub fn newest_compatible(&self, server_version: &str) -> Option<&PackageVersion> {
        self.versions
            .iter()
            .filter(|v| {
                v.target_abi.is_empty() || version_cmp(&v.target_abi, server_version).is_le()
            })
            .max_by(|a, b| version_cmp(&a.version, &b.version))
    }

    /// The repository is the official Jellyfin one. Anything else is
    /// third-party code that runs with the server's full rights, so the
    /// screen says so before installing.
    pub fn is_official(&self) -> bool {
        self.versions
            .iter()
            .all(|v| is_official_repository(&v.repository_url))
    }
}

/// One version of a [`CatalogPackage`].
#[derive(Debug, Clone, PartialEq)]
pub struct PackageVersion {
    /// Plugin version, e.g. "1.0.2.12".
    pub version: String,
    /// Oldest server version it's built for, e.g. "12.0.0.0".
    pub target_abi: String,
    /// What changed (markdown-ish text from the manifest).
    pub changelog: String,
    /// Released, ISO 8601 (may be empty).
    pub timestamp: String,
    /// Repository it comes from.
    pub repository_name: String,
    /// That repository's manifest address.
    pub repository_url: String,
}

/// A plugin repository the server reads its catalogue from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// Display name.
    pub name: String,
    /// Manifest address (`.../manifest.json`).
    pub url: String,
    /// Used for the catalogue.
    pub enabled: bool,
}

/// A settings page a plugin adds to the standard Jellyfin dashboard
/// (`/web/ConfigurationPages`). Lumara links to it rather than drawing it:
/// the page is the plugin's own HTML and script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginPage {
    /// The plugin it belongs to.
    pub plugin_id: String,
    /// Page name, used in the dashboard address
    /// (`#/configurationpage?name=...`).
    pub name: String,
}

/// The official Jellyfin repository (any path on repo.jellyfin.org).
pub fn is_official_repository(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .unwrap_or_else(|| url.strip_prefix("http://").unwrap_or(url));
    rest.split('/').next() == Some("repo.jellyfin.org")
}

/// Compares dotted version strings number by number ("1.0.10" > "1.0.9";
/// missing parts count as 0, so "12" == "12.0.0.0"). Non-numeric parts
/// count as 0, which only matters for versions the server would reject anyway.
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    let (a, b) = (parse(a), parse(b));
    for i in 0..a.len().max(b.len()) {
        let o = a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0));
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

/// The server's plugin list the way a person thinks of it: every plugin once.
///
/// Right after an update Jellyfin lists the new version twice (seen on 10.11.11
/// and 12.4), next to the old one it replaces. The old one goes away by itself
/// at the restart, and offering it an update again would only install the same
/// version a second time. It's kept when nothing replaces it.
pub fn tidy(list: Vec<InstalledPlugin>) -> Vec<InstalledPlugin> {
    let mut out: Vec<InstalledPlugin> = Vec::with_capacity(list.len());
    for p in &list {
        let same = |o: &InstalledPlugin| o.id.eq_ignore_ascii_case(&p.id);
        let replaced = p.status == PluginStatus::Superseded
            && list
                .iter()
                .any(|o| same(o) && o.status != PluginStatus::Superseded);
        if !replaced && !out.iter().any(|o| same(o) && o.version == p.version) {
            out.push(p.clone());
        }
    }
    out
}

/// The update available for an installed plugin: the catalogue's newest
/// compatible version when it's newer than what's installed.
pub fn update_for<'a>(
    plugin: &InstalledPlugin,
    catalog: &'a [CatalogPackage],
    server_version: &str,
) -> Option<&'a PackageVersion> {
    catalog
        .iter()
        .filter(|p| p.guid.eq_ignore_ascii_case(&plugin.id))
        .filter_map(|p| p.newest_compatible(server_version))
        .max_by(|a, b| version_cmp(&a.version, &b.version))
        .filter(|v| version_cmp(&v.version, &plugin.version).is_gt())
}

/// Checks a repository address before it's sent to the server: an absolute
/// http(s) address ending in `.json`. Returns the trimmed address.
pub fn check_repository_url(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))?;
    let host = rest.split('/').next().unwrap_or("");
    let ok = !host.is_empty()
        && rest.contains('/')
        && s.to_ascii_lowercase().ends_with(".json")
        && !s.chars().any(char::is_whitespace);
    ok.then(|| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(v: &str, abi: &str, repo: &str) -> PackageVersion {
        PackageVersion {
            version: v.into(),
            target_abi: abi.into(),
            changelog: String::new(),
            timestamp: String::new(),
            repository_name: "r".into(),
            repository_url: repo.into(),
        }
    }

    fn lumara() -> CatalogPackage {
        let repo = "https://raw.githubusercontent.com/x/y/main/manifest.json";
        CatalogPackage {
            guid: "F71150E9169E45DA87D068DEE97FD2E3".into(),
            name: "Lumara Companion".into(),
            overview: String::new(),
            description: String::new(),
            owner: String::new(),
            category: String::new(),
            versions: vec![
                version("1.0.2.12", "12.0.0.0", repo),
                version("1.0.2.11", "10.11.0.0", repo),
                version("1.0.1.12", "12.0.0.0", repo),
            ],
        }
    }

    fn installed(id: &str, version: &str, status: PluginStatus) -> InstalledPlugin {
        InstalledPlugin {
            id: id.into(),
            name: "P".into(),
            version: version.into(),
            description: String::new(),
            status,
            can_uninstall: true,
            has_image: false,
        }
    }

    #[test]
    fn lists_an_updated_plugin_once() {
        use PluginStatus::{Active, Restart, Superseded};
        let versions = |list: Vec<InstalledPlugin>| -> Vec<String> {
            tidy(list).into_iter().map(|p| p.version).collect()
        };
        // What Jellyfin answers right after an update.
        assert_eq!(
            versions(vec![
                installed("a", "1.0", Active),
                installed("b", "1.4", Superseded),
                installed("B", "1.5", Restart),
                installed("b", "1.5", Restart),
            ]),
            ["1.0", "1.5"]
        );
        // Nothing replaces it: it has to stay, or it can't be removed.
        assert_eq!(versions(vec![installed("b", "1.4", Superseded)]), ["1.4"]);
        // Two versions that both count are both shown.
        assert_eq!(
            versions(vec![
                installed("b", "1.4", PluginStatus::Disabled),
                installed("b", "1.5", Active),
            ]),
            ["1.4", "1.5"]
        );
    }

    #[test]
    fn compares_versions() {
        assert!(version_cmp("1.0.10", "1.0.9").is_gt());
        assert!(version_cmp("12", "12.0.0.0").is_eq());
        assert!(version_cmp("10.11.0.0", "12.2.0").is_lt());
    }

    #[test]
    fn picks_the_build_for_the_server() {
        let p = lumara();
        assert_eq!(p.newest_compatible("12.2.0").unwrap().version, "1.0.2.12");
        assert_eq!(p.newest_compatible("10.11.11").unwrap().version, "1.0.2.11");
        assert!(p.newest_compatible("10.10.0").is_none());
        assert!(!p.is_official());
    }

    #[test]
    fn finds_updates() {
        let mut installed = InstalledPlugin {
            id: "f71150e9169e45da87d068dee97fd2e3".into(),
            name: "Lumara Companion".into(),
            version: "1.0.1.12".into(),
            description: String::new(),
            status: PluginStatus::Active,
            can_uninstall: true,
            has_image: true,
        };
        let cat = [lumara()];
        assert_eq!(
            update_for(&installed, &cat, "12.2.0").unwrap().version,
            "1.0.2.12"
        );
        installed.version = "1.0.2.12".into();
        assert!(update_for(&installed, &cat, "12.2.0").is_none());
    }

    #[test]
    fn repository_rules() {
        assert!(is_official_repository(
            "https://repo.jellyfin.org/files/plugin/manifest.json"
        ));
        assert!(!is_official_repository(
            "https://repo.jellyfin.org.evil/x.json"
        ));
        assert_eq!(
            check_repository_url(" https://example.com/manifest.json "),
            Some("https://example.com/manifest.json".into())
        );
        assert!(check_repository_url("ftp://example.com/m.json").is_none());
        assert!(check_repository_url("https://example.com/page").is_none());
        assert!(check_repository_url("https:///m.json").is_none());
        assert_eq!(PluginStatus::parse("Superceded"), PluginStatus::Superseded);
    }
}
