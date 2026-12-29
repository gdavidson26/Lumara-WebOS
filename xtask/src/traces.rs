//! Keeps traces of the computer that builds a package out of it.
//!
//! The Rust compiler puts the path of a source file next to every place that
//! can fail, so a package built at home holds the home folder's path, and with
//! it the person's user name, hundreds of times. (Lumara Web 1.0.0 and 1.0.1
//! did.) [`rustflags`] has the compiler write neutral paths instead, and
//! [`check`] refuses a package that still names the home folder.

use std::fs;
use std::path::{Path, PathBuf};

/// The home folder of whoever is building.
fn home() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from)
}

/// Compiler flags for `CARGO_ENCODED_RUSTFLAGS`, which allows spaces in paths:
/// `extra`, then neutral names for this repository, Cargo's downloads and the
/// toolchain.
/// <https://doc.rust-lang.org/rustc/command-line-arguments.html#--remap-path-prefix-remap-source-names-in-output>
pub fn rustflags(root: &Path, extra: &[&str]) -> String {
    let under_home = |name: &str, folder: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(folder)))
    };
    let mut flags: Vec<String> = extra.iter().map(|s| (*s).to_string()).collect();
    // The last one that matches counts, so the more exact ones come later.
    for (from, to) in [
        (home(), "home"),
        (Some(root.to_path_buf()), "lumara"),
        (under_home("RUSTUP_HOME", ".rustup"), "rustup"),
        (under_home("CARGO_HOME", ".cargo"), "cargo"),
    ] {
        if let Some(from) = from {
            flags.push(format!("--remap-path-prefix={}={to}", from.display()));
        }
    }
    flags.join("\u{1f}")
}

/// Fails when a file under `dir` holds the path of the home folder.
///
/// This repository's own path is let through when it's inside the home folder,
/// as it is in CI: Dioxus writes the full path of every `asset!` into the
/// program, and the compiler's flags don't reach those. Say so, though.
pub fn check(root: &Path, dir: &Path) -> Result<(), String> {
    let Some(home) = home() else { return Ok(()) };
    let own = spellings(&root.to_string_lossy());
    if find(dir, &spellings(&home.to_string_lossy()), &own)? {
        println!(
            "  note: this holds the path {}. Build releases from a folder outside your home folder.",
            root.display()
        );
    }
    Ok(())
}

/// The ways a path is written in files: as it is, with the other slashes, and
/// with the doubled backslashes of JSON and JavaScript.
fn spellings(path: &str) -> Vec<String> {
    let mut all = vec![
        path.to_string(),
        path.replace('\\', "/"),
        path.replace('\\', "\\\\"),
    ];
    all.dedup();
    all
}

/// Whether `own` turned up; an error for any other place under `needles`.
fn find(dir: &Path, needles: &[String], own: &[String]) -> Result<bool, String> {
    let mut seen = false;
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            seen |= find(&path, needles, own)?;
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for needle in needles {
            for at in places(&bytes, needle.as_bytes()) {
                if !own.iter().any(|o| starts(&bytes[at..], o.as_bytes())) {
                    return Err(format!(
                        "{} names this computer's home folder; a package must not (traces.rs)",
                        path.display()
                    ));
                }
                seen = true;
            }
        }
    }
    Ok(seen)
}

/// Whether `bytes` begin with `needle`, in any letter case.
fn starts(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && bytes
            .get(..needle.len())
            .is_some_and(|b| b.eq_ignore_ascii_case(needle))
}

/// Where `needle` is in `bytes`, in any letter case.
fn places<'a>(bytes: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let first = needle.first().map(u8::to_ascii_lowercase);
    (0..bytes.len()).filter(move |&i| {
        Some(bytes[i].to_ascii_lowercase()) == first && starts(&bytes[i..], needle)
    })
}

/// Whether `bytes` has `needle` in it, in any letter case.
pub fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    places(bytes, needle).next().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_path_is_found_however_its_written() {
        let all = spellings(r"C:\Users\someone");
        for text in [
            r"xx C:\Users\someone\.cargo",
            "c:/users/someone/x",
            r#""C:\\Users\\someone\\x""#,
        ] {
            assert!(all.iter().any(|n| holds(text.as_bytes(), n.as_bytes())));
        }
        assert!(!all.iter().any(|n| holds(b"cargo/registry", n.as_bytes())));
        assert!(!holds(b"anything", b""));
    }

    #[test]
    fn only_the_repositorys_own_path_is_let_through() {
        let dir = std::env::temp_dir().join(format!("lumara-traces-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let look = |text: &str| {
            fs::write(dir.join("a.bin"), text).unwrap();
            let own = spellings("/home/me/lumara");
            find(&dir, &spellings("/home/me"), &own)
        };
        assert_eq!(look("nothing"), Ok(false));
        assert_eq!(look("x /home/me/lumara/a.png"), Ok(true));
        assert!(look("/home/me/lumara/a.png /home/me/.cargo/b").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn flags_keep_the_extra_ones_and_name_no_folder_twice() {
        let flags = rustflags(Path::new("/src/lumara"), &["-Ctarget-cpu=mvp"]);
        let all: Vec<&str> = flags.split('\u{1f}').collect();
        assert_eq!(all[0], "-Ctarget-cpu=mvp");
        assert!(all.contains(&"--remap-path-prefix=/src/lumara=lumara"));
    }
}
