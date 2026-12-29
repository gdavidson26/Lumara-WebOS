//! Releasing one platform at a time.
//!
//! Every platform (Lumara Web, the Jellyfin plugin, webOS, Tizen, Android,
//! Vega) has its own version, tag (`<platform>-v<version>`), changelog and
//! GitHub Release, so a webOS user downloads only the webOS package.
//!
//! - `cargo xtask release <platform> <version> [--dry-run]` (run on `dev`,
//!   by the maintainer or Claude): checks the tree is clean, not on `main`,
//!   and the tag is new; writes the version; moves the platform's
//!   `UNRELEASED.md` highlights (plus any shared highlights from
//!   `platforms/_shared/UNRELEASED.md` that platform hasn't released yet)
//!   into its `CHANGELOG.md`; resets `UNRELEASED.md`; commits
//!   `chore(release): <platform> v<version>` and creates an annotated tag.
//!   **It never pushes.** The maintainer pushes the branch and the tag, which
//!   starts `.github/workflows/release.yml`.
//! - `cargo xtask release-plan <tag>` (CI): checks a pushed tag against the
//!   version file and changelog and prints the GitHub Actions outputs.
//! - `cargo xtask release-notes <platform> <version>` (CI): prints that
//!   version's changelog entry, the top of the GitHub Release notes.
//!
//! Shared highlights stay in `platforms/_shared/UNRELEASED.md` after a
//! release because every platform ships them; a platform's release takes the
//! ones that arrived since its last one, so each line reaches each platform
//! exactly once. A platform's *first* release takes none: to someone who never
//! had the app, a year of shared changes and fixes says nothing. Its own
//! `UNRELEASED.md` introduces the app instead.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sections of an UNRELEASED file, in release-notes order.
const SECTIONS: [&str; 3] = ["Features", "Improvements", "Fixes"];

