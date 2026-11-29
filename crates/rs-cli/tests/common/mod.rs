//! Helpers shared by the workspace-structure tests of US-001 and US-002.
//!
//! Each test file uses a different subset, hence the `dead_code` allowance.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use serde_json::Value;

/// Repository root: `crates/rs-cli` lives two levels below it.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-cli lives two levels below the repository root")
        .to_path_buf()
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A `cargo` command that does not inherit settings meant for the outer build.
pub fn cargo() -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CLIPPY_CONF_DIR");
    cmd
}

pub fn run(cmd: &mut Command) -> Output {
    cmd.output().expect("failed to start cargo")
}

pub fn log(out: &Output) -> String {
    format!(
        "status: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `cargo metadata` of the workspace in `dir`, with dependencies resolved
/// for all features and all platforms, so that optional and
/// target-specific dependencies are visible too.
pub fn metadata_of(dir: &Path, offline: bool) -> Value {
    let mut cmd = cargo();
    cmd.current_dir(dir)
        .args(["metadata", "--format-version", "1", "--all-features"]);
    if offline {
        cmd.arg("--offline");
    }
    let out = run(&mut cmd);
    assert!(out.status.success(), "cargo metadata failed\n{}", log(&out));
    serde_json::from_slice(&out.stdout).expect("cargo metadata prints JSON")
}

/// `cargo metadata` of this repository, computed once per test binary.
pub fn metadata() -> &'static Value {
    static METADATA: OnceLock<Value> = OnceLock::new();
    METADATA.get_or_init(|| metadata_of(&repo_root(), false))
}

/// `[workspace.metadata.rulesmith]` from the root Cargo.toml: the single
/// place that says which crates are core and what they may depend on.
#[derive(Debug, Clone)]
pub struct Boundaries {
    /// Core crates, bottom layer first.
    pub core: Vec<String>,
    pub non_core: Vec<String>,
    pub forbidden_for_core: Vec<String>,
    /// External crate name -> reason the core needs it.
    pub allowed_external: BTreeMap<String, String>,
}

fn string_list(table: &Value, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("[workspace.metadata.rulesmith] needs an array `{key}`"))
        .iter()
        .map(|v| {
            v.as_str()
                .unwrap_or_else(|| panic!("`{key}` must contain strings, got {v}"))
                .to_owned()
        })
        .collect()
}

impl Boundaries {
    pub fn from_metadata(metadata: &Value) -> Self {
        let table = metadata
            .get("metadata")
            .and_then(|m| m.get("rulesmith"))
            .unwrap_or_else(|| panic!("root Cargo.toml has no [workspace.metadata.rulesmith]"));
        let allowed_external = table
            .get("core-allowed-external")
            .and_then(Value::as_object)
            .unwrap_or_else(|| {
                panic!("[workspace.metadata.rulesmith.core-allowed-external] must be a table")
            })
            .iter()
            .map(|(name, reason)| {
                let reason = reason.as_str().unwrap_or_else(|| {
                    panic!("core-allowed-external.{name} must be a string with the reason")
                });
                (name.clone(), reason.to_owned())
            })
            .collect();
        Self {
            core: string_list(table, "core"),
            non_core: string_list(table, "non-core"),
            forbidden_for_core: string_list(table, "forbidden-for-core"),
            allowed_external,
        }
    }
}

/// The boundaries of this repository.
pub fn boundaries() -> Boundaries {
    Boundaries::from_metadata(metadata())
}

/// Copies a directory tree, skipping `target` directories.
pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for entry in fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("dir entry");
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            if entry.file_name() != "target" {
                copy_dir(&src, &dst);
            }
        } else {
            fs::copy(&src, &dst).expect("copy file");
        }
    }
}

/// A fresh copy of the repository's root manifests and of the given crates
/// in `CARGO_TARGET_TMPDIR/<tag>`, for tests that break things on purpose.
pub fn scratch_workspace(tag: &str, crates: &[String]) -> PathBuf {
    let root = repo_root();
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("us002")
        .join(tag);
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(scratch.join("crates")).expect("mkdir");
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        if root.join(f).is_file() {
            fs::copy(root.join(f), scratch.join(f)).expect("copy root file");
        }
    }
    for name in crates {
        copy_dir(
            &root.join("crates").join(name),
            &scratch.join("crates").join(name),
        );
    }
    scratch
}
