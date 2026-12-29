//! # Patch notes
//!
//! Reads a changelog into releases, sections and lines, so Lumara can show
//! "what's new" on its own screen instead of sending people to a web page
//! (a TV has no useful browser). The app's own notes are built into it; the
//! notes of a version that isn't installed yet come from the server's plugin
//! catalogue (`updates::PluginUpdate::notes`).
//!
//! The format is the one `cargo xtask release` writes (CLAUDE.md §8):
//!
//! ```text
//! ## 1.0.1 (2026-12-27)
//!
//! ### Fixes
//!
//! - **Playback:** Leaving a film keeps your place.
//! ```
//!
//! This is not a Markdown engine. Anything else in the text is dropped or kept
//! as plain words, and the result is only ever drawn as text, never as HTML:
//! the catalogue is written by whoever runs the repository.

/// What a group of notes is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteGroup {
    /// New things.
    Features,
    /// Things that got better.
    Improvements,
    /// Things that were broken.
    Fixes,
    /// Any other heading, as written.
    Other(String),
}

/// One line of the notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The bold start ("Playback"), empty when there is none.
    pub area: String,
    /// What changed.
    pub text: String,
}

/// The notes under one heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSection {
    /// The heading.
    pub group: NoteGroup,
    /// Its lines, in order.
    pub notes: Vec<Note>,
}

/// Year, month and day.
pub type NoteDate = (i32, u32, u32);

/// One released version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// "1.0.1".
    pub version: String,
    /// Year, month and day it came out, when the heading says so.
    pub date: Option<NoteDate>,
    /// What changed, without empty sections.
    pub sections: Vec<NoteSection>,
}

/// A version heading: the version and its date.
type Heading = (String, Option<NoteDate>);

/// The releases in a changelog, in the order they're written (newest first).
/// Versions without any notes are left out.
pub fn parse(changelog: &str) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    let mut body = String::new();
    // The heading being read: its version and date.
    let mut open: Option<Heading> = None;
    let mut close = |open: Option<Heading>, body: &str| {
        if let Some((version, date)) = open {
            let sections = parse_sections(body);
            if !sections.is_empty() {
                out.push(Release {
                    version,
                    date,
                    sections,
                });
            }
        }
    };
    for line in changelog.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            close(open.take(), &body);
            body.clear();
            let (version, rest) = head.trim().split_once(' ').unwrap_or((head.trim(), ""));
            // Only headings that name a version; "## Something" isn't a release.
            open = version
                .starts_with(|c: char| c.is_ascii_digit())
                .then(|| (version.to_string(), date(rest)));
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    close(open, &body);
    out
}

/// The sections of one release's notes. Lines before the first heading go
/// under [`NoteGroup::Improvements`], so notes written without headings show
/// too. Text that isn't a bullet is left out.
pub fn parse_sections(body: &str) -> Vec<NoteSection> {
    let mut out: Vec<NoteSection> = Vec::new();
    let mut group = NoteGroup::Improvements;
    // Inside `<!-- -->`: the guidance at the top of the unreleased files.
    let mut comment = false;
    let mut in_note = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if comment || trimmed.starts_with("<!--") {
            comment = !trimmed.ends_with("-->");
            in_note = false;
            continue;
        }
        if let Some(head) = trimmed.strip_prefix('#') {
            group = group_named(head.trim_start_matches('#').trim());
            in_note = false;
            continue;
        }
        if let Some(text) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let note = note(text);
            in_note = !note.text.is_empty();
            if in_note {
                match out.iter_mut().find(|s| s.group == group) {
                    Some(s) => s.notes.push(note),
                    None => out.push(NoteSection {
                        group: group.clone(),
                        notes: vec![note],
                    }),
                }
            }
        } else if trimmed.is_empty() {
            in_note = false;
        } else if in_note
            && let Some(last) = out
                .iter_mut()
                .find(|s| s.group == group)
                .and_then(|s| s.notes.last_mut())
        {
            // A bullet wrapped over several lines.
            last.text.push(' ');
            last.text.push_str(&plain(trimmed));
        }
    }
    out
}

/// Joins sections of the same kind, keeping their order (an app's own notes
/// and the ones shared by every app).
pub fn merge(mut own: Vec<NoteSection>, more: Vec<NoteSection>) -> Vec<NoteSection> {
    for s in more {
        match own.iter_mut().find(|o| o.group == s.group) {
            Some(o) => {
                for n in s.notes {
                    if !o.notes.contains(&n) {
                        o.notes.push(n);
                    }
                }
            }
            None => own.push(s),
        }
    }
    own
}

