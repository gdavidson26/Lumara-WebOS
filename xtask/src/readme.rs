//! `cargo xtask readme [--check]`: keep README.md's generated sections current.
//!
//! The README mixes hand-written prose with **generated sections** fenced by
//! markers:
//!
//! ```text
//! <!-- lumara:begin:platforms -->
//! ...generated, do not edit by hand...
//! <!-- lumara:end:platforms -->
//! ```
//!
//! Each section is rendered from a source-of-truth TOML file in `meta/`:
//!
//! | Section        | Source                    |
//! |----------------|---------------------------|
//! | `platforms`    | `meta/platforms.toml`     |
//! | `downloads`    | `meta/platforms.toml`     |
//! | `features`     | `meta/features.toml`      |
//! | `integrations` | `meta/integrations.toml`  |
//! | `roadmap`      | `meta/roadmap.toml`       |
//!
//! Output is deterministic (no timestamps, no network calls) so `--check` can
//! compare byte-for-byte in CI and fail when someone changed `meta/` without
//! regenerating. Line endings are normalised to `\n` (see `.gitattributes`).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Base URL used for release links in the downloads table.
const REPO_URL: &str = "https://github.com/gdavidson26/Lumara";

/// One row of `meta/platforms.toml`.
#[derive(Debug, Deserialize)]
struct Platform {
    id: String,
    name: String,
    devices: String,
    min_os: String,
    package: String,
    asset: String,
    sideload: String,
    store: String,
    status: Status,
    phase: String,
    /// The public repository its releases are in, once there is one.
    #[serde(default)]
    repo: Option<String>,
}

/// One row of `meta/features.toml`.
#[derive(Debug, Deserialize)]
struct Feature {
    area: String,
    name: String,
    description: String,
    status: Status,
    phase: String,
}

/// One row of `meta/integrations.toml`.
#[derive(Debug, Deserialize)]
struct Integration {
    name: String,
    purpose: String,
    access: String,
    status: Status,
    phase: String,
}

/// One row of `meta/roadmap.toml`.
#[derive(Debug, Deserialize)]
struct Phase {
    phase: String,
    title: String,
    status: Status,
}

/// Lifecycle status shared by every table. Rendered as a short badge.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Status {
    Planned,
    InProgress,
    Beta,
    Available,
    Done,
}

impl Status {
    fn badge(self) -> &'static str {
        match self {
            Status::Planned => "🗓️ Planned",
            Status::InProgress => "🚧 In progress",
            Status::Beta => "🧪 Beta",
            Status::Available => "✅ Available",
            Status::Done => "✅ Done",
        }
    }
}

/// Wrapper structs matching the TOML array-of-tables layout.
#[derive(Deserialize)]
struct PlatformsFile {
    platform: Vec<Platform>,
}
#[derive(Deserialize)]
struct FeaturesFile {
    feature: Vec<Feature>,
}
#[derive(Deserialize)]
struct IntegrationsFile {
    integration: Vec<Integration>,
}
#[derive(Deserialize)]
struct RoadmapFile {
    phase: Vec<Phase>,
}

/// Regenerates (or, with `check`, verifies) every generated README section.
pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let platforms: PlatformsFile = load(root, "meta/platforms.toml")?;
    let features: FeaturesFile = load(root, "meta/features.toml")?;
    let integrations: IntegrationsFile = load(root, "meta/integrations.toml")?;
    let roadmap: RoadmapFile = load(root, "meta/roadmap.toml")?;

    let mut sections: BTreeMap<&str, String> = BTreeMap::new();
    sections.insert("platforms", render_platforms(&platforms.platform));
    sections.insert("downloads", render_downloads(&platforms.platform));
    sections.insert("features", render_features(&features.feature));
    sections.insert(
        "integrations",
        render_integrations(&integrations.integration),
    );
    sections.insert("roadmap", render_roadmap(&roadmap.phase));

    let readme_path = root.join("README.md");
    let current = fs::read_to_string(&readme_path)
        .map_err(|e| format!("cannot read README.md: {e}"))?
        .replace("\r\n", "\n");

    let mut updated = current.clone();
    for (name, body) in &sections {
        updated = replace_section(&updated, name, body)?;
    }

    if check {
        if updated != current {
            return Err(
                "README.md is out of date. Run `cargo xtask readme` and commit the result.".into(),
            );
        }
        println!("✔ README.md is up to date");
        return Ok(());
    }

    if updated == current {
        println!("✔ README.md already up to date");
    } else {
        fs::write(&readme_path, updated).map_err(|e| format!("cannot write README.md: {e}"))?;
        println!("✔ README.md regenerated");
    }
    Ok(())
}

/// Reads and parses a TOML file relative to the workspace root.
fn load<T: for<'de> Deserialize<'de>>(root: &Path, rel: &str) -> Result<T, String> {
    let text = fs::read_to_string(root.join(rel)).map_err(|e| format!("cannot read {rel}: {e}"))?;
    toml::from_str(&text).map_err(|e| format!("invalid {rel}: {e}"))
}

