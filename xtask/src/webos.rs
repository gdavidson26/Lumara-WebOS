//! `cargo xtask package webos [--dev [--wasm]] [--skip-build]` and
//! `cargo xtask package webos-probe [--skip-build]`: LG webOS packages.
//!
//! `webos` puts the TV bundle (`web_tv.rs`) in an `.ipk`: the whole app is
//! inside, nothing is loaded from a server. `--dev` includes the developer
//! panel and uses its own app ID and icon, so it installs next to a release.
//! `--wasm` packs the WebAssembly bundle instead of the JavaScript one, to
//! compare the two on a real TV; it's refused without `--dev`.
//! `webos-probe` packages the small test page in `platforms/webos/probe/`.
//! `--skip-build` reuses the last TV bundle.
//!
//! `platforms/webos/appinfo.json` holds what never changes; the ID, title and
//! version are filled in here. The `.ipk` itself is made by LG's
//! `ares-package` (`npm install -g @webos-tools/cli`). Output goes to
//! `dist/webos/` (git-ignored). Nothing is installed, uploaded or published.
//!
//! The finished package is opened again and checked (`ipk.rs`). A release also
//! gets `SHA256SUMS.txt` and the files Homebrew Channel reads (`homebrew.rs`).
//!
//! appinfo.json reference:
//! <https://webostv.developer.lge.com/develop/references/appinfo-json>

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value};
use sha2::Digest as _;

use crate::package::{copy, copy_dir, copy_notices, hex, run_step};

/// Largest package we accept. It's a budget, not an LG limit: the bundle is
/// about 5.5 MB, so a jump past this means something was packed by mistake.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Which package to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Release,
    /// The release again, for LG's Content Store. The only difference is a mark
    /// in the page: LG's store updates the app, so it must not check itself.
    Store,
    Dev,
    Probe,
}

impl Kind {
    /// The app ID. Permanent once published, so release and test builds never share one.
    fn app_id(self) -> String {
        match self {
            Kind::Release | Kind::Store => lumara_core::APP_ID.to_string(),
            Kind::Dev => lumara_core::DEV_APP_ID.to_string(),
            Kind::Probe => format!("{}.probe", lumara_core::APP_ID),
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Release | Kind::Store => "Lumara",
            Kind::Dev => "Lumara DEV",
            Kind::Probe => "Lumara probe",
        }
    }

    /// Output file name without the extension.
    fn file_stem(self, version: &str) -> String {
        match self {
            Kind::Release => format!("Lumara-webOS-{version}"),
            Kind::Store => format!("Lumara-webOS-{version}-store"),
            Kind::Dev => format!("Lumara-webOS-{version}-dev"),
            Kind::Probe => "Lumara-webOS-probe".to_string(),
        }
    }

    /// Whether this package goes to people, rather than to a test TV.
    fn is_public(self) -> bool {
        matches!(self, Kind::Release | Kind::Store)
    }
}

/// `cargo xtask package webos`.
pub fn package(root: &Path, args: &[String]) -> Result<(), String> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let kind = match (has("--dev"), has("--store")) {
        (true, true) => return Err("--dev and --store don't go together".into()),
        (true, false) => Kind::Dev,
        (false, true) => Kind::Store,
        (false, false) => Kind::Release,
    };
    let wasm = args.iter().any(|a| a == "--wasm");
    if wasm && kind != Kind::Dev {
        return Err("--wasm is for comparing on a TV: add --dev".into());
    }
    build_bundle(root, args, kind == Kind::Dev)?;
    make(root, kind, wasm)
}

/// `cargo xtask package webos-probe`.
pub fn package_probe(root: &Path, args: &[String]) -> Result<(), String> {
    build_bundle(root, args, false)?;
    make(root, Kind::Probe, false)
}

fn build_bundle(root: &Path, args: &[String], dev: bool) -> Result<(), String> {
    if args.iter().any(|a| a == "--skip-build") {
        // A dev bundle must never end up in a release package. Only the
        // builder knows which kind it left behind, so releases always rebuild.
        if !dev && !args.iter().any(|a| a == "webos-probe") {
            return Err("--skip-build only works with --dev or webos-probe".into());
        }
        return Ok(());
    }
    // `--dev` and `--names` mean the same there.
    crate::web_tv::run_args(root, args)
}