/// Where a platform keeps its version.
#[derive(Clone, Copy)]
enum VersionFile {
    /// A `VERSION` file holding just the version.
    Plain(&'static str),
    /// `<VersionPrefix>` in the plugin's csproj.
    Csproj(&'static str),
}

/// One releasable platform.
struct Platform {
    id: &'static str,
    /// Release title prefix ("Lumara Web").
    title: &'static str,
    /// Branch prefix: work on `<branch>/dev`, releases from `<branch>/main`.
    branch: &'static str,
    version: VersionFile,
    unreleased: &'static str,
    changelog: &'static str,
    /// Takes highlights from `platforms/_shared/UNRELEASED.md` (code in `crates/`).
    shared: bool,
    /// None when its packaging exists; otherwise the phase that builds it.
    built_in: Option<&'static str>,
}

const PLATFORMS: [Platform; 6] = [
    Platform {
        id: "web",
        title: "Lumara Web",
        branch: "Lumara-Web",
        version: VersionFile::Plain("platforms/web/VERSION"),
        unreleased: "platforms/web/UNRELEASED.md",
        changelog: "platforms/web/CHANGELOG.md",
        shared: true,
        built_in: None,
    },
    Platform {
        id: "plugin-jellyfin",
        title: "Lumara Companion for Jellyfin",
        branch: "Lumara-Jellyfin",
        version: VersionFile::Csproj(
            "plugins/jellyfin/Jellyfin.Plugin.LumaraCompanion/Jellyfin.Plugin.LumaraCompanion.csproj",
        ),
        unreleased: "plugins/jellyfin/UNRELEASED.md",
        changelog: "plugins/jellyfin/CHANGELOG.md",
        shared: false,
        built_in: None,
    },
    Platform {
        id: "webos",
        title: "Lumara for LG webOS",
        branch: "Lumara-WebOS",
        version: VersionFile::Plain("platforms/webos/VERSION"),
        unreleased: "platforms/webos/UNRELEASED.md",
        changelog: "platforms/webos/CHANGELOG.md",
        shared: true,
        built_in: None,
    },
    Platform {
        id: "tizen",
        title: "Lumara for Samsung Tizen",
        branch: "Lumara-Tizen",
        version: VersionFile::Plain("platforms/tizen/VERSION"),
        unreleased: "platforms/tizen/UNRELEASED.md",
        changelog: "platforms/tizen/CHANGELOG.md",
        shared: true,
        built_in: Some("Phase 10"),
    },
    Platform {
        id: "android",
        title: "Lumara for Android",
        branch: "Lumara-Android",
        version: VersionFile::Plain("platforms/android/VERSION"),
        unreleased: "platforms/android/UNRELEASED.md",
        changelog: "platforms/android/CHANGELOG.md",
        shared: true,
        built_in: Some("Phase 11"),
    },
    Platform {
        id: "vega",
        title: "Lumara for Fire TV (Vega OS)",
        branch: "Lumara-Vega",
        version: VersionFile::Plain("platforms/vega/VERSION"),
        unreleased: "platforms/vega/UNRELEASED.md",
        changelog: "platforms/vega/CHANGELOG.md",
        shared: true,
        built_in: Some("Phase 13"),
    },
];

const SHARED_UNRELEASED: &str = "platforms/_shared/UNRELEASED.md";

fn platform(id: &str) -> Result<&'static Platform, String> {
    PLATFORMS.iter().find(|p| p.id == id).ok_or_else(|| {
        let ids: Vec<&str> = PLATFORMS.iter().map(|p| p.id).collect();
        format!("unknown platform '{id}'. Platforms: {}", ids.join(", "))
    })
}

/// `x.y.z` or `x.y.z-pre.N` (Semantic Versioning, no build metadata).
pub fn valid_version(v: &str) -> bool {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
        && pre.is_none_or(|p| {
            !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        })
}

/// Splits a tag such as `plugin-jellyfin-v1.2.3` into platform and version.
pub fn parse_tag(tag: &str) -> Option<(&str, &str)> {
    let at = tag.rfind("-v")?;
    let (id, version) = (&tag[..at], &tag[at + 2..]);
    (!id.is_empty() && valid_version(version)).then_some((id, version))
}

/// Pre-1.0 and pre-release versions are marked as GitHub pre-releases.
pub fn is_prerelease(version: &str) -> bool {
    version.starts_with("0.") || version.contains('-')
}

/// Bullet lines per section of an UNRELEASED file (comments and blanks skipped).
pub fn parse_unreleased(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_comment = false;
    for line in text.lines() {
        let t = line.trim();
        if in_comment {
            if t.contains("-->") {
                in_comment = false;
            }
            continue;
        }
        if t.starts_with("<!--") {
            in_comment = !t.contains("-->");
            continue;
        }
        if let Some(h) = t.strip_prefix("## ") {
            out.push((h.trim().to_string(), Vec::new()));
        } else if t.starts_with("- ")
            && let Some(last) = out.last_mut()
        {
            last.1.push(t.to_string());
        }
    }
    out
}

/// In a platform's `UNRELEASED.md`, below its first heading: the notes there are
/// the whole story, so no shared highlights are added. For a release after a lot
/// of shared work, where a hundred lines (some about other platforms) would tell
/// people nothing. Later releases leave those lines out too: they came with this
/// one, listed or not.
const COMPLETE: &str = "<!-- complete -->";

/// Whether nothing has been released from this changelog yet.
fn is_first_release(changelog: &str) -> bool {
    changelog.contains("_No releases yet._")
}

/// The changelog entry for a release: the platform's highlights, then shared
/// ones, both without the lines already `known` (its changelog and the shared
/// notes its last release came with). None when there's nothing to release.
pub fn build_entry(
    version: &str,
    date: &str,
    own: &str,
    shared: Option<&str>,
    known: &str,
) -> Option<String> {
    let own = parse_unreleased(own);
    let shared = shared.map(parse_unreleased).unwrap_or_default();
    let mut body = String::new();
    for name in SECTIONS {
        let mut lines: Vec<String> = Vec::new();
        for (sec, items) in own.iter().chain(shared.iter()) {
            if sec != name {
                continue;
            }
            for item in items {
                if !known.contains(item.as_str()) && !lines.contains(item) {
                    lines.push(item.clone());
                }
            }
        }
        if !lines.is_empty() {
            body.push_str(&format!("\n### {name}\n\n{}\n", lines.join("\n")));
        }
    }
    (!body.is_empty()).then(|| format!("## {version} ({date})\n{body}"))
}

/// Inserts `entry` above the newest release (or in place of "_No releases yet._").
pub fn prepend(changelog: &str, entry: &str) -> String {
    let entry = entry.trim_end();
    if is_first_release(changelog) {
        return changelog.replacen("_No releases yet._", entry, 1);
    }
    match changelog.find("\n## ") {
        // One blank line on each side of the new entry, whatever spacing the
        // file had above the previous release.
        Some(at) => format!(
            "{}\n\n{entry}\n\n{}",
            changelog[..at].trim_end(),
            &changelog[at + 1..]
        ),
        None => format!("{}\n\n{entry}\n", changelog.trim_end()),
    }
}

/// UNRELEASED.md with its header and guidance kept and the sections emptied.
pub fn reset_unreleased(text: &str) -> String {
    let cut = text.find("\n## ").map_or(text.len(), |i| i + 1);
    let headings: Vec<String> = SECTIONS.iter().map(|n| format!("## {n}\n")).collect();
    format!("{}\n\n{}", text[..cut].trim_end(), headings.join("\n"))
}

/// A version's entry from a changelog (heading included).
pub fn entry_for(changelog: &str, version: &str) -> Option<String> {
    let head = format!("## {version} (");
    let start = changelog.find(&head)?;
    let rest = &changelog[start + head.len()..];
    let end = rest.find("\n## ").map_or(rest.len(), |i| i + 1);
    Some(
        changelog[start..start + head.len() + end]
            .trim_end()
            .to_string(),
    )
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel)).map_err(|e| format!("read {rel}: {e}"))
}

