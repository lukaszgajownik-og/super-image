//! Checks of the repository layout required by US-001.
//!
//! Workspace membership comes from `cargo metadata`; the list of core crates
//! from `[workspace.metadata.rulesmith]` in the root Cargo.toml (US-002).

mod common;

use std::path::{Component, Path};

use common::{boundaries, metadata, read, repo_root};
use serde_json::Value;

const ALL_CRATES: [&str; 9] = [
    "rs-dsl",
    "rs-engine",
    "rs-bots",
    "rs-sim",
    "rs-fuzz",
    "rs-goals",
    "rs-report",
    "rs-translate",
    "rs-cli",
];

/// `crates/<name>/Cargo.toml` relative to the workspace root, if the
/// manifest is there.
fn crate_dir_name(workspace_root: &Path, manifest: &Path) -> Option<String> {
    let rel = manifest.strip_prefix(workspace_root).ok()?;
    match rel.components().collect::<Vec<_>>().as_slice() {
        [
            Component::Normal(c),
            Component::Normal(n),
            Component::Normal(f),
        ] if *c == "crates" && *f == "Cargo.toml" => n.to_str().map(str::to_owned),
        _ => None,
    }
}

/// `reference/<game>/Cargo.toml` relative to the workspace root: the
/// directory name of a reference implementation (US-202).
fn reference_dir_name(workspace_root: &Path, manifest: &Path) -> Option<String> {
    let rel = manifest.strip_prefix(workspace_root).ok()?;
    match rel.components().collect::<Vec<_>>().as_slice() {
        [
            Component::Normal(r),
            Component::Normal(g),
            Component::Normal(f),
        ] if *r == "reference" && *f == "Cargo.toml" => g.to_str().map(str::to_owned),
        _ => None,
    }
}

// US-001 N-4 (US-002: checked through `cargo metadata`, not manifest text)
#[test]
fn workspace_contains_every_crate_from_the_prd() {
    let m = metadata();
    let root = Path::new(m["workspace_root"].as_str().expect("workspace_root"));
    let members: Vec<&str> = m["workspace_members"]
        .as_array()
        .expect("workspace_members")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut found = Vec::new();
    for package in m["packages"].as_array().expect("packages") {
        let id = package["id"].as_str().expect("package id");
        if !members.contains(&id) {
            continue;
        }
        let name = package["name"].as_str().expect("package name");
        let manifest = Path::new(package["manifest_path"].as_str().expect("manifest_path"));
        if let Some(game) = reference_dir_name(root, manifest) {
            // US-202: reference implementations live in reference/<game>/
            // and are non-core.
            assert!(
                boundaries().non_core.iter().any(|c| c == name),
                "reference member `{name}` (reference/{game}) must be non-core"
            );
            continue;
        }
        assert_eq!(
            crate_dir_name(root, manifest).as_deref(),
            Some(name),
            "member `{name}` must live in crates/{name}/, found {}",
            manifest.display()
        );
        found.push(name);
    }
    found.sort_unstable();
    let mut expected = ALL_CRATES.to_vec();
    expected.sort_unstable();
    assert_eq!(found, expected, "workspace members differ from the PRD");
}

// US-001
#[test]
fn cli_crate_builds_the_rulesmith_binary() {
    // Cargo sets this variable only if the package has a binary named `rulesmith`.
    let bin = Path::new(env!("CARGO_BIN_EXE_rulesmith"));
    assert!(bin.is_file(), "missing binary {}", bin.display());
}

// US-001
#[test]
fn repository_has_games_reference_and_docs_directories() {
    let root = repo_root();
    for dir in ["games", "reference", "docs"] {
        assert!(root.join(dir).is_dir(), "missing directory {dir}/");
    }
    for dir in ["games", "reference"] {
        assert!(
            root.join(dir).join("README.md").is_file(),
            "missing {dir}/README.md"
        );
    }
}

// US-001 N-7
#[test]
fn core_crates_forbid_unsafe_code() {
    let root = repo_root();
    for name in boundaries().core {
        let lib = read(&root.join("crates").join(&name).join("src").join("lib.rs"));
        assert!(
            lib.lines()
                .any(|line| line.trim() == "#![forbid(unsafe_code)]"),
            "crates/{name}/src/lib.rs must contain #![forbid(unsafe_code)]"
        );
    }
}
