//! `cargo xtask web-repo --out <dir>` and `cargo xtask webos-repo --out <dir>`:
//! bring a checkout of an app's public repository (**Lumara-Web**,
//! **Lumara-WebOS**) up to date with this repo.
//!
//! Why it exists: MPL-2.0 (§3.2) asks that anyone who gets Lumara's built files
//! can get their source. This repo stays private for now, so each app's public
//! repo carries a source snapshot of exactly the files that app is built from,
//! and its GitHub Releases hold the matching files.
//!
//! What it does:
//! 1. Refuses to run when any published path has uncommitted changes, so the
//!    snapshot is always one commit of this repo (printed for the commit
//!    message over there).
//! 2. Empties `<dir>` (keeping `.git`) and extracts the app's paths at `HEAD`
//!    with `git archive`, so ignored or untracked files can never leak into it.
//! 3. Moves the repo's own front page from `platforms/<os>/repo/` (README,
//!    SECURITY.md, `.gitignore`, CI workflow) to the root, copies the app's
//!    changelog to `CHANGELOG.md`, empties the release notes in progress, and
//!    points the links that name this private repo at the public one
//!    ([`retarget`]).
//! 4. For the LG app, adds `apps.json`, the list Homebrew Channel reads
//!    (`homebrew.rs`), from the release package in `dist/webos/`.
//!
//! It never commits, pushes or publishes; the steps after it are in
//! CONTRIBUTING.md ("Releasing a platform").

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// What every app is built from (the workspace, the crates, the build CLI and
/// the mock server that the adapter tests use), plus the license and legal
/// texts. Every app also has the others' changelogs and version in it
/// (`lumara-ui/src/whats_new.rs`), so those come along; the plugin, the other
/// platforms' folders and the private working notes don't.
const SHARED: [&str; 18] = [
    ".cargo",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    "deny.toml",
    "LICENSE",
    "NOTICE",
    "CODE_OF_CONDUCT.md",
    "crates",
    "tools/lumara-mock",
    "xtask",
    "legal",
    "platforms/web/CHANGELOG.md",
    "platforms/web/VERSION",
    "platforms/webos/CHANGELOG.md",
    NEXT[0],
    NEXT[1],
];

/// Release notes in progress. Test builds show them, so the files must exist
/// over there too, but emptied: they're about things nobody has yet.
const NEXT: [&str; 2] = [
    "platforms/webos/UNRELEASED.md",
    "platforms/_shared/UNRELEASED.md",
];

/// In an install guide until the first release.
const UNRELEASED: &str = "**not been released**";

/// The files whose links name this repo and are rewritten to the public one.
/// (Each public repo has its own SECURITY.md in its front page folder.)
const RETARGET: [&str; 1] = ["Cargo.toml"];

/// An app with a public repository.
pub struct App {
    /// "Lumara Web", for messages.
    name: &'static str,
    /// The repository's GitHub name.
    pub repo: &'static str,
    /// The app's own folder; its `repo/` holds the public root files.
    folder: &'static str,
    /// Paths besides [`SHARED`].
    more: &'static [&'static str],
    /// Files made by packaging that belong in the repository's root.
    made: &'static [&'static str],
    /// Whether the folder's `INSTALL.md` also goes in the root.
    guide: bool,
}

/// Lumara Web.
pub const WEB: App = App {
    name: "Lumara Web",
    repo: "gdavidson26/Lumara-Web",
    folder: "platforms/web",
    more: &[],
    made: &[],
    // Its server installs it: the plugin's README says how.
    guide: false,
};

/// The LG app. Its tests run the bundle in old Chromium versions.
pub const WEBOS: App = App {
    name: "Lumara for LG webOS",
    repo: "gdavidson26/Lumara-WebOS",
    folder: "platforms/webos",
    more: &["tests/compat"],
    made: &["dist/webos/apps.json"],
    guide: true,
};