fn write(root: &Path, rel: &str, text: &str) -> Result<(), String> {
    fs::write(root.join(rel), text).map_err(|e| format!("write {rel}: {e}"))
}

fn current_version(root: &Path, p: &Platform) -> Result<Option<String>, String> {
    match p.version {
        VersionFile::Plain(rel) => match fs::read_to_string(root.join(rel)) {
            Ok(t) => Ok(Some(t.trim().to_string())),
            Err(_) => Ok(None),
        },
        VersionFile::Csproj(rel) => {
            let text = read(root, rel)?;
            let start = text
                .find("<VersionPrefix>")
                .ok_or("csproj has no <VersionPrefix>")?
                + "<VersionPrefix>".len();
            let end = text[start..].find('<').ok_or("bad <VersionPrefix>")? + start;
            Ok(Some(text[start..end].trim().to_string()))
        }
    }
}

fn set_version(root: &Path, p: &Platform, version: &str) -> Result<PathBuf, String> {
    match p.version {
        VersionFile::Plain(rel) => {
            write(root, rel, &format!("{version}\n"))?;
            Ok(PathBuf::from(rel))
        }
        VersionFile::Csproj(rel) => {
            let text = read(root, rel)?;
            let old = current_version(root, p)?.unwrap_or_default();
            let updated = text.replacen(
                &format!("<VersionPrefix>{old}</VersionPrefix>"),
                &format!("<VersionPrefix>{version}</VersionPrefix>"),
                1,
            );
            write(root, rel, &updated)?;
            Ok(PathBuf::from(rel))
        }
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// `cargo xtask release <platform> <version> [--dry-run]`.
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let (Some(id), Some(version)) = (args.first(), args.get(1)) else {
        return Err("usage: cargo xtask release <platform> <version> [--dry-run]".into());
    };
    let dry = args.iter().any(|a| a == "--dry-run");
    let p = platform(id)?;
    if let Some(phase) = p.built_in {
        return Err(format!(
            "{} can't be released yet: its packaging arrives in {phase}.",
            p.title
        ));
    }
    if !valid_version(version) {
        return Err(format!(
            "'{version}' isn't a version like 1.2.3 or 1.2.3-beta.1"
        ));
    }
    let tag = format!("{}-v{version}", p.id);

    // Never release from a release branch (main, Lumara-<Platform>/main: those only change
    // by the maintainer's merges), from a dirty tree, or over an existing tag.
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if branch == "main" || branch == "master" || branch.ends_with("/main") {
        return Err(format!(
            "on '{branch}': release from dev or {}/dev; release branches only change by merging",
            p.branch
        ));
    }
    if !git(root, &["status", "--porcelain"])?.is_empty() {
        if !dry {
            return Err(
                "the working tree has uncommitted changes; commit or stash them first".into(),
            );
        }
        println!("(uncommitted changes: a real release would stop here)\n");
    }
    if git(
        root,
        &["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")],
    )
    .is_ok()
    {
        return Err(format!("tag {tag} already exists"));
    }

    let date = crate::package::timestamp()[..10].to_string();
    let own = read(root, p.unreleased)?;
    let changelog = read(root, p.changelog)?;
    let first = is_first_release(&changelog);
    let shared = if p.shared && !first && !own.contains(COMPLETE) {
        Some(read(root, SHARED_UNRELEASED)?)
    } else {
        None
    };
    // What the last release came with, listed or not.
    let last = current_version(root, p)?.unwrap_or_default();
    let had = git(
        root,
        &["show", &format!("{}-v{last}:{SHARED_UNRELEASED}", p.id)],
    )
    .unwrap_or_default();
    let known = format!("{changelog}\n{had}");
    let entry = build_entry(version, &date, &own, shared.as_deref(), &known)
        .ok_or_else(|| format!("nothing to release: {} has no new highlights", p.unreleased))?;

    println!("{} {version} ({tag})\n\n{entry}\n", p.title);
    if dry {
        println!("--dry-run: nothing written, committed or tagged.");
        return Ok(());
    }
    let version_file = set_version(root, p, version)?;
    write(root, p.changelog, &prepend(&changelog, &entry))?;
    write(root, p.unreleased, &reset_unreleased(&own))?;
    let vf = version_file.to_string_lossy().replace('\\', "/");
    git(root, &["add", &vf, p.changelog, p.unreleased])?;
    git(
        root,
        &[
            "commit",
            "-q",
            "-m",
            &format!("chore(release): {} v{version}", p.id),
        ],
    )?;
    git(
        root,
        &["tag", "-a", &tag, "-m", &format!("{} {version}", p.title)],
    )?;
    let release_branch = format!("{}/main", p.branch);
    println!(
        "✔ Committed and tagged {tag} on {branch}. Nothing was pushed.\n  \
         Next (the maintainer):\n    \
         1. git push origin {branch}\n    \
         2. merge {branch} into {release_branch} through a pull request (create {release_branch} first if needed)\n    \
         3. git push origin {tag}   (this starts the Release workflow)"
    );
    Ok(())
}

