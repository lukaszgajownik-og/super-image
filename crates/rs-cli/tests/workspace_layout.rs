//! Checks of the repository layout required by US-001.
//!
//! These are plain file-system checks: they need no extra dependencies and
//! run on every platform with `cargo test --workspace`.

use std::fs;
use std::path::{Path, PathBuf};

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

const CORE_CRATES: [&str; 3] = ["rs-dsl", "rs-engine", "rs-bots"];

fn repo_root() -> PathBuf {
    // crates/rs-cli -> repository root
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-cli lives two levels below the repository root")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

// US-001 N-4
#[test]
fn workspace_contains_every_crate_from_the_prd() {
    let root = repo_root();
    let workspace = read(&root.join("Cargo.toml"));
    assert!(
        workspace.contains(r#"members = ["crates/*"]"#),
        "root Cargo.toml must list crates/* as workspace members"
    );
    for name in ALL_CRATES {
        let manifest = read(&root.join("crates").join(name).join("Cargo.toml"));
        assert!(
            manifest.contains(&format!("name = \"{name}\"")),
            "crates/{name}/Cargo.toml must declare package {name}"
        );
    }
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
    for name in CORE_CRATES {
        let lib = read(&root.join("crates").join(name).join("src").join("lib.rs"));
        assert!(
            lib.lines()
                .any(|line| line.trim() == "#![forbid(unsafe_code)]"),
            "crates/{name}/src/lib.rs must contain #![forbid(unsafe_code)]"
        );
    }
}