fn make(root: &Path, kind: Kind, wasm: bool) -> Result<(), String> {
    let platform = root.join("platforms/webos");
    let out = root.join("dist/webos");
    let stage = out.join("stage");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|e| format!("clean {}: {e}", stage.display()))?;
    }
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;

    let template = if kind == Kind::Probe {
        // The probe reads the app's own .wasm, to time it on the TV.
        copy_dir(&platform.join("probe"), &stage)?;
        copy(
            &crate::web_tv::wasm_dist(root).join("lumara_bg.wasm"),
            &stage.join("lumara_bg.wasm"),
        )?;
        platform.join("probe/appinfo.json")
    } else {
        // JavaScript, not WebAssembly: see tv_script.rs.
        let bundle = if wasm {
            crate::web_tv::wasm_dist(root)
        } else {
            crate::web_tv::script_dist(root)
        };
        copy_dir(&bundle, &stage)?;
        copy(
            &root.join("crates/lumara-ui/assets/brand/lumara-splash-1920x1080.png"),
            &stage.join("splash.png"),
        )?;
        copy(&root.join("LICENSE"), &stage.join("LICENSE.txt"))?;
        copy_notices(root, &stage.join("THIRD_PARTY_NOTICES"))?;
        platform.join("appinfo.json")
    };
    let suffix = if kind.is_public() { "" } else { "-dev" };
    for icon in ["icon", "largeIcon"] {
        copy(
            &platform.join(format!("icons/{icon}{suffix}.png")),
            &stage.join(format!("{icon}.png")),
        )?;
    }
    let version = version(root)?;
    let template = fs::read_to_string(&template).map_err(|e| format!("appinfo.json: {e}"))?;
    let info = app_info(&template, kind, &version)?;
    check_files(&info, &stage)?;
    if kind != Kind::Probe {
        let page = stage.join("index.html");
        let html = fs::read_to_string(&page).map_err(|e| format!("index.html: {e}"))?;
        let mut html = stamp(&html, "lumara-version", &version)?;
        if kind == Kind::Store {
            html = stamp(&html, "lumara-store", "yes")?;
        }
        fs::write(&page, html).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(stage.join("appinfo.json"), text + "\n").map_err(|e| e.to_string())?;

    // ares-package names the file itself (<id>_<version>_all.ipk).
    let made = out.join(format!("{}_{version}_all.ipk", kind.app_id()));
    let _ = fs::remove_file(&made);
    let mut ares = Command::new(ares("ares-package"));
    // By default ares-package minifies every script again. Our bundles are
    // already small, and the package should hold the exact files the tests ran.
    // (3.2.6 accepts this flag but its --help doesn't list it.)
    ares.arg("--no-minify")
        .arg(&stage)
        .arg("--outdir")
        .arg(&out);
    run_step(ares, "ares-package (npm install -g @webos-tools/cli)")?;
    let mark = if wasm { "-wasm" } else { "" };
    let ipk = out.join(format!("{}{mark}.ipk", kind.file_stem(&version)));
    fs::rename(&made, &ipk).map_err(|e| format!("ares-package made no {}: {e}", made.display()))?;
    fs::remove_dir_all(&stage).map_err(|e| e.to_string())?;

    let bytes = fs::read(&ipk).map_err(|e| e.to_string())?;
    let size = bytes.len() as u64;
    if size > MAX_BYTES {
        return Err(format!(
            "{} is {:.1} MB, over the 10 MB budget",
            ipk.display(),
            size as f64 / 1_048_576.0
        ));
    }
    let sha256 = hex(&sha2::Sha256::digest(&bytes));
    let inside = crate::ipk::check(root, &ipk, &kind.app_id(), &version, kind.is_public())?;
    // LG's store has its own listing; these files are for Homebrew.
    if kind == Kind::Release {
        let file = format!("{}.ipk", kind.file_stem(&version));
        let package = crate::homebrew::Package {
            info: &info,
            file: &file,
            sha256: &sha256,
            bytes: size,
            installed: inside.installed,
        };
        let manifest = package.manifest_name();
        let text = pretty(&package.manifest())?;
        let sums = format!(
            "{sha256}  {file}\n{}  {manifest}\n",
            hex(&sha2::Sha256::digest(text.as_bytes()))
        );
        for (name, text) in [
            (manifest.as_str(), text),
            ("apps.json", pretty(&package.list())?),
            ("SHA256SUMS.txt", sums),
        ] {
            fs::write(out.join(name), text).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    println!(
        "✔ {} ({}, {:.1} MB, {} files, {:.1} MB on the TV)\n  SHA-256 {sha256}",
        ipk.display(),
        kind.app_id(),
        size as f64 / 1_048_576.0,
        inside.files,
        inside.installed as f64 / 1_048_576.0,
    );
    Ok(())
}

fn pretty(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value)
        .map(|t| t + "\n")
        .map_err(|e| e.to_string())
}

/// npm installs its commands as `.cmd` files on Windows, which `Command`
/// doesn't find by their plain name.
fn ares(name: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("{name}.cmd"))
    } else {
        PathBuf::from(name)
    }
}

/// `platforms/webos/VERSION`. Before the first release that's 0.0.0.
fn version(root: &Path) -> Result<String, String> {
    fs::read_to_string(root.join("platforms/webos/VERSION"))
        .map(|v| v.trim().to_string())
        .map_err(|e| format!("platforms/webos/VERSION: {e}"))
}

