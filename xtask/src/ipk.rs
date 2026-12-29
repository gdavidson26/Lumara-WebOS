//! Opens a finished LG package and checks what's really inside it.
//!
//! `webos.rs` checks the files before LG's tool packs them. This looks at the
//! result, the file people download: whether it holds the app it says it does,
//! whether every file the page asks for is there, that no developer tool or LG
//! system service slipped in, and that nothing of the build computer did
//! (`traces.rs`). Runs on every `cargo xtask package webos`, so also in CI.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::traces::holds;

/// Present in builds with the developer panel
/// (`.github/scripts/check-no-devtools.sh` looks for it too).
const DEVTOOLS: &str = "LUMARA_DEVTOOLS_MARKER";

/// The ways a page reaches LG's system services ("Luna"). Lumara uses none, and
/// says so to the store and to people who install it. One that turns up came in
/// by accident or needs the permission list, the listing and the privacy policy
/// to change with it.
/// <https://webostv.developer.lge.com/develop/references/luna-service-introduction>
const SERVICES: [&str; 4] = [
    "luna://",
    "palm://",
    "PalmServiceBridge",
    "webOSServiceBridge",
];

/// The page a TV opens (`main` in `appinfo.json`).
const PAGE: &str = "index.html";

/// What a package holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    /// Bytes on the TV once installed.
    pub installed: u64,
    pub files: usize,
}

/// Unpacks `ipk` next to itself, checks it and removes what it unpacked.
/// `release` packages must not have the developer panel.
pub fn check(
    root: &Path,
    ipk: &Path,
    id: &str,
    version: &str,
    release: bool,
) -> Result<Contents, String> {
    let dir = ipk.with_extension("check");
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = unpack(ipk, &dir).and_then(|()| inspect(root, &dir, id, version, release));
    fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    result.map_err(|e| format!("{}: {e}", ipk.display()))
}

/// An `.ipk` is an `ar` archive of `debian-binary`, `control.tar.gz` and
/// `data.tar.gz`; the last one holds the app.
fn unpack(ipk: &Path, dir: &Path) -> Result<(), String> {
    let bytes = fs::read(ipk).map_err(|e| e.to_string())?;
    let data = member(&bytes, "data.tar.gz").ok_or("has no data.tar.gz")?;
    fs::write(dir.join("data.tar.gz"), data).map_err(|e| e.to_string())?;
    // Relative names: GNU tar reads "C:" as another computer.
    let status = Command::new("tar")
        .current_dir(dir)
        .args(["-xzf", "data.tar.gz"])
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    if !status.success() {
        return Err("tar couldn't unpack it".into());
    }
    fs::remove_file(dir.join("data.tar.gz")).map_err(|e| e.to_string())
}

/// One file of an `ar` archive: 60-byte headers with the name in the first 16
/// and the size in ten digits at 48, contents padded to an even length.
fn member<'a>(archive: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let mut rest = archive.strip_prefix(b"!<arch>\n")?;
    while rest.len() > 60 {
        let (header, body) = rest.split_at(60);
        let text = |range: std::ops::Range<usize>| {
            std::str::from_utf8(header.get(range)?).ok().map(str::trim)
        };
        let size: usize = text(48..58)?.parse().ok()?;
        let content = body.get(..size)?;
        if text(0..16)?.trim_end_matches('/') == name {
            return Some(content);
        }
        rest = body.get(size + size % 2..)?;
    }
    None
}

