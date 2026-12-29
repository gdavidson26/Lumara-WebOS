//! `cargo xtask setup`: one-time setup for a fresh clone.
//!
//! 1. Points git at the repo's committed hooks (`git config core.hooksPath .githooks`)
//!    so the branch guard, secret scan and commit-message check run for everyone.
//! 2. Warns if the current branch is `main`, or if `dev` tracks `origin/main`
//!    as its upstream, which would make a bare `git push` update `main`.
//! 3. Lists required and optional tools that are missing from `PATH`.

use std::path::Path;
use std::process::Command;

/// Runs the setup steps. Fails only if git itself cannot be configured.
pub fn run(root: &Path) -> Result<(), String> {
    git(root, &["config", "core.hooksPath", ".githooks"])?;
    println!("✔ git hooks enabled (core.hooksPath = .githooks)");

    // Branch safety checks (warnings only; never modify branches automatically).
    if let Ok(branch) = git(root, &["symbolic-ref", "--short", "HEAD"])
        && (branch == "main" || branch == "master")
    {
        println!("⚠ you are on `{branch}`. Lumara work happens on `dev`: run `git switch dev`.");
    }
    if let Ok(upstream) = git(root, &["rev-parse", "--abbrev-ref", "dev@{upstream}"])
        && (upstream.ends_with("/main") || upstream.ends_with("/master"))
    {
        println!(
            "⚠ `dev` tracks `{upstream}`, so a bare `git push` would update main. \
             Fix with: git branch --unset-upstream dev"
        );
    }

    // (tool, why it is needed, required?)
    let tools: &[(&str, &str, bool)] = &[
        ("git", "version control", true),
        ("cargo", "Rust build tool", true),
        (
            "gitleaks",
            "secret scanning in the pre-commit hook and CI",
            true,
        ),
        (
            "cargo-deny",
            "license/advisory/ban checks (`cargo install --locked cargo-deny`)",
            true,
        ),
        (
            "git-cliff",
            "per-OS changelog generation (`cargo install --locked git-cliff`)",
            false,
        ),
        (
            "cargo-audit",
            "RustSec advisory scan (`cargo install --locked cargo-audit`)",
            false,
        ),
        (
            "dx",
            "Dioxus CLI for UI builds (`cargo install --locked dioxus-cli`)",
            false,
        ),
        ("node", "Claude hooks and the webOS CLI", false),
    ];

    let mut missing_required = false;
    for (tool, why, required) in tools {
        if is_on_path(tool) {
            println!("✔ {tool}");
        } else if *required {
            missing_required = true;
            println!("✖ {tool} (required): {why}");
        } else {
            println!("· {tool} (optional): {why}");
        }
    }

    if missing_required {
        println!("\nSome required tools are missing; install them before committing.");
    }
    Ok(())
}

/// Runs a git command in the repo and returns trimmed stdout.
fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Returns true if `tool --version` can be executed.
fn is_on_path(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