/// Fills in the template's ID, title and version, and checks LG's rules for
/// them, so a mistake shows up here instead of as a refused install.
fn app_info(template: &str, kind: Kind, version: &str) -> Result<Map<String, Value>, String> {
    let mut info: Map<String, Value> =
        serde_json::from_str(template).map_err(|e| format!("appinfo.json: {e}"))?;
    let parts: Vec<&str> = version.split('.').collect();
    let number = |p: &&str| p.parse::<u32>().is_ok_and(|n| n.to_string() == **p);
    if parts.len() != 3 || !parts.iter().all(number) {
        return Err(format!(
            "version '{version}' must be three numbers without leading zeros"
        ));
    }
    // From webOS 27 LG refuses apps without the permission list, even an empty one:
    // https://webostv.developer.lge.com/develop/guides/acg-guide
    if !info.get("requiredACG").is_some_and(Value::is_array) {
        return Err("appinfo.json needs a requiredACG list".into());
    }
    for (name, value) in [
        ("id", kind.app_id()),
        ("title", kind.title().to_string()),
        ("version", version.to_string()),
    ] {
        info.insert(name.to_string(), Value::String(value));
    }
    Ok(info)
}

/// Fills one of the page's empty tags, which the app reads when it starts
/// (`lumara_platform::packaged`).
fn stamp(html: &str, name: &str, value: &str) -> Result<String, String> {
    let empty = format!(r#"<meta name="{name}" content="">"#);
    if html.matches(&empty).count() != 1 {
        return Err(format!("index.html must have {empty} exactly once"));
    }
    let filled = format!(r#"<meta name="{name}" content="{value}">"#);
    Ok(html.replace(&empty, &filled))
}

/// Every file the manifest names must be in the package.
fn check_files(info: &Map<String, Value>, stage: &Path) -> Result<(), String> {
    for name in ["main", "icon", "largeIcon", "splashBackground"] {
        if let Some(file) = info.get(name).and_then(Value::as_str)
            && !stage.join(file).is_file()
        {
            return Err(format!(
                "appinfo.json names {file} ({name}), which isn't in the package"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "{\"type\":\"web\",\"requiredACG\":[]}";

    /// A manifest from `platforms/webos`, or `None` in the public Lumara-Web
    /// snapshot, which has this tool but not the TV folders (`public_repo.rs`).
    fn manifest(name: &str) -> Option<String> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../platforms/webos")
            .join(name);
        file.exists().then(|| fs::read_to_string(file).unwrap())
    }

    #[test]
    fn the_page_gets_its_marks_once() {
        let page = include_str!("../../crates/lumara-app/tv/index.html");
        let stamped = stamp(page, "lumara-version", "1.2.3").unwrap();
        assert!(stamped.contains(r#"<meta name="lumara-version" content="1.2.3">"#));
        assert!(stamp(&stamped, "lumara-version", "1.2.4").is_err());
        // The store mark is separate, and empty unless asked for.
        assert!(stamped.contains(r#"<meta name="lumara-store" content="">"#));
        let store = stamp(&stamped, "lumara-store", "yes").unwrap();
        assert!(store.contains(r#"<meta name="lumara-store" content="yes">"#));
    }

    #[test]
    fn the_store_package_is_the_same_app_under_another_file_name() {
        assert_eq!(Kind::Store.app_id(), Kind::Release.app_id());
        assert_eq!(Kind::Store.title(), Kind::Release.title());
        assert_ne!(
            Kind::Store.file_stem("1.0.0"),
            Kind::Release.file_stem("1.0.0")
        );
    }

    #[test]
    fn both_manifests_are_complete() {
        for (file, kind) in [
            ("appinfo.json", Kind::Release),
            ("appinfo.json", Kind::Dev),
            ("probe/appinfo.json", Kind::Probe),
        ] {
            let Some(template) = manifest(file) else {
                return;
            };
            let info = app_info(&template, kind, "1.2.0").unwrap();
            for name in ["id", "title", "version", "type", "main", "icon"] {
                assert!(info.get(name).is_some_and(Value::is_string), "{name}");
            }
            // Without this LG's own history handling swallows Back.
            assert_eq!(info["disableBackHistoryAPI"], true);
            // LG shows at most 60 characters.
            let description = info.get("appDescription").and_then(Value::as_str);
            assert!(description.unwrap_or_default().len() <= 60);
        }
    }

    #[test]
    fn the_three_builds_install_side_by_side() {
        let ids = [Kind::Release, Kind::Dev, Kind::Probe].map(Kind::app_id);
        assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    }

    #[test]
    fn versions_follow_lgs_rules() {
        assert!(app_info(MINIMAL, Kind::Release, "0.1.0").is_ok());
        for bad in ["1.0", "1.0.0.0", "01.0.0", "1.0.0-dev", ""] {
            assert!(app_info(MINIMAL, Kind::Release, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_manifest_without_permissions_is_refused() {
        assert!(app_info("{\"type\":\"web\"}", Kind::Release, "1.0.0").is_err());
    }
}