fn inspect(
    root: &Path,
    dir: &Path,
    id: &str,
    version: &str,
    release: bool,
) -> Result<Contents, String> {
    let app = dir.join("usr/palm/applications").join(id);
    let info = fs::read_to_string(app.join("appinfo.json"))
        .map_err(|_| format!("doesn't hold an app called {id}"))?;
    let info: Value = serde_json::from_str(&info).map_err(|e| format!("appinfo.json: {e}"))?;
    for (key, want) in [("id", id), ("version", version)] {
        if info[key].as_str() != Some(want) {
            return Err(format!("appinfo.json says {key} {}, not {want}", info[key]));
        }
    }
    let page = fs::read_to_string(app.join(PAGE)).map_err(|e| format!("{PAGE}: {e}"))?;
    for file in asked_for(&page) {
        if !app.join(&file).is_file() {
            return Err(format!("{PAGE} asks for {file}, which isn't in it"));
        }
    }

    let mut files = Vec::new();
    list(dir, &mut files)?;
    let mut installed = 0;
    for path in &files {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        installed += bytes.len() as u64;
        let shown = path.strip_prefix(dir).unwrap_or(path).display();
        // License texts may mention anything.
        let license = path
            .components()
            .any(|c| c.as_os_str() == "THIRD_PARTY_NOTICES");
        if let Some(s) = SERVICES
            .iter()
            .find(|s| !license && holds(&bytes, s.as_bytes()))
        {
            return Err(format!("{shown} uses an LG system service ({s})"));
        }
        if release && holds(&bytes, DEVTOOLS.as_bytes()) {
            return Err(format!("{shown} has the developer tools in it"));
        }
    }
    crate::traces::check(root, dir)?;
    Ok(Contents {
        installed,
        files: files.len(),
    })
}

fn list(dir: &Path, into: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            list(&path, into)?;
        } else {
            into.push(path);
        }
    }
    Ok(())
}

/// The package's own files a page names in `src` and `href`. Addresses with a
/// scheme, page anchors and empty ones are something else.
fn asked_for(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    for attribute in [" src=\"", " href=\""] {
        for part in html.split(attribute).skip(1) {
            let Some((value, _)) = part.split_once('"') else {
                continue;
            };
            if !value.is_empty() && !value.starts_with('#') && !value.contains(':') {
                found.push(value.trim_start_matches("./").to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = b"!<arch>\n".to_vec();
        for (name, body) in files {
            out.extend(format!("{name:<16}{:<32}{:<10}`\n", "", body.len()).bytes());
            out.extend(*body);
            if body.len() % 2 == 1 {
                out.push(b'\n');
            }
        }
        out
    }

    #[test]
    fn finds_a_file_behind_one_of_odd_length() {
        let a = archive(&[("debian-binary/", b"2.0"), ("data.tar.gz", b"abcd")]);
        assert_eq!(member(&a, "data.tar.gz"), Some(&b"abcd"[..]));
        assert_eq!(member(&a, "control.tar.gz"), None);
        assert_eq!(member(b"PK", "data.tar.gz"), None);
        // Cut off in the middle: nothing, not a panic.
        assert_eq!(member(&a[..a.len() - 3], "data.tar.gz"), None);
    }

    #[test]
    fn only_the_packages_own_files_are_looked_up() {
        let page = r##"<script src="lumara.js"></script><link href="./a/b.css">
            <a href="#top"></a><img src="data:image/png;base64,x"><a href="https://x.y">"##;
        assert_eq!(asked_for(page), ["lumara.js", "a/b.css"]);
    }

    /// A folder laid out as LG's tool does it.
    fn app(name: &str, script: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumara-ipk-{name}-{}", std::process::id()));
        let app = dir.join("usr/palm/applications/a.b");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("appinfo.json"),
            r#"{"id":"a.b","version":"1.0.0"}"#,
        )
        .unwrap();
        fs::write(app.join(PAGE), r#"<script src="x.js"></script>"#).unwrap();
        fs::write(app.join("x.js"), script).unwrap();
        dir
    }

    #[test]
    fn refuses_what_must_not_ship() {
        let root = Path::new("/nowhere");
        for (name, script, release, ok) in [
            ("fine", "let a = 1;", true, true),
            ("luna", "call('luna://com.webos.x')", false, false),
            ("tools", "LUMARA_DEVTOOLS_MARKER::v1", true, false),
            ("tools-dev", "LUMARA_DEVTOOLS_MARKER::v1", false, true),
        ] {
            let dir = app(name, script);
            let result = inspect(root, &dir, "a.b", "1.0.0", release);
            assert_eq!(result.is_ok(), ok, "{name}: {result:?}");
            assert!(inspect(root, &dir, "a.b", "2.0.0", release).is_err());
            assert!(inspect(root, &dir, "a.c", "1.0.0", release).is_err());
            fs::remove_file(dir.join("usr/palm/applications/a.b/x.js")).unwrap();
            assert!(inspect(root, &dir, "a.b", "1.0.0", release).is_err());
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
