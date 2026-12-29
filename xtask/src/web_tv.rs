//! `cargo xtask web-tv [--dev [--names]]`: build the app bundles for TVs.
//!
//! `--names` keeps readable function names, for a profiler on a real TV.
//!
//! Why this doesn't just call `dx build`:
//! 1. **WASM features.** Since Rust 1.87 the default `wasm32-unknown-unknown`
//!    output uses reference-types, multivalue, bulk-memory and more. 2020 TVs
//!    (webOS 5 = Chromium 68, Tizen 5.5 = Chromium 69) only run the original
//!    WebAssembly "MVP", and even 2023 TVs (Chromium 94) lack reference-types.
//!    Rust's documented fix is a pinned nightly with `-Ctarget-cpu=mvp` and
//!    `-Zbuild-std` (the precompiled std uses the newer features):
//!    <https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html>
//! 2. **dx's optimizer.** `dx` always runs `wasm-opt` with
//!    `--enable-reference-types --enable-bulk-memory ...`, which reintroduces
//!    those features. We run `wasm-opt --mvp-features` ourselves instead.
//! 3. **file:// loading.** Packaged TV apps can't use ES modules from file://,
//!    so the glue is bundled into one classic script (see `crates/lumara-app/tv/boot.js`).
//!
//! Every build is checked with `wasm-tools validate --features mvp`, so a
//! regression fails here instead of on a viewer's TV.
//!
//! 4. **Asset files.** Without `dx`, nothing resolves `asset!()`. The few files a
//!    TV build needs are listed in [`IMAGES`] and [`VENDOR`] and copied under
//!    fixed names, which the app uses when it runs from a package
//!    (`lumara_platform::packaged`).
//!
//! Output, both with `index.html`, `lumara.js`, `brand/` and `vendor/`:
//! - `target/lumara-tv/dist/`: the app as `lumara_bg.wasm`.
//! - `target/lumara-tv/dist-script/`: the same module as JavaScript, for LG TVs,
//!   which take too long to compile WebAssembly (see `tv_script.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::tv_script;

/// Pinned nightly used only for TV builds. Bump deliberately (and re-run the
/// compat matrix). Override with `LUMARA_TV_TOOLCHAIN`.
pub const TV_TOOLCHAIN: &str = "nightly-2026-10-10";

/// Images a TV build shows: (source under `crates/lumara-ui/assets`, name in the bundle).
const IMAGES: [(&str, &str); 6] = [
    ("brand/lumara-mark-96.png", "brand/lumara-mark-96.png"),
    ("brand/lumara-mark-192.webp", "brand/lumara-mark-192.webp"),
    (
        "brand/lumara-splash-plate.webp",
        "brand/lumara-splash-plate.webp",
    ),
    (
        "brand/lumara-page-plate.webp",
        "brand/lumara-page-plate.webp",
    ),
    (
        "brand/lumara-splash-mark.webp",
        "brand/lumara-splash-mark.webp",
    ),
    (
        "brand/lumara-splash-word.webp",
        "brand/lumara-splash-word.webp",
    ),
];

/// A player library turned into one classic script.
struct Vendor {
    /// The ES module, under `crates/lumara-ui/assets/vendor`.
    module: &'static str,
    /// Its worker script, same folder.
    worker: &'static str,
    /// File name in the bundle's `vendor/` folder. Also the key the script
    /// registers itself under in `window.LumaraVendor`.
    name: &'static str,
}

/// Player libraries, loaded by `lumara-platform/src/player.rs` when needed.
const VENDOR: [Vendor; 2] = [
    Vendor {
        module: "hls.js-1.7.3/hls.esm.min.js",
        worker: "hls.js-1.7.3/hls.worker.js",
        name: "hls.js",
    },
    Vendor {
        module: "libpgs-0.9.0/libpgs.js",
        worker: "libpgs-0.9.0/libpgs.worker.js",
        name: "libpgs.js",
    },
];