fn group_named(head: &str) -> NoteGroup {
    match head.to_ascii_lowercase().as_str() {
        "features" | "new" => NoteGroup::Features,
        "improvements" => NoteGroup::Improvements,
        "fixes" => NoteGroup::Fixes,
        _ => NoteGroup::Other(plain(head)),
    }
}

/// "**Playback:** text" -> area and text.
fn note(line: &str) -> Note {
    if let Some((area, text)) = line
        .trim()
        .strip_prefix("**")
        .and_then(|r| r.split_once("**"))
    {
        return Note {
            area: plain(area.trim().trim_end_matches(':')),
            text: plain(text.trim().trim_start_matches(':').trim()),
        };
    }
    Note {
        area: String::new(),
        text: plain(line),
    }
}

/// Text without Markdown's marks: `**bold**` and `` `code` `` lose theirs, a
/// link keeps its words.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['[', '`', '*']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("**").or_else(|| tail.strip_prefix('`')) {
            rest = after;
        } else if tail.starts_with('[')
            && let Some((label, after)) = tail[1..].split_once("](")
            && !label.contains('[')
            && let Some((_, after)) = after.split_once(')')
        {
            out.push_str(label);
            rest = after;
        } else {
            // A plain "*arr" or "[1]". All three marks are one byte long.
            out.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// "(2026-12-27)" -> the date.
fn date(text: &str) -> Option<NoteDate> {
    let mut parts = text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .split('-');
    let (y, m, d) = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d) && parts.next().is_none()).then_some((y, m, d))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro with a [link](https://x).\n\n## 1.0.1 (2026-12-27)\n\n### Fixes\n\n- **Playback:** Keeps your place,\n  even after a break.\n\n## 1.0.0 (2026-12-25)\n\n### Features\n\n- **Tags from the *arr apps:** Copies `tags`.\n- Plain line with a [guide](https://x/y).\n\n### Improvements\n\n### Fixes\n- **Rows:** One.\n\n## 0.9.0\n\nNothing written.\n";

    #[test]
    fn reads_releases_newest_first() {
        let r = parse(LOG);
        assert_eq!(
            r.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(),
            ["1.0.1", "1.0.0"]
        );
        assert_eq!(r[0].date, Some((2026, 12, 27)));
        assert_eq!(r[0].sections[0].group, NoteGroup::Fixes);
        assert_eq!(
            r[0].sections[0].notes[0],
            Note {
                area: "Playback".into(),
                text: "Keeps your place, even after a break.".into()
            }
        );
        // Empty sections are left out.
        assert_eq!(r[1].sections.len(), 2);
    }

    #[test]
    fn marks_go_and_words_stay() {
        let r = parse(LOG);
        let f = &r[1].sections[0].notes;
        assert_eq!(f[0].area, "Tags from the *arr apps");
        assert_eq!(f[0].text, "Copies tags.");
        assert_eq!(f[1].area, "");
        assert_eq!(f[1].text, "Plain line with a guide.");
        // HTML is only ever text, and broken marks don't lose anything.
        assert_eq!(note("<b>x</b> [a [b](c) é*").text, "<b>x</b> [a b é*");
    }

    #[test]
    fn notes_without_headings_and_with_guidance() {
        let s =
            parse_sections("Release notes: https://x\n<!--\n- not a note\n-->\n- **A:** one.\n");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].group, NoteGroup::Improvements);
        assert_eq!(s[0].notes.len(), 1);
        assert!(parse_sections("Release notes: https://x/v1.2.1").is_empty());
        assert!(parse("# Changelog\n\n_No releases yet._\n").is_empty());
    }

    #[test]
    fn shared_notes_join_the_apps_own() {
        let own = parse_sections("## Fixes\n- **A:** one.\n");
        let all = merge(
            own,
            parse_sections(
                "## Features\n- **B:** two.\n## Fixes\n- **A:** one.\n- **C:** three.\n",
            ),
        );
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].notes.len(), 2, "no repeats");
    }

    #[test]
    fn the_real_changelogs_can_be_read() {
        // The plugin isn't part of the apps' public source.
        let plugin = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../plugins/jellyfin/CHANGELOG.md"
        );
        let web = include_str!("../../../platforms/web/CHANGELOG.md").to_string();
        for text in std::iter::once(web).chain(std::fs::read_to_string(plugin)) {
            let r = parse(&text);
            assert!(!r.is_empty());
            for release in r {
                assert!(release.date.is_some(), "{}", release.version);
                for n in release.sections.iter().flat_map(|s| &s.notes) {
                    assert!(!n.text.contains("**"), "{}", n.text);
                }
            }
        }
    }
}
