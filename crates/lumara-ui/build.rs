//! Test builds only: works out which patch notes came with which test build.
//!
//! Every test build carries the version number 0.0.0, and the notes of the
//! next release are one growing list. So that a test build can still say what
//! changed in it, each change to that list in git's history counts as one
//! build: it gets the next number, its date and the notes it added. The result
//! is written in the changelog format `lumara_core::patch_notes` reads, one
//! heading a build: `## 65+35079 (2026-12-27)`, its number and the size of the
//! notes at that point, which is how the app knows itself
//! (`whats_new::unreleased::size`).
//!
//! Without the `devtools` feature, without git or in a copy without its full
//! history, the file is empty and the app shows the notes as one list. Nothing
//! here reaches a release.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

/// The notes of the next release: the LG app's, and the ones all apps share.
const FILES: [&str; 2] = [
    "platforms/webos/UNRELEASED.md",
    "platforms/_shared/UNRELEASED.md",
];
/// Builds kept. More than two weeks of them, as long as notifications last.
const KEEP: usize = 40;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let root = Path::new(&dir).join("../..");
    for file in FILES {
        println!("cargo::rerun-if-changed={}", root.join(file).display());
    }
    // A commit changes what git knows without touching the files. Only when it
    // exists: Cargo would otherwise run this every time.
    let log = root.join(".git/logs/HEAD");
    if log.exists() {
        println!("cargo::rerun-if-changed={}", log.display());
    }
    let notes = std::env::var_os("CARGO_FEATURE_DEVTOOLS")
        .and_then(|_| builds(&root))
        .unwrap_or_default();
    let out = std::env::var("OUT_DIR").unwrap_or_default();
    if let Err(e) = std::fs::write(Path::new(&out).join("test_builds.md"), notes) {
        println!("cargo::error=couldn't write the test builds' notes: {e}");
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Each build with its notes, newest first.
fn builds(root: &Path) -> Option<String> {
    // Without its history, everything would look like one build.
    if git(root, &["rev-parse", "--is-shallow-repository"])?.trim() != "false" {
        return None;
    }
    // Whole files as context, so each note comes with the heading above it.
    let mut args = vec![
        "log",
        "--first-parent",
        "--reverse",
        "--no-color",
        "-p",
        "-U99999",
        "--format=commit %cs",
        "--",
    ];
    args.extend(FILES);
    let mut history = History::default();
    let log = git(root, &args)?;
    let mut lines = log.lines().peekable();
    while let Some(line) = lines.next() {
        // Lines of a file start with a space, + or -, so none looks like these.
        if let Some(date) = line.strip_prefix("commit ") {
            history.finish();
            history.date = Some(date.to_string());
        } else if line.starts_with("diff --git ") {
            history.file = FILES.iter().position(|f| line.ends_with(f));
        } else if line.starts_with("@@ ") {
            let mut text = String::new();
            while let Some(l) = lines.next_if(|l| l.starts_with([' ', '+', '-', '\\'])) {
                if let Some(kept) = l.strip_prefix([' ', '+']) {
                    text.push_str(kept);
                    text.push('\n');
                }
            }
            history.set(&text);
        }
    }
    history.finish();
    // Notes that aren't committed yet are the build being made.
    for (i, file) in FILES.iter().enumerate() {
        history.file = Some(i);
        history.set(&std::fs::read_to_string(root.join(file)).ok()?);
    }
    history.finish();
    let newest = history.builds.iter().enumerate().rev().take(KEEP);
    Some(newest.map(|(i, build)| build.text(i + 1)).collect())
}

/// Follows the files through their history.
#[derive(Default)]
struct History {
    /// The file the next text belongs to, and the size each has now.
    file: Option<usize>,
    sizes: [usize; FILES.len()],
    /// Every note seen so far: moving one isn't news.
    seen: HashSet<String>,
    /// The commit being read: its date, and its new notes with their heading.
    date: Option<String>,
    new: Vec<(String, String)>,
    builds: Vec<Build>,
}

/// One build's notes.
struct Build {
    /// Every size the files had while this was the newest build. Usually one,
    /// but a release moves notes out of them without telling anything new.
    sizes: Vec<usize>,
    /// " (2026-12-27)", or nothing before it's committed.
    date: String,
    notes: String,
}

impl Build {
    /// The build as `whats_new.rs` reads it: "## 3+300+280 (2026-12-27)", its
    /// number and its sizes, then its notes.
    fn text(&self, number: usize) -> String {
        let mut out = format!("## {number}");
        for size in &self.sizes {
            // Writing to a string can't fail.
            let _ = write!(out, "+{size}");
        }
        let _ = write!(out, "{}\n{}\n", self.date, self.notes);
        out
    }
}

impl History {
    /// `text` is what the current file holds now.
    fn set(&mut self, text: &str) {
        let Some(file) = self.file else { return };
        self.sizes[file] = text.len();
        let mut heading = "";
        for line in text.lines() {
            if let Some(h) = line.strip_prefix("## ") {
                heading = h;
            } else if line.starts_with("- ") && self.seen.insert(line.to_string()) {
                self.new.push((heading.to_string(), line.to_string()));
            }
        }
    }

    /// The commit is read: with new notes, it's a build. Without, it's still
    /// the last one, which may now be known by another size.
    fn finish(&mut self) {
        let date = self.date.take();
        let size: usize = self.sizes.iter().sum();
        if self.new.is_empty() {
            if let Some(last) = self.builds.last_mut()
                && !last.sizes.contains(&size)
            {
                last.sizes.push(size);
            }
            return;
        }
        let mut notes = String::new();
        // New things first, whichever file they came from.
        let order = ["Features", "Improvements", "Fixes"];
        self.new
            .sort_by_key(|(h, _)| order.iter().position(|o| o == h));
        for (heading, note) in self.new.drain(..) {
            // Writing to a string can't fail.
            let _ = write!(notes, "\n### {heading}\n\n{note}\n");
        }
        self.builds.push(Build {
            sizes: vec![size],
            date: date.map(|d| format!(" ({d})")).unwrap_or_default(),
            notes,
        });
    }
}