/// Entry point.
pub fn run(root: &Path, app: &App, args: &[String]) -> Result<(), String> {
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .ok_or("usage: cargo xtask web-repo|webos-repo --out <public repo checkout>")?;
    let out = Path::new(out);
    if !out.join(".git").exists() {
        return Err(format!("{} is not a git checkout", out.display()));
    }
    // Before anything is emptied.
    for made in app.made {
        if !root.join(made).is_file() {
            return Err(format!(
                "{made} is missing: package the release first (cargo xtask package webos)"
            ));
        }
    }

    if app.guide {
        let guide = root.join(app.folder).join("INSTALL.md");
        let text = fs::read_to_string(&guide).map_err(|e| format!("{}: {e}", guide.display()))?;
        if text.contains(UNRELEASED) {
            println!(
                "  note: INSTALL.md still says the app hasn't been released. Change that first."
            );
        }
    }

    let mut paths = SHARED.to_vec();
    paths.push(app.folder);
    paths.extend(app.more);
    let dirty = git(root, &["status", "--porcelain", "--"], &paths)?;
    if !dirty.trim().is_empty() {
        return Err(format!(
            "commit these first, the snapshot must match a commit:\n{dirty}"
        ));
    }
    let commit = git(root, &["rev-parse", "HEAD"], &[])?.trim().to_string();

    clear(out)?;
    extract(root, out, &paths)?;

    // The public repo's own root files.
    let front = out.join(app.folder).join("repo");
    copy_tree(&front, out)?;
    fs::remove_dir_all(&front).map_err(|e| format!("{}: {e}", front.display()))?;
    let own = out.join(app.folder).join("UNRELEASED.md");
    if own.exists() && !NEXT.iter().any(|n| own == out.join(n)) {
        fs::remove_file(&own).map_err(|e| format!("{}: {e}", own.display()))?;
    }
    for rel in NEXT {
        let p = out.join(rel);
        fs::write(&p, "# Unreleased\n").map_err(|e| format!("{}: {e}", p.display()))?;
    }
    fs::copy(
        out.join(app.folder).join("CHANGELOG.md"),
        out.join("CHANGELOG.md"),
    )
    .map_err(|e| format!("CHANGELOG.md: {e}"))?;
    if app.guide {
        fs::copy(
            out.join(app.folder).join("INSTALL.md"),
            out.join("INSTALL.md"),
        )
        .map_err(|e| format!("INSTALL.md: {e}"))?;
    }
    for rel in RETARGET {
        let p = out.join(rel);
        let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        fs::write(&p, retarget(&text, app.repo)).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    for made in app.made {
        let name = Path::new(made).file_name().unwrap_or_default();
        fs::copy(root.join(made), out.join(name)).map_err(|e| format!("{made}: {e}"))?;
    }

    println!(
        "✔ {} now holds {}'s source at {commit}",
        out.display(),
        app.name
    );
    println!("  Next: review `git -C <dir> status`, commit (name the commit above), push main.");
    Ok(())
}

/// Runs git in `root` and returns its output.
fn git(root: &Path, args: &[&str], paths: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .current_dir(root)
        .args(args)
        .args(paths)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Removes everything in the checkout except `.git`.
fn clear(out: &Path) -> Result<(), String> {
    for entry in fs::read_dir(out).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name() == ".git" {
            continue;
        }
        let p = entry.path();
        let r = if p.is_dir() {
            fs::remove_dir_all(&p)
        } else {
            fs::remove_file(&p)
        };
        r.map_err(|e| format!("remove {}: {e}", p.display()))?;
    }
    Ok(())
}

/// `git archive HEAD <paths>` unpacked into `out` (committed files only).
fn extract(root: &Path, out: &Path, paths: &[&str]) -> Result<(), String> {
    let archive = Command::new("git")
        .current_dir(root)
        .args(["archive", "--format=tar", "HEAD", "--"])
        .args(paths)
        .output()
        .map_err(|e| format!("git archive: {e}"))?;
    if !archive.status.success() {
        return Err(format!(
            "git archive: {}",
            String::from_utf8_lossy(&archive.stderr)
        ));
    }
    let mut tar = Command::new("tar")
        .args(["-x", "-f", "-", "-C"])
        .arg(out)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("tar: {e}"))?;
    tar.stdin
        .take()
        .ok_or("tar: no stdin")?
        .write_all(&archive.stdout)
        .map_err(|e| format!("tar: {e}"))?;
    let status = tar.wait().map_err(|e| format!("tar: {e}"))?;
    if !status.success() {
        return Err("tar failed to unpack the snapshot".into());
    }
    Ok(())
}

/// Copies a folder's contents into another, keeping the layout.
fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    for entry in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = dst.join(entry.file_name());
        if entry.path().is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Points links at this private repo (`gdavidson26/Lumara`, not the
/// `Lumara-…` repos) at the public one, `repo`. Pure, for tests.
fn retarget(text: &str, repo: &str) -> String {
    const NAME: &str = "gdavidson26/Lumara";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(NAME) {
        let after = &rest[i + NAME.len()..];
        out.push_str(&rest[..i]);
        let other_repo = after
            .chars()
            .next()
            .is_some_and(|c| c == '-' || c == '_' || c.is_ascii_alphanumeric());
        out.push_str(if other_repo { NAME } else { repo });
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retarget_changes_only_this_repo() {
        let text = "repository = \"https://github.com/gdavidson26/Lumara\"\n\
                    [report](https://github.com/gdavidson26/Lumara/security/advisories/new)\n\
                    `--repo gdavidson26/Lumara`.\n\
                    plugin: gdavidson26/Lumara-Companion-Jellyfin";
        let done = retarget(text, WEB.repo);
        assert!(done.contains("\"https://github.com/gdavidson26/Lumara-Web\""));
        assert!(done.contains("gdavidson26/Lumara-Web/security/advisories/new"));
        assert!(done.contains("`--repo gdavidson26/Lumara-Web`"));
        assert!(done.contains("gdavidson26/Lumara-Companion-Jellyfin"));
        assert!(!done.contains("Lumara-Web-Web"));
    }

    #[test]
    fn retarget_leaves_other_text_alone() {
        assert_eq!(retarget("no links here", WEB.repo), "no links here");
        assert_eq!(retarget("gdavidson26/Lumara", WEBOS.repo), WEBOS.repo);
    }

    /// Every file the code reads from outside its own folder must be in the
    /// snapshot, or the public repository wouldn't build. (After Lumara Web
    /// 1.0.1 it wouldn't have: the app had started to read the LG changelog.)
    #[test]
    fn the_snapshot_has_every_file_the_code_reads() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        for dir in ["crates", "xtask/src", "tools/lumara-mock"] {
            rust_files(&root.join(dir), &mut files);
        }
        assert!(files.len() > 100);
        let mut checked = 0;
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            for part in text.split("include_str!(\"").skip(1) {
                let Some((path, _)) = part.split_once('"') else {
                    continue;
                };
                let Some(at) = ["platforms/", "plugins/", "docs/", "meta/", "tests/"]
                    .iter()
                    .find_map(|d| path.find(d))
                else {
                    continue;
                };
                let path = &path[at..];
                checked += 1;
                assert!(
                    SHARED.contains(&path),
                    "{} reads {path}, which no public repository has",
                    file.display()
                );
            }
        }
        assert!(checked >= 5);
    }

    fn rust_files(dir: &Path, into: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_files(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs") {
                into.push(path);
            }
        }
    }
}
