//! The two files LG's Homebrew community tools read about a release.
//!
//! - `<app id>.manifest.json` describes one version: its number, download
//!   address and SHA-256. The community's own app list and webOS Dev Manager
//!   read it. <https://repo.webosbrew.org/schemas/api/PackageManifest.json>
//! - `apps.json` is a list of apps, here with one in it. Someone who adds its
//!   address in Homebrew Channel can install Lumara and gets its updates.
//!   <https://repo.webosbrew.org/schemas/api/PackagesPage.json>
//!
//! Both are written next to every release package. Nothing is uploaded: the
//! first goes on the GitHub release, the second in the public repository
//! (`public_repo.rs`).

use serde_json::{Map, Value, json};

use crate::public_repo::WEBOS;

/// One finished package.
pub struct Package<'a> {
    /// Its `appinfo.json`.
    pub info: &'a Map<String, Value>,
    /// File name on the release page.
    pub file: &'a str,
    pub sha256: &'a str,
    pub bytes: u64,
    pub installed: u64,
}

impl Package<'_> {
    fn text(&self, key: &str) -> &str {
        self.info
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    /// The manifest's file name.
    pub fn manifest_name(&self) -> String {
        format!("{}.manifest.json", self.text("id"))
    }

    /// The version's manifest. The download address names the version, so an
    /// old manifest never points at a newer file with another checksum.
    pub fn manifest(&self) -> Value {
        json!({
            "id": self.text("id"),
            "version": self.text("version"),
            "type": self.text("type"),
            "title": self.text("title"),
            "appDescription": self.text("appDescription"),
            "iconUri": raw("platforms/webos/icons/largeIcon.png"),
            "sourceUrl": format!("https://github.com/{}", WEBOS.repo),
            "rootRequired": false,
            "ipkUrl": format!(
                "https://github.com/{}/releases/download/v{}/{}",
                WEBOS.repo,
                self.text("version"),
                self.file
            ),
            "ipkHash": { "sha256": self.sha256 },
            "ipkSize": self.bytes,
            "installedSize": self.installed,
        })
    }

    /// The list with this version in it.
    pub fn list(&self) -> Value {
        json!({
            "paging": {
                "page": 1, "count": 1, "maxPage": 1, "itemsTotal": 1,
                "prevUrl": null, "nextUrl": null
            },
            "packages": [{
                "id": self.text("id"),
                "title": self.text("title"),
                "iconUri": raw("platforms/webos/icons/largeIcon.png"),
                "manifestUrl": format!(
                    "https://github.com/{}/releases/latest/download/{}",
                    WEBOS.repo,
                    self.manifest_name()
                ),
                "manifest": self.manifest(),
                "category": "homemedia",
                "shortDescription": self.text("appDescription"),
                "fullDescriptionUrl": raw("homebrew/description.html"),
            }],
        })
    }
}

/// The address of a file in the public repository.
fn raw(path: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{}/main/{path}",
        WEBOS.repo
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_described_in_full() {
        let info = json!({
            "id": "io.github.x.y", "version": "1.2.0", "type": "web",
            "title": "Lumara", "appDescription": "Your library"
        });
        let p = Package {
            info: info.as_object().unwrap(),
            file: "Lumara-webOS-1.2.0.ipk",
            sha256: "ab",
            bytes: 10,
            installed: 20,
        };
        let m = p.manifest();
        // What the community's schema asks for.
        for key in [
            "id", "version", "type", "title", "iconUri", "ipkUrl", "ipkHash",
        ] {
            assert!(m.get(key).is_some(), "{key}");
        }
        assert_eq!(
            m["ipkUrl"],
            "https://github.com/gdavidson26/Lumara-WebOS/releases/download/v1.2.0/Lumara-webOS-1.2.0.ipk"
        );
        assert_eq!(m["ipkHash"]["sha256"], "ab");
        let list = p.list();
        assert_eq!(list["packages"][0]["manifest"], m);
        assert_eq!(list["paging"]["itemsTotal"], 1);
        assert_eq!(p.manifest_name(), "io.github.x.y.manifest.json");
    }
}