/// Where the WebAssembly bundle ends up.
pub fn wasm_dist(root: &Path) -> PathBuf {
    root.join("target/lumara-tv/dist")
}

/// Where the JavaScript bundle ends up.
pub fn script_dist(root: &Path) -> PathBuf {
    root.join("target/lumara-tv/dist-script")
}

/// Reads the kind of build from the command line and runs it.
pub fn run_args(root: &Path, args: &[String]) -> Result<(), String> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--names") && !has("--dev") {
        return Err("--names is for developer builds: add --dev".into());
    }
    run(root, has("--dev"), has("--names"))
}

/// Runs the whole pipeline.
fn run(root: &Path, dev: bool, names: bool) -> Result<(), String> {
    let toolchain =
        std::env::var("LUMARA_TV_TOOLCHAIN").unwrap_or_else(|_| TV_TOOLCHAIN.to_string());
    let out = root.join("target").join("lumara-tv");
    let stage = out.join("stage");
    let script_stage = out.join("stage-script");
    let dist = wasm_dist(root);
    let script_dist = script_dist(root);
    for d in [&stage, &script_stage, &dist, &script_dist] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(|e| format!("cannot clean {}: {e}", d.display()))?;
        }
        fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }

    // 1. Compile to MVP-only WebAssembly with a rebuilt std.
    println!("→ compiling (toolchain {toolchain}, target-cpu=mvp, build-std)");
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(root)
        .env("RUSTUP_TOOLCHAIN", &toolchain)
        .env(
            "CARGO_ENCODED_RUSTFLAGS",
            crate::traces::rustflags(
                root,
                &["-Ctarget-cpu=mvp", "--cfg", "getrandom_backend=\"wasm_js\""],
            ),
        )
        .args([
            "build",
            "--package",
            "lumara-app",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm-release",
            "-Zbuild-std=std,panic_abort",
        ]);
    if dev {
        cargo.args(["--features", "devtools"]);
    }
    run_cmd(cargo, "cargo build")?;
    let raw = root.join("target/wasm32-unknown-unknown/wasm-release/lumara-app.wasm");

    // 2. Generate the JS glue. wasm-bindgen-cli must match the library version exactly.
    let wb_version = locked_version(root, "wasm-bindgen")?;
    let wasm_bindgen = find_tool(&format!("wasm-bindgen-{wb_version}"), "wasm-bindgen")
        .ok_or(format!("wasm-bindgen {wb_version} not found. Install with: cargo install --locked wasm-bindgen-cli --version {wb_version}"))?;
    println!("→ wasm-bindgen {wb_version}");
    // The two targets differ in how the page side starts the module.
    for (target, dir) in [("web", &stage), ("bundler", &script_stage)] {
        let mut wb = Command::new(&wasm_bindgen);
        wb.args(["--target", target, "--no-typescript"])
            .args(["--out-name", "lumara", "--out-dir"])
            .arg(dir)
            .arg(&raw);
        run_cmd(wb, "wasm-bindgen")?;
    }

    // 3. Optimize for size without enabling any post-MVP feature.
    let wasm_opt = find_tool("binaryen-", "wasm-opt")
        .ok_or("wasm-opt not found. Install binaryen (or run any `dx build --release` once, which downloads it).")?;
    println!("→ wasm-opt -Oz --mvp-features");
    let mut opt = Command::new(&wasm_opt);
    opt.arg(stage.join("lumara_bg.wasm"))
        .args([
            "--mvp-features",
            "-Oz",
            if names {
                "--debuginfo"
            } else {
                "--strip-debug"
            },
            "--strip-producers",
            "-o",
        ])
        .arg(dist.join("lumara_bg.wasm"));
    run_cmd(opt, "wasm-opt")?;

    // 4. Prove the result runs on a 2020 TV engine.
    println!("→ wasm-tools validate --features mvp");
    let mut validate = Command::new("wasm-tools");
    validate
        .args(["validate", "--features", "mvp"])
        .arg(dist.join("lumara_bg.wasm"));
    run_cmd(
        validate,
        "wasm-tools validate (install with `cargo install --locked wasm-tools`)",
    )?;

    // 5. Bundle polyfills + boot loader + glue into one classic script for Chromium 68.
    let tv_src = root.join("crates/lumara-app/tv");
    for (boot, dir) in [("boot.js", &stage), ("boot-script.js", &script_stage)] {
        for f in [boot, "load.js", "polyfills.js", "warm.js"] {
            fs::copy(tv_src.join(f), dir.join(f)).map_err(|e| format!("cannot stage {f}: {e}"))?;
        }
    }
    let esbuild = find_tool("esbuild-", "esbuild")
        .ok_or("esbuild not found. Install it (npm i -g esbuild) or run any `dx build` once, which downloads it.")?;
    println!("→ esbuild (iife, chrome68)");
    bundle_script(&esbuild, &stage.join("boot.js"), &dist.join("lumara.js"))?;
    fs::copy(tv_src.join("index.html"), dist.join("index.html"))
        .map_err(|e| format!("cannot copy index.html: {e}"))?;

    // 6. Files the app loads by name: images and the player libraries.
    let assets = root.join("crates/lumara-ui/assets");
    for (from, to) in IMAGES {
        copy_into(&assets.join(from), &dist.join(to))?;
    }
    println!("→ player libraries (classic scripts, chrome68)");
    for v in &VENDOR {
        bundle_vendor(&esbuild, &assets.join("vendor"), &stage, &dist, v)?;
    }

    // 7. The same app as JavaScript, for LG.
    make_script_app(&esbuild, &script_stage, &stage, &dist, &script_dist, names)?;
    for shared in ["index.html", "brand", "vendor"] {
        let (from, to) = (dist.join(shared), script_dist.join(shared));
        if from.is_dir() {
            crate::package::copy_dir(&from, &to)?;
        } else {
            copy_into(&from, &to)?;
        }
    }

    let size = |file: PathBuf| fs::metadata(file).map(|m| m.len() / 1024).unwrap_or(0);
    println!(
        "✔ TV bundles ready{}\n  {} (lumara_bg.wasm {} KB)\n  {} ({} {} KB, {} {} KB)",
        if dev {
            " [DEV BUILD: includes devtools, never publish]"
        } else {
            ""
        },
        dist.display(),
        size(dist.join("lumara_bg.wasm")),
        script_dist.display(),
        tv_script::APP_JS,
        size(script_dist.join(tv_script::APP_JS)),
        tv_script::CODE_TXT,
        size(script_dist.join(tv_script::CODE_TXT)),
    );
    Ok(())
}

