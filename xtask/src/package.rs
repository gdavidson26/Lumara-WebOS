//! `cargo xtask package jellyfin-plugin [--base-url URL] [--tag-prefix P] [--image-url URL]` and
//! `cargo xtask package web` (Lumara Web on its own; see `package_web`).
//! LG webOS packages are in `webos.rs`.
//!
//! Builds the Lumara Companion plugin zips with Lumara Web inside, ready for a
//! Jellyfin plugin repository. Output goes to `dist/plugin-jellyfin/`
//! (git-ignored). Nothing is uploaded or published.
//!
//! One zip per Jellyfin version, because a plugin built for one server ABI
//! doesn't load on the other:
//!
//! ```text
//! lumara-companion_0.1.0.12.zip   Jellyfin 12.x  (net10.0, targetAbi 12.0.0.0)
//! lumara-companion_0.1.0.11.zip   Jellyfin 10.11 (net9.0,  targetAbi 10.11.0.0)
//!   Jellyfin.Plugin.LumaraCompanion.dll   GPL-3.0 plugin
//!   LICENSE                               GPL-3.0 text
//!   meta.json                             plugin metadata Jellyfin reads
//!   lumara-web/                           Lumara Web: a separate MPL-2.0 program
//!     LICENSE.txt                         MPL-2.0 text (the repository's LICENSE)
//!     THIRD_PARTY_NOTICES/                licenses of everything Lumara Web bundles
//!     index.html, assets/...
//! ```
//!
//! Lumara Web sits in its own folder with its own license and is served over
//! HTTP by the plugin; it is never compiled into the DLL (CLAUDE.md §4a).
//!
//! Also writes `manifest.json` (a Jellyfin plugin repository listing with MD5
//! checksums, which is what Jellyfin verifies) and `SHA256SUMS.txt`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use md5::Digest as _;

/// Plugin id (must match `Plugin.cs`).
const PLUGIN_GUID: &str = "f71150e9-169e-45da-87d0-68dee97fd2e3";
/// Placeholder for local builds; the release workflow passes the GitHub
/// Releases download address (`--base-url`).
const DEFAULT_BASE_URL: &str = "https://example.invalid/lumara-companion/releases";

struct Target {
    tfm: &'static str,
    abi: &'static str,
    label: &'static str,
    /// Fourth version component (see the csproj).
    rev: &'static str,
}

const TARGETS: [Target; 2] = [
    Target {
        tfm: "net10.0",
        abi: "12.0.0.0",
        label: "Jellyfin 12",
        rev: "12",
    },
    Target {
        tfm: "net9.0",
        abi: "10.11.0.0",
        label: "Jellyfin 10.11",
        rev: "11",
    },
];