/// `cargo xtask release-plan <tag>`: GitHub Actions outputs for a pushed tag.
pub fn plan(root: &Path, args: &[String]) -> Result<(), String> {
    let tag = args
        .first()
        .ok_or("usage: cargo xtask release-plan <tag>")?;
    let (id, version) =
        parse_tag(tag).ok_or_else(|| format!("'{tag}' isn't a release tag like web-v1.2.3"))?;
    let p = platform(id)?;
    if let Some(phase) = p.built_in {
        return Err(format!(
            "{} has no packaging yet (it arrives in {phase}); nothing to release for {tag}.",
            p.title
        ));
    }
    let current = current_version(root, p)?.unwrap_or_default();
    if current != version {
        return Err(format!(
            "{tag} doesn't match the version in the repo ({current}). Tag the commit `cargo xtask release {id} {version}` made."
        ));
    }
    if entry_for(&read(root, p.changelog)?, version).is_none() {
        return Err(format!("{} has no entry for {version}", p.changelog));
    }
    println!("platform={id}");
    println!("version={version}");
    println!("title={} {version}", p.title);
    println!("prerelease={}", is_prerelease(version));
    Ok(())
}

/// `cargo xtask release-notes <platform> <version>`.
pub fn notes(root: &Path, args: &[String]) -> Result<(), String> {
    let (Some(id), Some(version)) = (args.first(), args.get(1)) else {
        return Err("usage: cargo xtask release-notes <platform> <version>".into());
    };
    let p = platform(id)?;
    let entry = entry_for(&read(root, p.changelog)?, version)
        .ok_or_else(|| format!("{} has no entry for {version}", p.changelog))?;
    // The release title already names the version, so drop the heading.
    let body = entry.split_once('\n').map_or("", |(_, b)| b).trim();
    println!("{body}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "# Unreleased: Lumara Web\n\n<!--\nGuidance.\n- not a bullet\n-->\n\n## Features\n- **A:** one.\n- **B:** two.\n\n## Improvements\n\n## Fixes\n- **C:** fixed.\n";
    const SHARED: &str = "# Unreleased: shared\n\n<!-- x -->\n\n## Features\n- **S:** shared.\n- **A:** one.\n\n## Fixes\n- **Old:** already released.\n";
    const LOG: &str = "# Changelog: Lumara Web\n\nIntro.\n\n## 0.1.0 (2026-01-01)\n\n### Fixes\n\n- **Old:** already released.\n";

    #[test]
    fn shared_lines_an_earlier_release_came_with_stay_out() {
        let had = "- **S:** shared.\n";
        let entry = build_entry(
            "0.2.0",
            "2026-02-01",
            OWN,
            Some(SHARED),
            &format!("{LOG}\n{had}"),
        )
        .unwrap();
        assert!(!entry.contains("shared."), "{entry}");
        assert!(entry.contains("- **A:** one."), "its own line still counts");
    }

    #[test]
    fn a_changelog_knows_its_first_release() {
        assert!(is_first_release("# Changelog\n\n_No releases yet._\n"));
        assert!(!is_first_release(LOG));
    }

    #[test]
    fn versions_and_tags() {
        assert!(valid_version("1.2.3"));
        assert!(valid_version("0.1.0-beta.1"));
        assert!(!valid_version("1.2"));
        assert!(!valid_version("01.2.3"));
        assert!(!valid_version("1.2.3-"));
        assert_eq!(
            parse_tag("plugin-jellyfin-v1.2.3"),
            Some(("plugin-jellyfin", "1.2.3"))
        );
        assert_eq!(parse_tag("web-v0.1.0-rc.1"), Some(("web", "0.1.0-rc.1")));
        assert_eq!(parse_tag("web-latest"), None);
        assert!(is_prerelease("0.9.0") && is_prerelease("1.0.0-rc.1") && !is_prerelease("1.0.0"));
    }

    #[test]
    fn a_complete_list_of_notes_is_read_and_cleared() {
        let own = format!("# Unreleased\n\n## Features\n\n{COMPLETE}\n\n- **A:** one.\n");
        assert_eq!(parse_unreleased(&own)[0].1, ["- **A:** one."]);
        assert!(!reset_unreleased(&own).contains(COMPLETE));
    }

    #[test]
    fn entry_merges_own_and_new_shared_lines() {
        let e = build_entry("0.2.0", "2026-10-16", OWN, Some(SHARED), LOG).unwrap();
        assert_eq!(
            e,
            "## 0.2.0 (2026-10-16)\n\n### Features\n\n- **A:** one.\n- **B:** two.\n- **S:** shared.\n\n### Fixes\n\n- **C:** fixed.\n"
        );
        assert!(build_entry("0.2.0", "d", &reset_unreleased(OWN), None, LOG).is_none());
    }

    #[test]
    fn prepend_and_extract() {
        let entry = "## 0.2.0 (2026-10-16)\n\n### Fixes\n\n- **C:** fixed.\n";
        let log = prepend(LOG, entry);
        assert!(log.contains("Intro.\n\n## 0.2.0 (2026-10-16)\n"), "{log}");
        assert!(log.contains("- **C:** fixed.\n\n## 0.1.0"), "{log}");
        assert_eq!(entry_for(&log, "0.2.0").unwrap(), entry.trim_end());
        assert!(entry_for(&log, "0.1.0").unwrap().contains("Old"));
        let first = prepend("# Changelog\n\n_No releases yet._\n", entry);
        assert!(first.contains("## 0.2.0") && !first.contains("No releases"));
    }

    #[test]
    fn reset_keeps_guidance() {
        let r = reset_unreleased(OWN);
        assert!(r.contains("Guidance."));
        assert!(
            r.ends_with("-->\n\n## Features\n\n## Improvements\n\n## Fixes\n"),
            "{r}"
        );
        assert!(!r.contains("**A:**"));
    }
}
