//! `cargo xtask notices [--out <file>]`: the third-party notices for the Rust
//! crates compiled into Lumara Web.
//!
//! Most of Lumara's dependencies are MIT or Apache-2.0, and both licenses ask
//! that their notice travels with every copy, including compiled ones. This
//! lists every crate that ends up in the WASM bundle, with its license and the
//! license files it ships, so release packages can include it
//! (`lumara-web/THIRD_PARTY_NOTICES/RUST_CRATES.txt`, written by
//! `cargo xtask package`). The vendored JavaScript libraries (hls.js, libpgs)
//! have their own files next to it.
//!
//! What counts as "shipped": crates reachable from `lumara-app` through normal
//! dependencies, for the `wasm32-unknown-unknown` target. Build scripts' and
//! dev dependencies, and proc-macro crates (which run in the compiler, not in
//! the app), are left out. Lumara's own crates (path dependencies) are covered
//! by the root LICENSE.
//!
//! Identical license texts (the Apache-2.0 text appears in hundreds of crates)
//! are printed once; later crates point back to the first.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// The binary crate whose dependencies are listed.
const APP: &str = "lumara-app";
/// The target Lumara Web is built for.
const TARGET: &str = "wasm32-unknown-unknown";

/// Entry point for `cargo xtask notices`.
pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let out = match args.iter().position(|a| a == "--out") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--out needs a file path")?),
        None => root.join("dist").join("THIRD_PARTY_NOTICES.txt"),
    };
    let text = rust_notices(root)?;
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out, &text).map_err(|e| e.to_string())?;
    println!("✔ {} ({} KB)", out.display(), text.len() / 1024);
    Ok(())
}

/// The notices text for every third-party crate in Lumara Web.
pub fn rust_notices(root: &Path) -> Result<String, String> {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(root)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--filter-platform",
            TARGET,
            "--locked",
        ])
        .output()
        .map_err(|e| format!("couldn't run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let meta: Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let crates = shipped_crates(&meta)?;
    Ok(render(&crates))
}

/// One third-party crate in the bundle.
#[derive(Debug, Clone, PartialEq)]
struct Crate {
    name: String,
    version: String,
    license: String,
    repository: String,
    /// (file name, contents) of the license files in the crate's package.
    files: Vec<(String, String)>,
}

/// Third-party crates reachable from [`APP`] through normal dependencies,
/// sorted by name and version.
fn shipped_crates(meta: &Value) -> Result<Vec<Crate>, String> {
    let packages: HashMap<&str, &Value> = meta["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages")?
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let nodes: HashMap<&str, &Value> = meta["resolve"]["nodes"]
        .as_array()
        .ok_or("cargo metadata has no resolve graph")?
        .iter()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let start = packages
        .iter()
        .find(|(_, p)| p["name"] == APP && p["source"].is_null())
        .map(|(id, _)| *id)
        .ok_or_else(|| format!("{APP} not found in the workspace"))?;

    let mut seen: HashSet<&str> = HashSet::from([start]);
    let mut queue: VecDeque<&str> = VecDeque::from([start]);
    let mut found: BTreeMap<(String, String), Crate> = BTreeMap::new();
    while let Some(id) = queue.pop_front() {
        let Some(node) = nodes.get(id) else { continue };
        for dep in node["deps"].as_array().into_iter().flatten() {
            // Only dependencies compiled into the program: a `kind` of null
            // is a normal dependency ("dev" and "build" aren't shipped).
            let normal = dep["dep_kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["kind"].is_null());
            let Some(dep_id) = dep["pkg"].as_str() else {
                continue;
            };
            if !normal || !seen.insert(dep_id) {
                continue;
            }
            let Some(pkg) = packages.get(dep_id) else {
                continue;
            };
            if is_proc_macro(pkg) {
                // Runs inside the compiler; neither it nor its own
                // dependencies end up in the bundle.
                continue;
            }
            queue.push_back(dep_id);
            if pkg["source"].is_null() {
                // Lumara's own crates: covered by the root LICENSE.
                continue;
            }
            let c = describe(pkg);
            found.insert((c.name.clone(), c.version.clone()), c);
        }
    }
    Ok(found.into_values().collect())
}

fn is_proc_macro(pkg: &Value) -> bool {
    pkg["targets"].as_array().into_iter().flatten().any(|t| {
        t["kind"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|k| k == "proc-macro")
    })
}

fn describe(pkg: &Value) -> Crate {
    let text = |k: &str| pkg[k].as_str().unwrap_or_default().to_string();
    let dir = Path::new(pkg["manifest_path"].as_str().unwrap_or_default())
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut files: Vec<(String, String)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut names: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_license_file(p))
            .collect();
        names.sort();
        for p in names {
            if let Ok(body) = fs::read_to_string(&p) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                files.push((name.unwrap_or_default(), body));
            }
        }
    }
    // A `license-file` outside the usual names (e.g. "LICENSE-SPEC.txt").
    if let Some(extra) = pkg["license_file"].as_str() {
        let p = dir.join(extra);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !files.iter().any(|(n, _)| *n == name)
            && let Ok(body) = fs::read_to_string(&p)
        {
            files.push((name, body));
        }
    }
    Crate {
        name: text("name"),
        version: text("version"),
        license: pkg["license"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| "see the license file below".into()),
        repository: text("repository"),
        files,
    }
}