/// Entry point.
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let what = args.first().map(String::as_str).unwrap_or("");
    match what {
        "web" => return package_web(root),
        "webos" => return crate::webos::package(root, args),
        "webos-probe" => return crate::webos::package_probe(root, args),
        "jellyfin-plugin" => {}
        _ => {
            return Err(format!(
                "unknown package '{what}'. Available: web, webos, webos-probe, jellyfin-plugin (the other platforms arrive with their phases)"
            ));
        }
    }
    let base_url = flag(args, "--base-url").unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    // Release tags: `plugin-jellyfin-v1.0.0` in this repo's own releases, `v1.0.0`
    // in the public Lumara-Companion-Jellyfin repo (see `plugin_repo.rs`).
    let tag_prefix = flag(args, "--tag-prefix").unwrap_or_else(|| "plugin-jellyfin-v".to_string());
    // The catalogue picture Jellyfin shows next to the plugin, if hosted somewhere.
    let image_url = flag(args, "--image-url");
    let out = root.join("dist").join("plugin-jellyfin");
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("clean {}: {e}", out.display()))?;
    }
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;

    let version = version_prefix(root)?;
    let tag = format!("{tag_prefix}{version}");
    // Jellyfin shows each version's changelog in its catalogue, and Lumara
    // shows it in its notifications: the notes themselves, then the release
    // page when the download address is a GitHub one.
    let link = base_url
        .trim_end_matches('/')
        .strip_suffix("/releases/download")
        .map(|repo| format!("Release notes: {repo}/releases/tag/{tag}"));
    let log = fs::read_to_string(root.join("plugins/jellyfin/CHANGELOG.md")).unwrap_or_default();
    let changelog = catalogue_notes(&log, &version, link.as_deref());
    let web = build_web(root, &out, "Lumara/Web")?;
    build_plugin(root)?;

    let mut versions = Vec::new();
    let mut sums = String::new();
    for t in &TARGETS {
        let full = format!("{version}.{}", t.rev);
        let stage = out.join(format!("stage-{}", t.rev));
        stage_files(root, &web, t, &full, &stage)?;
        crate::traces::check(root, &stage)?;
        let zip_name = format!("lumara-companion_{full}.zip");
        let zip_path = out.join(&zip_name);
        zip_dir(&stage, &zip_path)?;
        let bytes = fs::read(&zip_path).map_err(|e| e.to_string())?;
        let md5 = hex(&md5::Md5::digest(&bytes));
        let sha = hex(&sha2::Sha256::digest(&bytes));
        sums.push_str(&format!("{sha}  {zip_name}\n"));
        versions.push(format!(
            "      {{\n        \"version\": \"{full}\",\n        \"changelog\": {changelog},\n        \"targetAbi\": \"{abi}\",\n        \"sourceUrl\": \"{base}/{tag}/{zip_name}\",\n        \"checksum\": \"{md5}\",\n        \"timestamp\": \"{ts}\"\n      }}",
            abi = t.abi,
            base = base_url.trim_end_matches('/'),
            ts = timestamp(),
        ));
        fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;
        println!(
            "  {zip_name}  ({}, {:.1} MB)",
            t.label,
            bytes.len() as f64 / 1_048_576.0
        );
    }
    let manifest = format!(
        "[\n  {{\n    \"guid\": \"{PLUGIN_GUID}\",\n    \"name\": \"Lumara Companion\",\n    \"overview\": \"Lumara Web, Seerr requests, the *arr calendar and downloads, kept on your server\",\n    \"description\": \"Hosts Lumara Web, syncs Lumara settings, brings Seerr requests, the *arr calendar and downloads to Lumara apps, and keeps every integration key on your server.\",\n    \"owner\": \"Lumara\",\n    \"category\": \"General\",\n{image}    \"versions\": [\n{}\n    ]\n  }}\n]\n",
        versions.join(",\n"),
        image = image_url
            .as_deref()
            .map(|u| format!("    \"imageUrl\": \"{u}\",\n"))
            .unwrap_or_default(),
    );
    fs::write(out.join("manifest.json"), manifest).map_err(|e| e.to_string())?;
    fs::write(out.join("SHA256SUMS.txt"), sums).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(out.join("web-build"));
    println!(
        "✔ Packages, manifest.json and SHA256SUMS.txt in {}",
        out.display()
    );
    if base_url == DEFAULT_BASE_URL {
        println!(
            "  (manifest download links use a placeholder; pass --base-url once the releases repo exists)"
        );
    }
    Ok(())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// `<VersionPrefix>` from the plugin csproj (e.g. "0.1.0").
fn version_prefix(root: &Path) -> Result<String, String> {
    let csproj = root.join(
        "plugins/jellyfin/Jellyfin.Plugin.LumaraCompanion/Jellyfin.Plugin.LumaraCompanion.csproj",
    );
    let text = fs::read_to_string(&csproj).map_err(|e| format!("read csproj: {e}"))?;
    let start = text
        .find("<VersionPrefix>")
        .ok_or("csproj has no <VersionPrefix>")?
        + "<VersionPrefix>".len();
    let end = text[start..].find('<').ok_or("bad <VersionPrefix>")? + start;
    Ok(text[start..end].trim().to_string())
}