/// Replaces the content between `<!-- lumara:begin:NAME -->` and
/// `<!-- lumara:end:NAME -->`. Errors if either marker is missing, so a
/// deleted marker is caught instead of silently skipped.
fn replace_section(doc: &str, name: &str, body: &str) -> Result<String, String> {
    let begin = format!("<!-- lumara:begin:{name} -->");
    let end = format!("<!-- lumara:end:{name} -->");
    let start = doc
        .find(&begin)
        .ok_or_else(|| format!("README.md is missing marker `{begin}`"))?;
    let after_begin = start + begin.len();
    let stop = doc[after_begin..]
        .find(&end)
        .map(|i| after_begin + i)
        .ok_or_else(|| format!("README.md is missing marker `{end}`"))?;
    Ok(format!(
        "{}\n<!-- Generated by `cargo xtask readme` from meta/. Do not edit by hand. -->\n{}\n{}",
        &doc[..after_begin],
        body.trim_end(),
        &doc[stop..]
    ))
}

/// Escapes characters that would break a Markdown table cell.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn render_platforms(rows: &[Platform]) -> String {
    let mut out = String::from(
        "| Platform | Devices | Minimum OS | Package | Sideload | Store | Status |\n\
         |---|---|---|---|---|---|---|\n",
    );
    for p in rows {
        out.push_str(&format!(
            "| **{}** | {} | {} | `.{}` | {} | {} | {} |\n",
            cell(&p.name),
            cell(&p.devices),
            cell(&p.min_os),
            cell(&p.package),
            cell(&p.sideload),
            cell(&p.store),
            p.status.badge()
        ));
    }
    out
}

fn render_downloads(rows: &[Platform]) -> String {
    let mut out = String::from("| Platform | Download | Install guide |\n|---|---|---|\n");
    for p in rows {
        let released = matches!(p.status, Status::Beta | Status::Available | Status::Done);
        let download = if released {
            match &p.repo {
                Some(repo) => format!("[`{}`]({repo}/releases/latest)", cell(&p.asset)),
                None => format!(
                    "[`{}`]({REPO_URL}/releases?q={}-v&expanded=true)",
                    cell(&p.asset),
                    p.id
                ),
            }
        } else {
            format!("Not released yet ({})", cell(&p.phase))
        };
        out.push_str(&format!(
            "| {} | {} | [INSTALL.md](platforms/{}/INSTALL.md) |\n",
            cell(&p.name),
            download,
            p.id
        ));
    }
    out
}

fn render_features(rows: &[Feature]) -> String {
    // Group by area, keeping the order areas first appear in the file.
    let mut areas: Vec<&str> = Vec::new();
    for f in rows {
        if !areas.contains(&f.area.as_str()) {
            areas.push(&f.area);
        }
    }
    let mut out = String::new();
    for area in areas {
        out.push_str(&format!(
            "#### {area}\n\n| Feature | What it does | Status |\n|---|---|---|\n"
        ));
        for f in rows.iter().filter(|f| f.area == area) {
            out.push_str(&format!(
                "| **{}** | {} | {} ({}) |\n",
                cell(&f.name),
                cell(&f.description),
                f.status.badge(),
                cell(&f.phase)
            ));
        }
        out.push('\n');
    }
    out
}

fn render_integrations(rows: &[Integration]) -> String {
    let mut out =
        String::from("| Integration | Purpose | How access works | Status |\n|---|---|---|---|\n");
    for i in rows {
        out.push_str(&format!(
            "| **{}** | {} | {} | {} ({}) |\n",
            cell(&i.name),
            cell(&i.purpose),
            cell(&i.access),
            i.status.badge(),
            cell(&i.phase)
        ));
    }
    out
}

fn render_roadmap(rows: &[Phase]) -> String {
    let mut out = String::from("| Phase | Scope | Status |\n|---|---|---|\n");
    for p in rows {
        out.push_str(&format!(
            "| {} | {} | {} |\n",
            cell(&p.phase),
            cell(&p.title),
            p.status.badge()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_the_named_section() {
        let doc = "a\n<!-- lumara:begin:x -->\nold\n<!-- lumara:end:x -->\nb\n";
        let out = replace_section(doc, "x", "new").unwrap_or_default();
        assert!(out.contains("new"));
        assert!(!out.contains("old"));
        assert!(out.starts_with("a\n"));
        assert!(out.ends_with("b\n"));
    }

    #[test]
    fn missing_marker_is_an_error() {
        assert!(replace_section("no markers here", "x", "new").is_err());
    }

    #[test]
    fn regenerating_twice_is_stable() {
        let doc = "<!-- lumara:begin:x -->\n<!-- lumara:end:x -->\n";
        let once = replace_section(doc, "x", "body").unwrap_or_default();
        let twice = replace_section(&once, "x", "body").unwrap_or_default();
        assert_eq!(once, twice);
    }

    #[test]
    fn pipes_are_escaped_in_cells() {
        assert_eq!(cell("a|b"), "a\\|b");
    }
}