/// Turns the optimized WebAssembly in `wasm` into the JavaScript bundle in
/// `dist`. `glue` holds wasm-bindgen's `bundler` output, `web` its `web` output.
fn make_script_app(
    esbuild: &Path,
    glue: &Path,
    web: &Path,
    wasm: &Path,
    dist: &Path,
    names: bool,
) -> Result<(), String> {
    let read = |p: &Path| fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()));
    // Both targets describe one module, so the optimized file serves both. If
    // a wasm-bindgen update changes that, the page side wouldn't fit.
    if read(&glue.join("lumara_bg.wasm"))? != read(&web.join("lumara_bg.wasm"))? {
        return Err("wasm-bindgen made different modules for its two targets".into());
    }
    // Only the full Binaryen release has wasm2js; dx downloads a smaller one.
    let wasm2js = find_tool("binaryen-", "wasm2js").ok_or(
        "wasm2js not found. Unpack a Binaryen release (https://github.com/WebAssembly/binaryen/releases) into ~/.dx/tools/binaryen-<version>-full or add its bin folder to PATH.",
    )?;
    println!("→ wasm2js (JavaScript for LG TVs)");
    let translated = glue.join("translated.mjs");
    let mut convert = Command::new(wasm2js);
    convert
        .args(["--mvp-features", "-Oz"])
        .arg(wasm.join("lumara_bg.wasm"))
        .arg("-o")
        .arg(&translated);
    run_cmd(convert, "wasm2js")?;
    let text = String::from_utf8(read(&translated)?).map_err(|e| format!("wasm2js: {e}"))?;
    let app = tv_script::wrap(&text)?;

    let write = |p: PathBuf, content: &[u8]| {
        fs::write(&p, content).map_err(|e| format!("cannot write {}: {e}", p.display()))
    };
    let modules: String = app
        .imports
        .iter()
        .enumerate()
        .map(|(i, path)| format!("import * as m{i} from '{path}';\n"))
        .collect();
    let keys: Vec<String> = app
        .imports
        .iter()
        .enumerate()
        .map(|(i, path)| format!("'{path}': m{i}"))
        .collect();
    write(
        glue.join("modules.js"),
        format!("{modules}export default {{ {} }};\n", keys.join(", ")).as_bytes(),
    )?;
    bundle_script(
        esbuild,
        &glue.join("boot-script.js"),
        &dist.join("lumara.js"),
    )?;

    write(glue.join("app.js"), app.script.as_bytes())?;
    let minified = glue.join("app.min.js");
    let mut es = Command::new(esbuild);
    es.arg(glue.join("app.js"))
        .args(["--target=chrome68", "--log-level=error"])
        .args(["--minify-whitespace", "--minify-syntax"])
        .arg(format!("--minify-identifiers={}", !names))
        .arg(format!("--outfile={}", minified.display()));
    run_cmd(es, "esbuild (app)")?;
    let text = String::from_utf8(read(&minified)?).map_err(|e| format!("esbuild: {e}"))?;
    let (script, code) = tv_script::split(&text)?;
    write(dist.join(tv_script::APP_JS), script.as_bytes())?;
    write(dist.join(tv_script::CODE_TXT), code.as_bytes())?;
    write(dist.join(tv_script::DATA_BIN), &app.data)
}