/// `cargo xtask package web`: Lumara Web on its own, for any static web host
/// (served from the site root; it asks for the server address on first
/// open). Writes `dist/web/Lumara-Web-<version>.zip` and `SHA256SUMS.txt`.
/// Most people get Lumara Web through the Companion plugin instead; this is
/// the per-platform download on the `web-v*` GitHub Release.
fn package_web(root: &Path) -> Result<(), String> {
    let out = root.join("dist").join("web");
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| format!("clean {}: {e}", out.display()))?;
    }
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let version = fs::read_to_string(root.join("platforms/web/VERSION"))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "0.0.0".into());
    let web = build_web(root, &out, "")?;
    let stage = out.join("stage");
    let dest = stage.join(format!("Lumara-Web-{version}"));
    copy_dir(&web, &dest)?;
    copy(&root.join("LICENSE"), &dest.join("LICENSE.txt"))?;
    copy_notices(root, &dest.join("THIRD_PARTY_NOTICES"))?;
    crate::traces::check(root, &stage)?;
    let zip_name = format!("Lumara-Web-{version}.zip");
    let zip_path = out.join(&zip_name);
    zip_dir(&stage, &zip_path)?;
    let bytes = fs::read(&zip_path).map_err(|e| e.to_string())?;
    let sha = hex(&sha2::Sha256::digest(&bytes));
    fs::write(out.join("SHA256SUMS.txt"), format!("{sha}  {zip_name}\n"))
        .map_err(|e| e.to_string())?;
    fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(out.join("web-build"));
    println!(
        "✔ {zip_name} ({:.1} MB) and SHA256SUMS.txt in {}",
        bytes.len() as f64 / 1_048_576.0,
        out.display()
    );
    Ok(())
}

/// Third-party licenses for everything Lumara Web ships: the vendored player
/// libraries (hls.js, libpgs) and the Rust crates compiled into it
/// (`RUST_CRATES.txt`, see `cargo xtask notices`).
pub(crate) fn copy_notices(root: &Path, notices: &Path) -> Result<(), String> {
    let vendor = root.join("crates/lumara-ui/assets/vendor");
    copy(&vendor.join("NOTICE.txt"), &notices.join("NOTICE.txt"))?;
    fs::write(
        notices.join("RUST_CRATES.txt"),
        crate::notices::rust_notices(root)?,
    )
    .map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&vendor).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let lic = entry.path().join("LICENSE");
        if lic.exists() {
            let name = format!("{}.LICENSE.txt", entry.file_name().to_string_lossy());
            copy(&lic, &notices.join(name))?;
        }
    }
    Ok(())
}

/// Bundles Lumara Web under `base_path` (`"Lumara/Web"` inside the plugin,
/// `""` for the site root). Clears dx's asset folder first: dx copies
/// everything in it, so old builds would otherwise ride along.
fn build_web(root: &Path, out: &Path, base_path: &str) -> Result<PathBuf, String> {
    println!("→ Building Lumara Web");
    let stale = root.join("target/dx/lumara-app/release/web/public/assets");
    let _ = fs::remove_dir_all(&stale);
    let web_out = out.join("web-build");
    let mut dx = Command::new("dx");
    dx.env(
        "CARGO_ENCODED_RUSTFLAGS",
        crate::traces::rustflags(root, &[]),
    );
    dx.current_dir(root).args([
        "bundle",
        "--release",
        "--platform",
        "web",
        "--package",
        "lumara-app",
    ]);
    if !base_path.is_empty() {
        dx.args(["--base-path", base_path]);
    }
    dx.arg("--out-dir").arg(&web_out);
    run_step(dx, "dx bundle")?;
    let public = web_out.join("public");
    if !public.join("index.html").exists() {
        return Err("dx bundle produced no index.html".into());
    }
    Ok(public)
}

fn build_plugin(root: &Path) -> Result<(), String> {
    println!("→ Building the plugin (net10.0 + net9.0)");
    let mut dotnet = Command::new("dotnet");
    dotnet
        .current_dir(root)
        .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
        .env("DOTNET_NOLOGO", "1")
        // Neutral paths in the DLL, for the same reason as `traces.rs`.
        .arg("build")
        .arg(format!("-p:PathMap={}=/lumara", root.display()))
        .args(["plugins/jellyfin/Jellyfin.Plugin.LumaraCompanion/Jellyfin.Plugin.LumaraCompanion.csproj", "-c", "Release"]);
    run_step(dotnet, "dotnet build")
}

