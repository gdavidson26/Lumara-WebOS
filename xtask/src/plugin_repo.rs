//! `cargo xtask plugin-repo --out <dir>`: brings a checkout of the public
//! **Lumara-Companion-Jellyfin** repository up to date with this repo.
//!
//! The public repo is the plugin's home for users: its README is the page
//! they see, `manifest.json` on its `main` branch is the Jellyfin plugin
//! repository URL they add, and its GitHub Releases hold the zips. Its source
//! is the GPL-3.0 `plugins/jellyfin/` tree from here, copied as-is (this tree
//! is written to be published: never put secrets, private notes or test
//! credentials in it).
//!
//! What it does:
//! 1. Mirrors `plugins/jellyfin/` into `<dir>` (without build output), removing
//!    files that no longer exist here. `.git` is left alone.
//! 2. Merges `dist/plugin-jellyfin/manifest.json` (from `package
//!    jellyfin-plugin`) into `<dir>/manifest.json`, keeping earlier versions so
//!    servers can still see and install them, newest first.
//!
//! It never commits, pushes or publishes; the steps after it are in
//! CLAUDE.md ("Public plugin repository").

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// Folders and files never copied (build output, editor state, and the
/// in-progress release notes: the public repo only shows CHANGELOG.md).
const SKIP: [&str; 6] = ["bin", "obj", ".vs", "TestResults", ".git", "UNRELEASED.md"];

/// Entry point.
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .ok_or("usage: cargo xtask plugin-repo --out <public repo checkout>")?;
    let out = Path::new(out);
    if !out.join(".git").exists() {
        return Err(format!("{} is not a git checkout", out.display()));
    }
    let src = root.join("plugins").join("jellyfin");
    let mut kept = BTreeSet::new();
    mirror(&src, out, Path::new(""), &mut kept)?;
    prune(out, Path::new(""), &kept)?;

    let fresh = root
        .join("dist")
        .join("plugin-jellyfin")
        .join("manifest.json");
    let fresh = fs::read_to_string(&fresh).map_err(|_| {
        "dist/plugin-jellyfin/manifest.json is missing: run `cargo xtask package jellyfin-plugin` first".to_string()
    })?;
    let existing = fs::read_to_string(out.join("manifest.json")).ok();
    let merged = merge_manifest(existing.as_deref(), &fresh)?;
    fs::write(out.join("manifest.json"), merged).map_err(|e| e.to_string())?;
    println!(
        "✔ {} now matches plugins/jellyfin, manifest merged",
        out.display()
    );
    println!(
        "  Next: review `git -C <dir> status`, commit, push main, then create the release with the zips."
    );
    Ok(())
}

fn skipped(name: &str) -> bool {
    SKIP.contains(&name) || name.ends_with(".user")
}

fn mirror(src: &Path, out: &Path, rel: &Path, kept: &mut BTreeSet<String>) -> Result<(), String> {
    let dir = src.join(rel);
    for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if skipped(&name) {
            continue;
        }
        let rel_child = rel.join(&name);
        kept.insert(rel_child.to_string_lossy().replace('\\', "/"));
        let target = out.join(&rel_child);
        if entry.path().is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            mirror(src, out, &rel_child, kept)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Removes files and folders in the checkout that no longer exist in the
/// source. The manifest lives only in the public repo, so it's kept.
fn prune(out: &Path, rel: &Path, kept: &BTreeSet<String>) -> Result<(), String> {
    let dir = out.join(rel);
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" || (rel.as_os_str().is_empty() && name == "manifest.json") {
            continue;
        }
        let rel_child = rel.join(&name);
        let key = rel_child.to_string_lossy().replace('\\', "/");
        if !kept.contains(&key) {
            let p = entry.path();
            let r = if p.is_dir() {
                fs::remove_dir_all(&p)
            } else {
                fs::remove_file(&p)
            };
            r.map_err(|e| format!("remove {}: {e}", p.display()))?;
        } else if entry.path().is_dir() {
            prune(out, &rel_child, kept)?;
        }
    }
    Ok(())
}

/// Adds the fresh manifest's versions to the existing one (replacing any with
/// the same version number) and takes the fresh plugin details. Versions are
/// sorted newest first. Pure, for tests.
pub fn merge_manifest(existing: Option<&str>, fresh: &str) -> Result<String, String> {
    let mut fresh: Value =
        serde_json::from_str(fresh).map_err(|e| format!("fresh manifest: {e}"))?;
    let old: Vec<Value> = match existing {
        Some(text) => {
            let v: Value =
                serde_json::from_str(text).map_err(|e| format!("existing manifest: {e}"))?;
            v.get(0)
                .and_then(|p| p.get("versions"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        }
        None => Vec::new(),
    };
    let plugin = fresh
        .get_mut(0)
        .and_then(Value::as_object_mut)
        .ok_or("fresh manifest has no plugin entry")?;
    let mut versions = plugin
        .get("versions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let fresh_ids: BTreeSet<String> = versions
        .iter()
        .filter_map(|v| v.get("version").and_then(Value::as_str).map(str::to_string))
        .collect();
    versions.extend(old.into_iter().filter(|v| {
        v.get("version")
            .and_then(Value::as_str)
            .is_none_or(|id| !fresh_ids.contains(id))
    }));
    let key = |v: &Value| -> Vec<u64> {
        v.get("version")
            .and_then(Value::as_str)
            .unwrap_or("0")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    versions.sort_by_key(|v| std::cmp::Reverse(key(v)));
    plugin.insert("versions".into(), Value::Array(versions));
    let mut text = serde_json::to_string_pretty(&fresh).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRESH: &str = r#"[{"guid":"g","name":"Lumara Companion","versions":[
        {"version":"1.0.1.12","targetAbi":"12.0.0.0"},{"version":"1.0.1.11","targetAbi":"10.11.0.0"}]}]"#;
    const OLD: &str = r#"[{"guid":"g","name":"Old name","versions":[
        {"version":"1.0.0.12","targetAbi":"12.0.0.0"},{"version":"1.0.0.11","targetAbi":"10.11.0.0"},
        {"version":"1.0.1.12","targetAbi":"12.0.0.0","checksum":"stale"}]}]"#;

    #[test]
    fn keeps_old_versions_and_replaces_same_numbers() {
        let merged: Value =
            serde_json::from_str(&merge_manifest(Some(OLD), FRESH).unwrap()).unwrap();
        let ids: Vec<&str> = merged[0]["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["version"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["1.0.1.12", "1.0.1.11", "1.0.0.12", "1.0.0.11"]);
        assert_eq!(merged[0]["name"], "Lumara Companion");
        assert!(merged[0]["versions"][0].get("checksum").is_none());
    }

    #[test]
    fn first_release_has_no_existing_manifest() {
        let merged: Value = serde_json::from_str(&merge_manifest(None, FRESH).unwrap()).unwrap();
        assert_eq!(merged[0]["versions"].as_array().unwrap().len(), 2);
    }
}