/// Bundles a script and what it imports into one classic script for Chromium 68.
fn bundle_script(esbuild: &Path, entry: &Path, out: &Path) -> Result<(), String> {
    let mut es = Command::new(esbuild);
    es.arg(entry)
        .args(["--bundle", "--format=iife", "--target=chrome68"])
        .args(["--minify", "--log-level=error"])
        .arg(format!("--outfile={}", out.display()));
    run_cmd(es, "esbuild")
}

/// Turns a library and its worker into one classic script for Chromium 68.
///
/// The worker is converted first and then embedded as text, because a packaged
/// page can only start a worker from a `blob:` it makes itself.
fn bundle_vendor(
    esbuild: &Path,
    vendor: &Path,
    stage: &Path,
    dist: &Path,
    v: &Vendor,
) -> Result<(), String> {
    let dir = stage.join("vendor").join(v.name);
    copy_into(&vendor.join(v.module), &dir.join("library.js"))?;
    let mut worker = Command::new(esbuild);
    worker
        .arg(vendor.join(v.worker))
        .args(["--target=chrome68", "--minify", "--log-level=error"])
        // `.txt` makes the next step import it as a string.
        .arg(format!("--outfile={}", dir.join("worker.txt").display()));
    run_cmd(worker, "esbuild (worker)")?;
    fs::write(dir.join("entry.js"), vendor_entry(v.name))
        .map_err(|e| format!("cannot stage {}: {e}", v.name))?;
    bundle_script(
        esbuild,
        &dir.join("entry.js"),
        &dist.join("vendor").join(v.name),
    )
}

/// The script that registers a library and its worker's source under `name`.
fn vendor_entry(name: &str) -> String {
    format!(
        "import * as library from './library.js';\n\
         import worker from './worker.txt';\n\
         (window.LumaraVendor = window.LumaraVendor || {{}})['{name}'] = {{ library, worker }};\n"
    )
}