fn stage_files(
    root: &Path,
    web: &Path,
    t: &Target,
    version: &str,
    stage: &Path,
) -> Result<(), String> {
    let plugin_dir = root.join("plugins/jellyfin");
    let bin = plugin_dir
        .join("Jellyfin.Plugin.LumaraCompanion/bin/Release")
        .join(t.tfm);
    fs::create_dir_all(stage).map_err(|e| e.to_string())?;
    copy(
        &bin.join("Jellyfin.Plugin.LumaraCompanion.dll"),
        &stage.join("Jellyfin.Plugin.LumaraCompanion.dll"),
    )?;
    copy(&plugin_dir.join("LICENSE"), &stage.join("LICENSE"))?;
    let meta = format!(
        "{{\n  \"guid\": \"{PLUGIN_GUID}\",\n  \"name\": \"Lumara Companion\",\n  \"version\": \"{version}\",\n  \"targetAbi\": \"{abi}\",\n  \"overview\": \"Lumara Web, Seerr requests, the *arr calendar and downloads, kept on your server\",\n  \"description\": \"Hosts Lumara Web, syncs Lumara settings, brings Seerr requests, the *arr calendar and downloads to Lumara apps, and keeps every integration key on your server.\",\n  \"category\": \"General\",\n  \"owner\": \"Lumara\",\n  \"changelog\": \"See the release notes.\",\n  \"timestamp\": \"{ts}\",\n  \"status\": \"Active\",\n  \"autoUpdate\": true\n}}\n",
        abi = t.abi,
        ts = timestamp(),
    );
    fs::write(stage.join("meta.json"), meta).map_err(|e| e.to_string())?;

    let web_dest = stage.join("lumara-web");
    copy_dir(web, &web_dest)?;
    copy(&root.join("LICENSE"), &web_dest.join("LICENSE.txt"))?;
    copy_notices(root, &web_dest.join("THIRD_PARTY_NOTICES"))
}

pub(crate) fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("copy {}: {e}", from.display()))
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &dest)?;
        } else {
            copy(&path, &dest)?;
        }
    }
    Ok(())
}

/// Zips a folder (deflate), with forward-slash paths as Jellyfin expects.
fn zip_dir(dir: &Path, zip_path: &Path) -> Result<(), String> {
    let file = fs::File::create(zip_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut stack = vec![dir.to_path_buf()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).map_err(|e| e.to_string())? {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(p);
            }
        }
    }
    files.sort();
    for p in files {
        let rel = p
            .strip_prefix(dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        zip.start_file(rel, options).map_err(|e| e.to_string())?;
        zip.write_all(&fs::read(&p).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// UTC timestamp in ISO 8601 (seconds), without a date library.
pub(crate) fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, (rem / 60) % 60, rem % 60);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

pub(crate) fn run_step(mut cmd: Command, step: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{step}: couldn't start ({e}). Is it installed and on PATH?"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{step} failed ({status})"))
    }
}

/// A version's text in the plugin catalogue, as a JSON string: its changelog
/// entry without the heading (the catalogue shows the version itself), then the
/// link to the release page.
fn catalogue_notes(changelog: &str, version: &str, link: Option<&str>) -> String {
    let notes = crate::release::entry_for(changelog, version)
        .and_then(|e| e.split_once('\n').map(|(_, body)| body.trim().to_string()))
        .filter(|n| !n.is_empty());
    let text = match (notes, link) {
        (Some(n), Some(l)) => format!("{n}\n\n{l}"),
        (Some(n), None) => n,
        (None, Some(l)) => l.to_string(),
        (None, None) => "See the release notes.".to_string(),
    };
    serde_json::Value::from(text).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_carries_the_notes() {
        let log = "# Changelog\n\n## 1.2.1 (2026-12-27)\n\n### Fixes\n\n- **A:** \"one\".\n\n## 1.2.0 (2026-12-25)\n\n- old\n";
        assert_eq!(
            catalogue_notes(log, "1.2.1", Some("Release notes: https://x")),
            r####""### Fixes\n\n- **A:** \"one\".\n\nRelease notes: https://x""####
        );
        assert_eq!(catalogue_notes(log, "9.9.9", Some("L")), "\"L\"");
        assert_eq!(
            catalogue_notes("", "1.0.0", None),
            "\"See the release notes.\""
        );
    }

    #[test]
    fn hex_and_timestamp() {
        assert_eq!(hex(&[0, 15, 255]), "000fff");
        let ts = timestamp();
        assert_eq!(ts.len(), 20);
        assert!(ts.ends_with('Z') && ts.as_bytes()[10] == b'T');
    }
}
