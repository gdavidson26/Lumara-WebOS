//! What's new in this copy of Lumara: its version, the patch notes built into
//! it, and whether it changed since a person last used it.
//!
//! Nothing here asks the network. An app that was updated knows its own notes,
//! so saying "Lumara was updated" needs no update check and no opt-in
//! (CLAUDE.md §10a is about asking whether something newer exists). Each app
//! has its own changelog, which its release takes from its own highlights and
//! the ones every app shares.

use lumara_core::patch_notes::{Release, parse};

use crate::i18n::t;

/// The changelog of Lumara Web, and of any app that has none of its own yet.
const WEB: &str = include_str!("../../../platforms/web/CHANGELOG.md");
/// The LG app's.
const WEBOS: &str = include_str!("../../../platforms/webos/CHANGELOG.md");

/// This copy of Lumara.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The version people see ("1.0.1").
    pub version: String,
    /// Changes whenever the app does. The same as the version, except in test
    /// builds: those all carry one version number.
    pub stamp: String,
}

/// This copy's version.
pub fn installed() -> Installed {
    let version = lumara_platform::packaged::version()
        .unwrap_or_else(|| crate::screens::about::app_version().to_string());
    Installed {
        stamp: stamp(&version),
        version,
    }
}

/// One version of this app and what changed in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// Names it in addresses, and on its tab: "1.0.1", or a test build's
    /// number.
    pub id: String,
    /// "Version 1.0.1", "Test build 65".
    pub name: String,
    /// Its notes.
    pub release: Release,
}

/// Every version of this app with its notes, newest first.
pub fn versions() -> Vec<Version> {
    let log = if lumara_platform::packaged::version().is_some() {
        WEBOS
    } else {
        WEB
    };
    let released = parse(log).into_iter().map(|release| Version {
        id: release.version.clone(),
        name: t("notes.version").replace("{v}", &release.version),
        release,
    });
    #[cfg(feature = "devtools")]
    let released = unreleased::versions().into_iter().chain(released);
    released.collect()
}

/// What a version is called where it's named by its [`Installed::stamp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// [`Version::id`].
    pub id: String,
    /// "1.0.1", "Test build 65".
    pub name: String,
    /// The notification: "Lumara was updated to 1.0.1".
    pub updated: String,
}

/// The version with this stamp.
pub fn named(stamp: &str) -> Named {
    #[cfg(feature = "devtools")]
    if let Some((_, size)) = stamp.split_once('+') {
        let number = size.parse().ok().and_then(unreleased::number);
        return match number {
            Some(n) => Named {
                name: t("notes.test_build").replace("{n}", &n),
                updated: t("notices.updated_build").replace("{n}", &n),
                id: n,
            },
            None => Named {
                id: unreleased::NEXT.to_string(),
                name: t("notes.next").to_string(),
                updated: t("notices.updated_test").to_string(),
            },
        };
    }
    Named {
        id: stamp.to_string(),
        name: stamp.to_string(),
        updated: t("notices.updated").replace("{v}", stamp),
    }
}

/// How the notifications of updates are called, before the version's stamp.
const NOTICE: &str = "updated-";

/// The notification's id for the version with this stamp.
pub fn notice_id(stamp: &str) -> String {
    format!("{NOTICE}{stamp}")
}

/// The version a notification is about, if it's one of an update.
pub fn from_notice(id: &str) -> Option<Named> {
    id.strip_prefix(NOTICE).map(named)
}

/// Whether to tell a person that Lumara changed. `before` is the stamp they
/// last used, `None` when nothing was noted; then only someone who was already
/// signed in when the app started (`returning`) had an older Lumara. For
/// anyone else it's their first look, and nothing is new.
pub fn changed(before: Option<&str>, now: &str, returning: bool) -> bool {
    before.map_or(returning, |b| b != now)
}

#[cfg(not(feature = "devtools"))]
fn stamp(version: &str) -> String {
    version.to_string()
}

#[cfg(feature = "devtools")]
fn stamp(version: &str) -> String {
    format!("{version}+{}", unreleased::size())
}

/// The notes of the next release, in test builds only, where they're the ones
/// worth reading: build by build, as `build.rs` found them in git.
#[cfg(feature = "devtools")]
mod unreleased {
    use lumara_core::patch_notes::{Release, merge, parse, parse_sections};

    use super::Version;
    use crate::i18n::t;

    const WEBOS_NEXT: &str = include_str!("../../../platforms/webos/UNRELEASED.md");
    const SHARED_NEXT: &str = include_str!("../../../platforms/_shared/UNRELEASED.md");
    const BUILDS: &str = include_str!(concat!(env!("OUT_DIR"), "/test_builds.md"));
    /// [`Version::id`] of all of them as one, for a build made without git.
    pub(super) const NEXT: &str = "next";