/// Copies a file, creating the folder it goes into.
fn copy_into(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy {}: {e}", from.display()))
}

/// Runs a command, turning a non-zero exit into an error naming the step.
fn run_cmd(mut cmd: Command, step: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{step}: could not start ({e})"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{step} failed ({status})"))
    }
}

/// Reads a package's exact version from Cargo.lock.
fn locked_version(root: &Path, package: &str) -> Result<String, String> {
    let lock = fs::read_to_string(root.join("Cargo.lock"))
        .map_err(|e| format!("cannot read Cargo.lock: {e}"))?;
    let needle = format!("name = \"{package}\"\nversion = \"");
    let start = lock
        .find(&needle)
        .ok_or(format!("{package} is not in Cargo.lock"))?
        + needle.len();
    let end = lock[start..].find('"').ok_or("malformed Cargo.lock")? + start;
    Ok(lock[start..end].to_string())
}

/// Finds a tool: first the Dioxus CLI's pinned download cache (`~/.dx/tools/<dir_prefix>*`),
/// then `PATH`. `binary` is the executable name without extension.
fn find_tool(dir_prefix: &str, binary: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{binary}.exe")
    } else {
        binary.to_string()
    };
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(tools) = home.map(|h| h.join(".dx").join("tools"))
        && let Ok(entries) = fs::read_dir(&tools)
    {
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(dir_prefix))
            })
            .collect();
        dirs.sort();
        for d in dirs.iter().rev() {
            for candidate in [d.join(&exe), d.join("bin").join(&exe)] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    let ok = Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    ok.then(|| PathBuf::from(binary))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LG gives a packaged app the origin `file://<app id>-webos` but loads its
    /// files from plain `file://`, so on webOS 5 a policy with only `'self'`
    /// blocks the app's own script and the TV shows a blank page. Desktop
    /// Chrome accepts such a page, so no browser test here can catch it.
    #[test]
    fn the_page_policy_lets_a_tv_load_the_packaged_script() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let page = fs::read_to_string(root.join("crates/lumara-app/tv/index.html")).unwrap();
        let policy = page.split("Content-Security-Policy\" content=\"").nth(1);
        let policy = policy.and_then(|p| p.split('"').next()).unwrap();
        for name in ["default-src", "script-src", "style-src", "font-src"] {
            let sources = policy
                .split(';')
                .find_map(|d| d.trim().strip_prefix(name))
                .unwrap_or_default();
            assert!(sources.split(' ').any(|s| s == "file:"), "{name}");
        }
    }

    /// The app asks for packaged files by name, so a file it names but the
    /// bundle lacks only shows up as a broken picture or player on a TV. Every
    /// `const PACKAGED_*` in the UI crate must be a file this build produces.
    #[test]
    fn the_bundle_has_every_file_the_app_asks_for() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let produced: Vec<String> = IMAGES
            .iter()
            .map(|(_, to)| to.to_string())
            .chain(VENDOR.iter().map(|v| format!("vendor/{}", v.name)))
            .collect();
        let mut asked = 0;
        let mut dirs = vec![root.join("crates/lumara-ui/src")];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap();
                for line in text.lines().filter(|l| l.contains("const PACKAGED_")) {
                    let name = line.split('"').nth(1).unwrap_or_default();
                    assert!(
                        produced.iter().any(|p| p == name),
                        "{}: the TV bundle has no {name}",
                        path.display()
                    );
                    asked += 1;
                }
            }
        }
        assert_eq!(asked, produced.len(), "a bundled file is never used");
    }

    #[test]
    fn sources_of_bundled_files_exist() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/lumara-ui/assets");
        for (from, _) in IMAGES {
            assert!(assets.join(from).exists(), "{from}");
        }
        for v in &VENDOR {
            assert!(
                assets.join("vendor").join(v.module).exists(),
                "{}",
                v.module
            );
            assert!(
                assets.join("vendor").join(v.worker).exists(),
                "{}",
                v.worker
            );
        }
    }
}
