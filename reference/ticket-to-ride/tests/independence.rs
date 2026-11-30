//! The reference implementation is independent of the engine (US-202): it
//! reaches no Rulesmith crate, directly or transitively, and it is a
//! non-core member of the workspace.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use serde_json::Value;

const PACKAGE: &str = env!("CARGO_PKG_NAME");

fn metadata() -> Value {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline", "--locked"])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "cargo metadata failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("metadata is JSON")
}

// US-202: no dependency of any kind on rs-dsl, rs-engine, rs-bots or any
// other workspace crate, direct or transitive.
#[test]
fn us202_reference_reaches_no_rulesmith_crate() {
    let m = metadata();
    let names: BTreeMap<&str, &str> = m["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|p| {
            (
                p["id"].as_str().expect("id"),
                p["name"].as_str().expect("name"),
            )
        })
        .collect();
    let members: BTreeSet<&str> = m["workspace_members"]
        .as_array()
        .expect("members")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let nodes: BTreeMap<&str, Vec<&str>> = m["resolve"]["nodes"]
        .as_array()
        .expect("resolve nodes")
        .iter()
        .map(|n| {
            let deps = n["deps"]
                .as_array()
                .expect("deps")
                .iter()
                .filter_map(|d| d["pkg"].as_str())
                .collect();
            (n["id"].as_str().expect("id"), deps)
        })
        .collect();
    let me = names
        .iter()
        .find(|(id, name)| **name == PACKAGE && members.contains(**id))
        .map(|(id, _)| *id)
        .expect("this package is a workspace member");

    // Every kind of dependency (normal, build, dev), transitively.
    let mut seen = BTreeSet::new();
    let mut stack = vec![me];
    while let Some(id) = stack.pop() {
        for dep in nodes.get(id).into_iter().flatten() {
            if seen.insert(*dep) {
                stack.push(dep);
            }
        }
    }
    let reached: Vec<&str> = seen.iter().map(|id| names[id]).collect();
    for forbidden in ["rs-dsl", "rs-engine", "rs-bots"] {
        assert!(
            !reached.contains(&forbidden),
            "{PACKAGE} must not depend on {forbidden}; it reaches {reached:?}"
        );
    }
    let workspace: Vec<&str> = seen
        .iter()
        .filter(|id| members.contains(**id))
        .map(|id| names[id])
        .collect();
    assert!(
        workspace.is_empty(),
        "{PACKAGE} reaches workspace crates {workspace:?}"
    );
}

// US-202 N-4: the crate is listed as non-core in the boundary
// configuration, so the core can never depend on it.
#[test]
fn us202_reference_is_non_core() {
    let m = metadata();
    let cfg = &m["metadata"]["rulesmith"];
    let list = |key: &str| -> Vec<String> {
        cfg[key]
            .as_array()
            .unwrap_or_else(|| panic!("{key} is a list"))
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    assert!(list("non-core").contains(&PACKAGE.to_owned()));
    assert!(!list("core").contains(&PACKAGE.to_owned()));
}

// US-202: the sources name no Rulesmith crate (a dependency added later
// under another name would still show up here).
#[test]
fn us202_sources_do_not_use_engine_crates() {
    let sources = [
        include_str!("../src/lib.rs"),
        include_str!("../src/action.rs"),
        include_str!("../src/driver.rs"),
        include_str!("../src/error.rs"),
        include_str!("../src/game.rs"),
        include_str!("../src/rng.rs"),
        include_str!("../src/snapshot.rs"),
        include_str!("../src/types.rs"),
        include_str!("../src/data.rs"),
        include_str!("../Cargo.toml"),
    ];
    for text in sources {
        for name in [
            "rs_dsl",
            "rs_engine",
            "rs_bots",
            "rs-dsl",
            "rs-engine",
            "rs-bots",
        ] {
            assert!(!text.contains(name), "source mentions {name}");
        }
    }
}