    /// How much there is to read, which differs from build to build. Asked at
    /// every start, so it must not read the notes: that took a 2020 TV a third
    /// of a second.
    pub(super) fn size() -> usize {
        WEBOS_NEXT.len() + SHARED_NEXT.len()
    }

    /// The number of the build that had `size` of notes. One made from notes
    /// that were changed again before they went into git isn't there; the
    /// nearest is what it became.
    pub(super) fn number(size: usize) -> Option<String> {
        // The first three builds that told of updates (December 27, 2026)
        // counted only the words of notes that weren't released yet.
        let first = [(4675, "57"), (4807, "58"), (5040, "60")];
        match first.iter().find(|(s, _)| *s == size) {
            Some((_, n)) => Some((*n).to_string()),
            None => nearest(BUILDS, size),
        }
    }

    /// The number of the build with a size nearest to `size`, the newest of
    /// them if several are. A heading is "## 3+300+280 (2026-12-27)": the
    /// number, then every size that build had (`build.rs`).
    pub(super) fn nearest(builds: &str, size: usize) -> Option<String> {
        builds
            .lines()
            .filter_map(|l| l.strip_prefix("## ")?.split(' ').next()?.split_once('+'))
            .flat_map(|(n, sizes)| sizes.split('+').map(move |s| (n, s)))
            .filter_map(|(n, s)| Some((n, s.parse::<usize>().ok()?.abs_diff(size))))
            .min_by_key(|(_, off)| *off)
            .map(|(n, _)| n.to_string())
    }

    pub(super) fn versions() -> Vec<Version> {
        let builds: Vec<Version> = parse(BUILDS)
            .into_iter()
            .map(|release| {
                let id = release.version.split('+').next().unwrap_or_default();
                Version {
                    id: id.to_string(),
                    name: t("notes.test_build").replace("{n}", id),
                    release,
                }
            })
            .collect();
        if !builds.is_empty() {
            return builds;
        }
        let sections = merge(parse_sections(WEBOS_NEXT), parse_sections(SHARED_NEXT));
        vec![Version {
            id: NEXT.to_string(),
            name: t("notes.next").to_string(),
            release: Release {
                version: String::new(),
                date: None,
                sections,
            },
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_people_who_had_an_older_lumara_hear_about_it() {
        assert!(changed(Some("1.0.0"), "1.0.1", true));
        assert!(changed(Some("1.0.1"), "1.0.0", false), "going back counts");
        assert!(!changed(Some("1.0.1"), "1.0.1", true));
        // From before Lumara kept this: signed in at start-up means updated.
        assert!(changed(None, "1.0.1", true));
        assert!(!changed(None, "1.0.1", false));
    }

    #[test]
    fn the_running_version_has_notes() {
        let now = installed();
        assert!(versions().iter().any(|v| v.id == now.version));
    }

    #[test]
    fn a_notification_knows_its_version() {
        let v = from_notice(&notice_id("1.0.1")).expect("one of an update");
        assert_eq!(v.id, "1.0.1");
        assert_eq!(v.updated, "Lumara was updated to 1.0.1");
        assert_eq!(from_notice("update-1.2.1"), None, "not installed yet");
        assert_eq!(from_notice("new-42"), None);
    }

    #[cfg(feature = "devtools")]
    #[test]
    fn test_builds_have_numbers_and_notes_of_their_own() {
        let log = "## 3+300 (2026-12-27)\n\n### Fixes\n\n- c\n\n## 2+200\n\n## 1+90\n";
        assert_eq!(unreleased::nearest(log, 200).as_deref(), Some("2"));
        assert_eq!(unreleased::nearest(log, 290).as_deref(), Some("3"));
        assert_eq!(unreleased::nearest("", 5), None);
        // A release took notes out of build 3, down to about build 2's size.
        let log = "## 3+300+201 (2026-12-27)\n\n## 2+199\n";
        assert_eq!(unreleased::nearest(log, 201).as_deref(), Some("3"));
        assert_eq!(unreleased::nearest(log, 300).as_deref(), Some("3"));
        assert_eq!(unreleased::nearest(log, 200).as_deref(), Some("3"));
        assert_eq!(unreleased::nearest(log, 199).as_deref(), Some("2"));
        // The one that's running is the newest, and no two share their notes.
        let all = versions();
        let now = named(&stamp("0.0.0"));
        assert_eq!(all[0].id, now.id);
        for pair in all.windows(2) {
            assert_ne!(pair[0].id, pair[1].id);
            assert_ne!(pair[0].release.sections, pair[1].release.sections);
        }
    }
}
