//! # xtask: Lumara's developer CLI
//!
//! Run with `cargo xtask <command>` (the alias lives in `.cargo/config.toml`).
//! Project automation is written in Rust rather than shell scripts so that it
//! behaves identically on the maintainer's Windows PC, on macOS/Linux, and in
//! GitHub Actions.
//!
//! Commands available now:
//! - `setup`: enable the repo's git hooks and report missing tools.
//! - `readme [--check]`: regenerate the README's generated sections from
//!   `meta/*.toml`; `--check` fails if the README is stale (used by CI).
//! - `web-tv [--dev]`: build the TV bundles: WebAssembly restricted to the MVP
//!   so it runs on 2020 TVs, and the JavaScript one LG gets (see `web_tv.rs`).
//! - `package jellyfin-plugin`: the Companion plugin zips with Lumara Web
//!   inside, plus a plugin repository manifest (see `package.rs`).
//! - `package web`: Lumara Web on its own, zipped for static hosting.
//! - `package webos` / `package webos-probe`: LG webOS packages (see `webos.rs`).
//! - `web-repo --out <dir>`, `webos-repo --out <dir>`: the source of Lumara Web
//!   or the LG app for its public repository (see `public_repo.rs`).
//! - `release <platform> <version>`: version, changelog, commit and tag for
//!   one platform's GitHub Release (never pushes; see `release.rs`).
//!
//! Commands reserved for later phases print which phase delivers them, so the
//! CLI surface is discoverable from day one.

// xtask is a terminal tool: printing to stdout/stderr IS its user interface, so
// the workspace-wide "no print" lints (meant for app code) don't apply here.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod homebrew;
mod ipk;
mod notices;
mod package;
mod plugin_repo;
mod public_repo;
mod readme;
mod release;
mod serve;
mod setup;
mod traces;
mod tv_script;
mod web_tv;
mod webos;

use std::path::PathBuf;
use std::process::ExitCode;

/// Usage text shown for `help` and for unknown commands.
const USAGE: &str = "\
Lumara developer CLI

USAGE:
    cargo xtask <COMMAND> [OPTIONS]

COMMANDS:
    setup                 Enable git hooks (.githooks) and check required tools
    readme [--check]      Regenerate README sections from meta/*.toml (--check: fail if stale)
    web-tv [--dev]        Build the TV bundles: JavaScript for webOS, MVP-only WASM for Tizen/Vega
                          (--dev --names keeps function names readable for a profiler)
    package jellyfin-plugin [--base-url URL] [--tag-prefix P] [--image-url URL]
                          Plugin zips (Jellyfin 12 + 10.11) with Lumara Web, manifest.json, SHA256SUMS
    package web           Lumara Web on its own (Lumara-Web-<version>.zip) for static hosting
    package webos [--store | --dev] [--skip-build]
                          LG webOS package (.ipk) in dist/webos. --dev: own app ID, developer panel;
                          --store: the copy for LG's Content Store, which never looks for updates
                          (--dev --wasm packs the WebAssembly bundle, to compare on a TV)
    package webos-probe [--skip-build]
                          Test page that shows what a real LG TV allows (never released)
    web-repo --out <dir>  Lumara Web's source snapshot for the public Lumara-Web repository
    webos-repo --out <dir>
                          The LG app's source snapshot and Homebrew files for its public repository
    release <platform> <version> [--dry-run]
                          Version + changelog + commit + tag for one platform (web, plugin-jellyfin,
                          webos, tizen, android, vega). Never pushes; push the tag to publish.
    release-plan <tag>    (CI) Check a pushed release tag and print workflow outputs
    release-notes <platform> <version>
                          (CI) Print that version's changelog entry
    install <os>          Install a build on a TV/device/emulator       (Phase 9+)
    mock-server [--host ip] [--port n] [--latency ms]
                          Mock Jellyfin server (demo/demo) for UI work and testing
    devlog [--host ip] [--port n]
                          LAN log receiver for maintainer dev builds
    corpus                Generate the codec test-media corpus          (Phase 3)
    notices [--out file]  Third-party notices for the crates in Lumara Web
    emulators             Start the virtual test devices                (Phase 9)
    help                  Show this message
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = args.get(1..).unwrap_or_default();

    let result = match cmd {
        "setup" => setup::run(&workspace_root()),
        "readme" => readme::run(&workspace_root(), rest.iter().any(|a| a == "--check")),
        "web-tv" => web_tv::run_args(&workspace_root(), rest),
        "package" => package::run(&workspace_root(), rest),
        "plugin-repo" => plugin_repo::run(&workspace_root(), rest),
        "web-repo" => public_repo::run(&workspace_root(), &public_repo::WEB, rest),
        "webos-repo" => public_repo::run(&workspace_root(), &public_repo::WEBOS, rest),
        "release" => release::run(&workspace_root(), rest),
        "release-plan" => release::plan(&workspace_root(), rest),
        "release-notes" => release::notes(&workspace_root(), rest),
        "install" => planned(
            cmd,
            "Phase 9 (webOS) / Phase 10 (Tizen) / Phase 11 (Android)",
        ),
        "mock-server" => serve::mock_server(rest),
        "devlog" => serve::devlog(rest),
        "emulators" => planned(cmd, "Phase 9"),
        "corpus" => planned(cmd, "Phase 3"),
        "notices" => notices::run(&workspace_root(), rest),
        "help" | "-h" | "--help" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

/// Reports that a command exists in the CLI design but is delivered in a later phase.
fn planned(cmd: &str, phase: &str) -> Result<(), String> {
    Err(format!(
        "`cargo xtask {cmd}` is planned for {phase} and not implemented yet"
    ))
}

/// The workspace root: the parent of this crate's manifest directory.
///
/// Using `CARGO_MANIFEST_DIR` (set at compile time) instead of the current
/// directory means `cargo xtask` works from any subfolder of the repo.
fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(PathBuf::from)
        .unwrap_or(manifest_dir)
}
