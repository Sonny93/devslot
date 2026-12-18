//! Exposes the commit `ds` is built from as `DEVSLOT_BUILD_COMMIT` (empty
//! when it cannot be told), so the session-start hook can compare it with
//! the plugin copy Claude Code runs. It also exposes `DEVSLOT_BUILD_KIND`:
//! `release` when HEAD is exactly the tag `v<version>`, `clone` otherwise, so
//! the hook words its advice for the way `ds` was installed. A commit or kind
//! that cannot be told never fails the build.
//!
//! It also copies the built interface from `ui/dist` to `OUT_DIR`, where
//! `ds ui` embeds it from, and never runs Node. Without that bundle a debug
//! build embeds a page saying how to build it, and a release build fails.

use std::path::{Path, PathBuf};
use std::process::Command;

const COMMIT_LENGTH: usize = 40;
const RELEASE_KIND: &str = "release";
const CLONE_KIND: &str = "clone";

const SOURCES_DIRECTORY: &str = "ui";
const BUNDLE_DIRECTORY: &str = "ui/dist";
const NOT_BUILT_PAGE: &str = "src/ui_server/not_built.html";
/// The files of the bundle, by their path in it and their name in `OUT_DIR`.
const BUNDLE_FILES: [(&str, &str); 3] = [
    ("index.html", "ui_index.html"),
    ("assets/app.js", "ui_app.js"),
    ("assets/app.css", "ui_app.css"),
];
const MISSING_BUNDLE: &str = "the web interface is not built, and a release build cannot go \
    without it: run `pnpm install --frozen-lockfile && pnpm build` first (or `just build`, or \
    scripts/install.sh)";

fn main() {
    let manifest_directory = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let manifest_directory = Path::new(&manifest_directory);
    let commit = git_output(manifest_directory, &["rev-parse", "HEAD"])
        .filter(|commit| is_full_commit(commit))
        .unwrap_or_default();
    println!("cargo:rustc-env=DEVSLOT_BUILD_COMMIT={commit}");
    println!(
        "cargo:rustc-env=DEVSLOT_BUILD_KIND={}",
        build_kind(manifest_directory)
    );
    println!("cargo:rerun-if-changed=build.rs");
    if !commit.is_empty() {
        watch_head(manifest_directory);
    }
    watch_interface(manifest_directory);
    if let Err(message) = embed_interface(manifest_directory) {
        println!("cargo::error={message}");
    }
}

/// A missing watched path makes cargo rerun the script at every build, so the
/// sources are watched until there is a bundle.
fn watch_interface(manifest_directory: &Path) {
    let bundle = manifest_directory.join(BUNDLE_DIRECTORY);
    let watched = if bundle.is_dir() {
        bundle
    } else {
        manifest_directory.join(SOURCES_DIRECTORY)
    };
    println!("cargo:rerun-if-changed={}", watched.display());
    println!("cargo:rerun-if-changed={NOT_BUILT_PAGE}");
}

fn embed_interface(manifest_directory: &Path) -> Result<(), String> {
    let output_directory =
        std::env::var_os("OUT_DIR").ok_or_else(|| "OUT_DIR is not set".to_owned())?;
    let output_directory = Path::new(&output_directory);
    let bundle = manifest_directory.join(BUNDLE_DIRECTORY);
    if BUNDLE_FILES
        .iter()
        .all(|(path, _)| bundle.join(path).is_file())
    {
        return copy_bundle(&bundle, output_directory);
    }
    if std::env::var("PROFILE").is_ok_and(|profile| profile == "release") {
        return Err(MISSING_BUNDLE.to_owned());
    }
    write_not_built(manifest_directory, output_directory)
}

fn copy_bundle(bundle: &Path, output_directory: &Path) -> Result<(), String> {
    for (path, name) in BUNDLE_FILES {
        std::fs::copy(bundle.join(path), output_directory.join(name))
            .map_err(|error| format!("cannot copy {path} of the web interface: {error}"))?;
    }
    Ok(())
}

/// The page that says the interface is not built, with an empty script and
/// stylesheet.
fn write_not_built(manifest_directory: &Path, output_directory: &Path) -> Result<(), String> {
    let page = std::fs::read(manifest_directory.join(NOT_BUILT_PAGE))
        .map_err(|error| format!("cannot read {NOT_BUILT_PAGE}: {error}"))?;
    for (path, name) in BUNDLE_FILES {
        let content: &[u8] = if path == "index.html" { &page } else { &[] };
        std::fs::write(output_directory.join(name), content)
            .map_err(|error| format!("cannot write {name}: {error}"))?;
    }
    Ok(())
}

fn build_kind(directory: &Path) -> &'static str {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let tag = git_output(directory, &["describe", "--exact-match", "--tags", "HEAD"]);
    match tag {
        Some(tag) if !version.is_empty() && tag == format!("v{version}") => RELEASE_KIND,
        _ => CLONE_KIND,
    }
}

fn is_full_commit(text: &str) -> bool {
    text.len() == COMMIT_LENGTH && text.chars().all(|character| character.is_ascii_hexdigit())
}

fn git_output(directory: &Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(directory)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8(output.stdout).ok()?.trim().to_owned())
}

/// Reruns the script when the checked-out commit moves: the HEAD file of the
/// worktree and the branch file it points to (kept in the common git
/// directory). A packed branch is only noticed at the next change of the
/// sources, which is fine: `cargo install` always builds fresh.
fn watch_head(directory: &Path) {
    if let Some(git_directory) = git_output(directory, &["rev-parse", "--absolute-git-dir"]) {
        watch_if_exists(&PathBuf::from(git_directory).join("HEAD"));
    }
    let common_directory =
        git_output(directory, &["rev-parse", "--git-common-dir"]).map(|path| directory.join(path));
    let branch = git_output(directory, &["symbolic-ref", "-q", "HEAD"]);
    if let (Some(common_directory), Some(branch)) = (common_directory, branch) {
        watch_if_exists(&common_directory.join(branch));
    }
}

fn watch_if_exists(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}