/// LICENSE, LICENSE-MIT, COPYING, NOTICE, UNLICENSE and similar, in any case.
fn is_license_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    [
        "LICENSE",
        "LICENCE",
        "COPYING",
        "NOTICE",
        "COPYRIGHT",
        "UNLICENSE",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// SPDX ids named in a license expression ("MIT OR Apache-2.0" -> both).
fn license_ids(expression: &str) -> Vec<&str> {
    expression
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '/')
        .filter(|w| !w.is_empty() && !matches!(*w, "OR" | "AND" | "WITH"))
        .collect()
}

fn render(crates: &[Crate]) -> String {
    let mut out = String::new();
    out.push_str(
        "Third-party Rust crates in Lumara Web\n\
         =====================================\n\n\
         Lumara Web is compiled from Lumara's own code (Mozilla Public License 2.0, see\n\
         LICENSE.txt) and the crates below, each under its own license. Where a crate is\n\
         offered under a choice of licenses (\"A OR B\"), Lumara uses it under any of them.\n\
         Generated by `cargo xtask notices`.\n\n",
    );
    out.push_str(&format!("{} crates:\n\n", crates.len()));
    for c in crates {
        out.push_str(&format!("  {} {}  ({})\n", c.name, c.version, c.license));
    }
    // First crate that printed each text, so repeats can point back to it.
    let mut printed: HashMap<&str, String> = HashMap::new();
    for c in crates {
        let label = format!("{} {}", c.name, c.version);
        out.push_str(&format!("\n{}\n{}\n", "-".repeat(78), label));
        out.push_str(&format!("License: {}\n", c.license));
        if !c.repository.is_empty() {
            out.push_str(&format!("Source: {}\n", c.repository));
        }
        if c.files.is_empty() {
            out.push_str("\nThis crate's package includes no license file. Standard texts:\n");
            for id in license_ids(&c.license) {
                out.push_str(&format!("  https://spdx.org/licenses/{id}.html\n"));
            }
            continue;
        }
        for (name, body) in &c.files {
            match printed.get(body.as_str()) {
                Some(first) => out.push_str(&format!("\n{name}: same text as {first}.\n")),
                None => {
                    out.push_str(&format!("\n{name}:\n\n{}\n", body.trim_end()));
                    printed.insert(body.as_str(), format!("{label} ({name})"));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn license_file_names() {
        for yes in [
            "LICENSE",
            "license-mit",
            "LICENSE-APACHE.txt",
            "COPYING",
            "NOTICE",
            "UNLICENSE",
        ] {
            assert!(is_license_file(Path::new(yes)), "{yes}");
        }
        for no in ["README.md", "Cargo.toml", "src"] {
            assert!(!is_license_file(Path::new(no)), "{no}");
        }
    }

    #[test]
    fn expression_ids() {
        assert_eq!(license_ids("MIT OR Apache-2.0"), vec!["MIT", "Apache-2.0"]);
        assert_eq!(
            license_ids("(MIT OR Apache-2.0) AND Unicode-3.0"),
            vec!["MIT", "Apache-2.0", "Unicode-3.0"]
        );
        assert_eq!(
            license_ids("Apache-2.0 WITH LLVM-exception"),
            vec!["Apache-2.0", "LLVM-exception"]
        );
    }

    /// The walk keeps normal dependencies, follows them through Lumara's own
    /// crates, and drops dev, build and proc-macro crates.
    #[test]
    fn walks_only_shipped_dependencies() {
        let pkg = |id: &str, source: Option<&str>, kind: &str| {
            json!({
                "id": id, "name": id, "version": "1.0.0", "license": "MIT",
                "repository": null, "source": source,
                "manifest_path": format!("/nonexistent/{id}/Cargo.toml"),
                "targets": [{"kind": [kind]}]
            })
        };
        let dep = |id: &str, kind: Option<&str>| json!({"pkg": id, "dep_kinds": [{"kind": kind}]});
        let reg = Some("registry+https://github.com/rust-lang/crates.io-index");
        let meta = json!({
            "packages": [
                pkg("lumara-app", None, "bin"),
                pkg("lumara-ui", None, "lib"),
                pkg("serde", reg, "lib"),
                pkg("helper", reg, "lib"),
                pkg("macro", reg, "proc-macro"),
                pkg("macro-dep", reg, "lib"),
                pkg("tester", reg, "lib"),
                pkg("builder", reg, "lib"),
            ],
            "resolve": {"nodes": [
                {"id": "lumara-app", "deps": [dep("lumara-ui", None), dep("tester", Some("dev")), dep("builder", Some("build"))]},
                {"id": "lumara-ui", "deps": [dep("serde", None), dep("macro", None)]},
                {"id": "serde", "deps": [dep("helper", None)]},
                {"id": "macro", "deps": [dep("macro-dep", None)]},
                {"id": "helper", "deps": []},
                {"id": "macro-dep", "deps": []},
                {"id": "tester", "deps": []},
                {"id": "builder", "deps": []},
            ]}
        });
        let names: Vec<String> = shipped_crates(&meta)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, vec!["helper", "serde"]);
    }

    #[test]
    fn repeated_texts_are_printed_once() {
        let c = |name: &str, text: &str| Crate {
            name: name.into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
            repository: String::new(),
            files: vec![("LICENSE".into(), text.into())],
        };
        let out = render(&[c("a", "MIT text"), c("b", "MIT text"), c("d", "other")]);
        assert_eq!(out.matches("MIT text").count(), 1);
        assert!(out.contains("LICENSE: same text as a 1.0.0 (LICENSE)."));
        assert!(out.contains("other"));
    }
}
