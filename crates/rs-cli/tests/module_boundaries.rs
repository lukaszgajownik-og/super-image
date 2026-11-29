//! US-002: module boundaries of the core, checked on `cargo metadata`.
//!
//! The core crates (`core` in `[workspace.metadata.rulesmith]` of the root
//! Cargo.toml) may depend, through normal and build dependencies, directly
//! or transitively, only on core crates below them and on the external
//! crates listed in `core-allowed-external`. In particular they never reach
//! rs-cli, rs-report, rs-translate or rs-sim (N-4), and they bring in no
//! external crate nobody has looked at (N-3: it might use files, network or
//! threads, or not build for wasm32-unknown-unknown).
//!
//! `cargo metadata` JSON is read with `serde_json::Value` rather than the
//! `cargo_metadata` crate: only five fields are needed, and `serde_json`
//! alone is a much smaller dev-dependency than `cargo_metadata` with its
//! serde derive, semver, camino and cargo-platform.
//!
//! US-002 N-3 N-4

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;

use common::{Boundaries, boundaries, metadata, metadata_of, scratch_workspace};
use serde_json::{Value, json};

/// The crates the story names: the core and what it must never reach.
const STORY_CORE: [&str; 3] = ["rs-dsl", "rs-engine", "rs-bots"];
const STORY_FORBIDDEN: [&str; 4] = ["rs-cli", "rs-report", "rs-translate", "rs-sim"];

// ---------------------------------------------------------------------------
// The checker.
// ---------------------------------------------------------------------------

/// The dependency graph, restricted to normal and build edges: the resolved
/// graph plus every workspace crate a member declares. Cargo drops a
/// dependency on a crate without a lib target (rs-cli) from `resolve` with
/// only a warning, but the manifest still says the core depends on it.
struct Graph {
    name: BTreeMap<String, String>,
    members: BTreeSet<String>,
    edges: BTreeMap<String, BTreeSet<String>>,
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("cargo metadata: missing string `{key}` in {v}"))
}

fn array_field<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_else(|| panic!("cargo metadata: missing array `{key}`"))
}

/// A dependency edge counts if any of its kinds is normal (`null`) or build.
/// Dev-dependencies never reach the browser build.
fn ships(dep: &Value) -> bool {
    array_field(dep, "dep_kinds")
        .iter()
        .any(|k| matches!(k.get("kind").and_then(Value::as_str), None | Some("build")))
}

impl Graph {
    fn from_metadata(metadata: &Value) -> Self {
        let name = array_field(metadata, "packages")
            .iter()
            .map(|p| {
                (
                    str_field(p, "id").to_owned(),
                    str_field(p, "name").to_owned(),
                )
            })
            .collect();
        let members = array_field(metadata, "workspace_members")
            .iter()
            .map(|m| m.as_str().expect("member ids are strings").to_owned())
            .collect();
        let resolve = metadata
            .get("resolve")
            .expect("cargo metadata was run without --no-deps");
        let mut edges: BTreeMap<String, BTreeSet<String>> = array_field(resolve, "nodes")
            .iter()
            .map(|node| {
                let deps = array_field(node, "deps")
                    .iter()
                    .filter(|d| ships(d))
                    .map(|d| str_field(d, "pkg").to_owned())
                    .collect();
                (str_field(node, "id").to_owned(), deps)
            })
            .collect();
        let mut graph = Self {
            name,
            members,
            edges: BTreeMap::new(),
        };
        for (from, to) in graph.declared_member_edges(metadata) {
            edges.entry(from).or_default().insert(to);
        }
        graph.edges = edges;
        graph
    }

    /// (member, member) pairs from the declared, non-dev dependencies of
    /// every workspace member on another workspace member.
    fn declared_member_edges(&self, metadata: &Value) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        for package in array_field(metadata, "packages") {
            let from = str_field(package, "id");
            if !self.members.contains(from) {
                continue;
            }
            let declared = package
                .get("dependencies")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            for dep in declared {
                if dep.get("kind").and_then(Value::as_str) == Some("dev") {
                    continue;
                }
                if let Some(to) = self.member_id(str_field(dep, "name")) {
                    pairs.push((from.to_owned(), to.clone()));
                }
            }
        }
        pairs
    }

    fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.name.get(id).map_or(id, String::as_str)
    }

    fn member_id(&self, name: &str) -> Option<&String> {
        self.members.iter().find(|id| self.name(id) == name)
    }

    /// Every package reachable from `start`, with the chain of names that
    /// leads to it (shortest, deterministic: BFS over sorted edges).
    fn reachable(&self, start: &str) -> BTreeMap<String, Vec<String>> {
        let mut paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut queue = VecDeque::from([start.to_owned()]);
        paths.insert(start.to_owned(), vec![self.name(start).to_owned()]);
        while let Some(id) = queue.pop_front() {
            let here = paths[&id].clone();
            for next in self.edges.get(&id).into_iter().flatten() {
                if !paths.contains_key(next) {
                    let mut path = here.clone();
                    path.push(self.name(next).to_owned());
                    paths.insert(next.clone(), path);
                    queue.push_back(next.clone());
                }
            }
        }
        paths.remove(start);
        paths
    }
}

/// All boundary violations, one readable line each. Empty means OK.
fn violations(metadata: &Value, b: &Boundaries) -> Vec<String> {
    let graph = Graph::from_metadata(metadata);
    let mut found = Vec::new();
    for (layer, core) in b.core.iter().enumerate() {
        let Some(start) = graph.member_id(core) else {
            found.push(format!("core crate `{core}` is not a workspace member"));
            continue;
        };
        let below = &b.core[..layer];
        for (id, path) in graph.reachable(start) {
            let dep = graph.name(&id);
            let chain = path.join(" -> ");
            if graph.members.contains(&id) {
                if b.forbidden_for_core.iter().any(|f| f == dep) {
                    found.push(format!(
                        "{chain}: core crate `{core}` must not depend on `{dep}` (N-4)"
                    ));
                } else if !below.iter().any(|c| c == dep) {
                    found.push(format!(
                        "{chain}: core crate `{core}` may depend only on core crates \
                         listed before it in `core` ({below:?}), not on `{dep}`"
                    ));
                }
            } else if !b.allowed_external.contains_key(dep) {
                found.push(format!(
                    "{chain}: external crate `{dep}` is not in \
                     [workspace.metadata.rulesmith.core-allowed-external]; review it \
                     (no files, network or threads, builds for wasm32) and add it \
                     there with the reason (N-3)"
                ));
            }
        }
    }
    found
}

/// Problems with the configuration itself. Empty means OK.
fn config_problems(metadata: &Value, b: &Boundaries) -> Vec<String> {
    let graph = Graph::from_metadata(metadata);
    let members: BTreeSet<&str> = graph.members.iter().map(|id| graph.name(id)).collect();
    let mut problems = Vec::new();

    let mut seen = BTreeSet::new();
    for name in b.core.iter().chain(&b.non_core) {
        if !seen.insert(name.as_str()) {
            problems.push(format!("`{name}` is listed twice in core/non-core"));
        }
        if !members.contains(name.as_str()) {
            problems.push(format!("`{name}` is listed but is not a workspace member"));
        }
    }
    for name in &members {
        if !seen.contains(name) {
            problems.push(format!(
                "workspace member `{name}` is in neither `core` nor `non-core`"
            ));
        }
    }
    for name in &b.forbidden_for_core {
        if !b.non_core.contains(name) {
            problems.push(format!("forbidden-for-core `{name}` is not in `non-core`"));
        }
    }
    for (name, reason) in &b.allowed_external {
        if members.contains(name.as_str()) {
            problems.push(format!(
                "core-allowed-external `{name}` is a workspace crate, not an external one"
            ));
        }
        if reason.trim().is_empty() {
            problems.push(format!("core-allowed-external `{name}` has no reason"));
        }
    }
    problems
}

// ---------------------------------------------------------------------------
// The real workspace.
// ---------------------------------------------------------------------------

// US-002 N-4: criterion 1 on the real dependency graph.
#[test]
fn core_crates_do_not_reach_cli_report_translate_or_sim() {
    let found = violations(metadata(), &boundaries());
    assert!(
        found.is_empty(),
        "core module boundaries are broken:\n  {}",
        found.join("\n  ")
    );
}

// US-002 N-4: the configuration covers what the story requires.
#[test]
fn boundaries_config_names_the_story_crates() {
    let b = boundaries();
    for name in STORY_CORE {
        assert!(b.core.iter().any(|c| c == name), "`{name}` must be core");
    }
    for name in STORY_FORBIDDEN {
        assert!(
            b.forbidden_for_core.iter().any(|c| c == name),
            "`{name}` must be in forbidden-for-core"
        );
    }
}

// US-002 N-3 N-4: criterion 2, the explicit lists are consistent and every
// workspace member is classified, so a new crate cannot slip past.
#[test]
fn boundaries_config_is_consistent_with_the_workspace() {
    let problems = config_problems(metadata(), &boundaries());
    assert!(
        problems.is_empty(),
        "[workspace.metadata.rulesmith] in the root Cargo.toml:\n  {}",
        problems.join("\n  ")
    );
}

// ---------------------------------------------------------------------------
// The checker on synthetic graphs: it must fail exactly when it should.
// ---------------------------------------------------------------------------

type Dep<'a> = (&'a str, &'a [&'a str]);

fn id(name: &str) -> String {
    if name.starts_with("rs-") {
        format!("path+file:///ws/crates/{name}#0.1.0")
    } else {
        format!("registry+https://github.com/rust-lang/crates.io-index#{name}@1.0.0")
    }
}

/// Fake `cargo metadata` output. Names starting with `rs-` are workspace
/// members; kinds are "normal", "build" or "dev".
fn fake_metadata(nodes: &[(&str, &[Dep<'_>])]) -> Value {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for (name, deps) in nodes {
        names.insert(name);
        names.extend(deps.iter().map(|(d, _)| *d));
    }
    for (name, _) in rs_workspace() {
        names.insert(name);
    }
    let packages: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "id": id(n) }))
        .collect();
    let members: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with("rs-"))
        .map(|n| id(n))
        .collect();
    let resolve: Vec<Value> = names
        .iter()
        .map(|n| {
            let deps: Vec<Value> = nodes
                .iter()
                .filter(|(m, _)| m == n)
                .flat_map(|(_, deps)| deps.iter())
                .map(|(d, kinds)| {
                    let kinds: Vec<Value> = kinds
                        .iter()
                        .map(|k| match *k {
                            "normal" => json!({ "kind": null, "target": null }),
                            other => json!({ "kind": other, "target": null }),
                        })
                        .collect();
                    json!({ "name": d.replace('-', "_"), "pkg": id(d), "dep_kinds": kinds })
                })
                .collect();
            json!({ "id": id(n), "deps": deps })
        })
        .collect();
    json!({
        "packages": packages,
        "workspace_members": members,
        "resolve": { "nodes": resolve },
    })
}

/// The workspace as it is today: engine -> dsl, bots -> engine.
fn rs_workspace() -> Vec<Dep<'static>> {
    vec![
        ("rs-dsl", &[]),
        ("rs-engine", &[]),
        ("rs-bots", &[]),
        ("rs-sim", &[]),
        ("rs-fuzz", &[]),
        ("rs-goals", &[]),
        ("rs-report", &[]),
        ("rs-translate", &[]),
        ("rs-cli", &[]),
    ]
}

fn story_boundaries(allowed: &[&str]) -> Boundaries {
    let to_vec = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect();
    Boundaries {
        core: to_vec(&STORY_CORE),
        non_core: to_vec(&[
            "rs-sim",
            "rs-fuzz",
            "rs-goals",
            "rs-report",
            "rs-translate",
            "rs-cli",
        ]),
        forbidden_for_core: to_vec(&STORY_FORBIDDEN),
        allowed_external: allowed
            .iter()
            .map(|n| ((*n).to_owned(), "reviewed".to_owned()))
            .collect(),
    }
}

const BASE: [(&str, &[Dep<'static>]); 2] = [
    ("rs-engine", &[("rs-dsl", &["normal"])]),
    ("rs-bots", &[("rs-engine", &["normal"])]),
];

fn with_base<'a>(extra: &[(&'a str, &'a [Dep<'a>])]) -> Vec<(&'a str, &'a [Dep<'a>])> {
    let mut nodes: Vec<(&str, &[Dep<'_>])> = Vec::new();
    for (name, deps) in BASE.iter().chain(extra) {
        nodes.push((name, deps));
    }
    nodes
}

fn assert_violation(found: &[String], needle: &str) {
    assert!(
        found.iter().any(|v| v.contains(needle)),
        "expected a violation containing `{needle}`, got {found:#?}"
    );
}

// US-002 N-4: the layered graph of today passes.
#[test]
fn checker_accepts_the_layered_core() {
    let m = fake_metadata(&with_base(&[
        ("rs-sim", &[("rs-bots", &["normal"])]),
        (
            "rs-cli",
            &[("rs-sim", &["normal"]), ("rs-report", &["normal"])],
        ),
    ]));
    assert_eq!(violations(&m, &story_boundaries(&[])), Vec::<String>::new());
    assert_eq!(
        config_problems(&m, &story_boundaries(&[])),
        Vec::<String>::new()
    );
}

// US-002 N-4: a direct normal dependency on each forbidden crate fails.
#[test]
fn checker_rejects_direct_dependency_on_each_forbidden_crate() {
    for core in STORY_CORE {
        for forbidden in STORY_FORBIDDEN {
            let deps: [Dep<'_>; 1] = [(forbidden, &["normal"])];
            let m = fake_metadata(&with_base(&[(core, &deps)]));
            let found = violations(&m, &story_boundaries(&[]));
            assert_violation(
                &found,
                &format!("core crate `{core}` must not depend on `{forbidden}` (N-4)"),
            );
        }
    }
}

// US-002 N-4: a transitive dependency through a non-core crate fails, and
// the message shows the chain.
#[test]
fn checker_rejects_transitive_dependency() {
    let m = fake_metadata(&with_base(&[
        ("rs-bots", &[("rs-goals", &["normal"])]),
        ("rs-goals", &[("rs-report", &["normal"])]),
    ]));
    let found = violations(&m, &story_boundaries(&[]));
    assert_violation(
        &found,
        "rs-bots -> rs-goals -> rs-report: core crate `rs-bots`",
    );
    assert_violation(
        &found,
        "rs-bots -> rs-goals: core crate `rs-bots` may depend only",
    );
}

// US-002 N-4: a transitive dependency through an external crate fails too.
#[test]
fn checker_rejects_forbidden_crate_behind_an_external_one() {
    let m = fake_metadata(&with_base(&[
        ("rs-dsl", &[("helper", &["normal"])]),
        ("helper", &[("rs-translate", &["normal"])]),
    ]));
    let found = violations(&m, &story_boundaries(&["helper"]));
    assert_violation(
        &found,
        "rs-dsl -> helper -> rs-translate: core crate `rs-dsl`",
    );
}

// US-002 N-4: build dependencies count, they run on the build machine but
// are part of the core's build.
#[test]
fn checker_rejects_build_dependency() {
    let m = fake_metadata(&with_base(&[("rs-dsl", &[("rs-translate", &["build"])])]));
    let found = violations(&m, &story_boundaries(&[]));
    assert_violation(
        &found,
        "rs-dsl -> rs-translate: core crate `rs-dsl` must not",
    );
    // A dependency used both as dev and build is still a build dependency.
    let m = fake_metadata(&with_base(&[("rs-dsl", &[("rs-sim", &["dev", "build"])])]));
    let found = violations(&m, &story_boundaries(&[]));
    assert_violation(&found, "core crate `rs-dsl` must not depend on `rs-sim`");
}

// US-002 N-4: a dependency Cargo leaves out of `resolve` (rs-cli has no lib
// target) still counts, through the declared dependencies of the manifest.
#[test]
fn checker_rejects_declared_dependency_missing_from_resolve() {
    for (core, kind) in [("rs-dsl", Value::Null), ("rs-bots", json!("build"))] {
        let mut m = fake_metadata(&with_base(&[]));
        let packages = m["packages"].as_array_mut().expect("packages");
        let package = packages
            .iter_mut()
            .find(|p| p["name"] == core)
            .expect("core package");
        package["dependencies"] = json!([
            { "name": "rs-cli", "kind": kind, "source": null },
            { "name": "rs-report", "kind": "dev", "source": null },
        ]);
        let found = violations(&m, &story_boundaries(&[]));
        assert_violation(
            &found,
            &format!("{core} -> rs-cli: core crate `{core}` must not depend on `rs-cli` (N-4)"),
        );
        assert!(
            found.iter().all(|v| !v.contains("rs-report")),
            "dev-dependency reported: {found:#?}"
        );
    }
}

// US-002 N-4: dev-dependencies are not restricted.
#[test]
fn checker_ignores_dev_dependencies() {
    let m = fake_metadata(&with_base(&[
        (
            "rs-engine",
            &[("rs-dsl", &["normal"]), ("rs-sim", &["dev"])],
        ),
        (
            "rs-bots",
            &[("rs-engine", &["normal"]), ("proptest", &["dev"])],
        ),
    ]));
    assert_eq!(violations(&m, &story_boundaries(&[])), Vec::<String>::new());
}

// US-002 N-4: a lower layer must not depend on a higher one.
#[test]
fn checker_rejects_dependency_on_a_higher_core_layer() {
    let m = fake_metadata(&with_base(&[("rs-dsl", &[("rs-bots", &["normal"])])]));
    let found = violations(&m, &story_boundaries(&[]));
    assert_violation(
        &found,
        "rs-dsl -> rs-bots: core crate `rs-dsl` may depend only",
    );
}

// US-002 N-3: criterion 2, every external crate, direct or transitive, must
// be on the allowlist.
#[test]
fn checker_rejects_external_crates_not_on_the_allowlist() {
    let m = fake_metadata(&with_base(&[
        (
            "rs-engine",
            &[("rs-dsl", &["normal"]), ("indexmap", &["normal"])],
        ),
        ("indexmap", &[("hashbrown", &["normal"])]),
    ]));
    let found = violations(&m, &story_boundaries(&[]));
    assert_violation(&found, "rs-engine -> indexmap: external crate `indexmap`");
    assert_violation(
        &found,
        "rs-engine -> indexmap -> hashbrown: external crate `hashbrown`",
    );
    // rs-bots reaches them through rs-engine and is reported as well.
    assert_violation(&found, "rs-bots -> rs-engine -> indexmap: external crate");

    let found = violations(&m, &story_boundaries(&["indexmap"]));
    assert!(
        found.iter().all(|v| !v.contains("`indexmap`")),
        "{found:#?}"
    );
    assert_violation(&found, "external crate `hashbrown`");

    let found = violations(&m, &story_boundaries(&["indexmap", "hashbrown"]));
    assert_eq!(found, Vec::<String>::new());
}

// US-002 N-4: a member outside both lists, a stale entry or a workspace
// crate on the external allowlist is reported.
#[test]
fn config_check_rejects_unclassified_and_stale_entries() {
    let m = fake_metadata(&with_base(&[("rs-new", &[])]));
    let mut b = story_boundaries(&["rs-sim"]);
    b.non_core.push("rs-gone".to_owned());
    b.allowed_external
        .insert("helper".to_owned(), " ".to_owned());
    b.forbidden_for_core.push("rs-dsl".to_owned());
    let problems = config_problems(&m, &b);
    for needle in [
        "workspace member `rs-new` is in neither",
        "`rs-gone` is listed but is not a workspace member",
        "core-allowed-external `rs-sim` is a workspace crate",
        "core-allowed-external `helper` has no reason",
        "forbidden-for-core `rs-dsl` is not in `non-core`",
    ] {
        assert_violation(&problems, needle);
    }
}

// ---------------------------------------------------------------------------
// End to end: real manifests with bad dependencies make the check fail.
// ---------------------------------------------------------------------------

fn add_dependency(manifest: &std::path::Path, table: &str, line: &str) {
    // Normalise line endings: a checkout with CRLF must not get a second
    // `[dependencies]` table.
    let text = common::read(manifest).replace("\r\n", "\n");
    let header = format!("[{table}]\n");
    let text = if text.contains(&header) {
        text.replacen(&header, &format!("{header}{line}\n"), 1)
    } else {
        format!("{text}\n{header}{line}\n")
    };
    fs::write(manifest, text).expect("write manifest");
}

// US-002 N-3 N-4: in a copy of the workspace, add a transitive normal
// dependency, a build dependency and an external crate to the core, then run
// the same check on the real `cargo metadata` of that copy.
#[test]
fn check_fails_on_a_workspace_with_bad_core_dependencies() {
    let b = boundaries();
    let all: Vec<String> = b.core.iter().chain(&b.non_core).cloned().collect();
    let scratch = scratch_workspace("bad-deps", &all);
    let manifest = |name: &str| scratch.join("crates").join(name).join("Cargo.toml");

    add_dependency(
        &manifest("rs-bots"),
        "dependencies",
        r#"rs-goals = { path = "../rs-goals" }"#,
    );
    add_dependency(
        &manifest("rs-goals"),
        "dependencies",
        r#"rs-report = { path = "../rs-report" }"#,
    );
    add_dependency(
        &manifest("rs-dsl"),
        "build-dependencies",
        r#"rs-translate = { path = "../rs-translate" }"#,
    );
    // rs-cli has no lib target: Cargo drops it from `resolve`.
    add_dependency(
        &manifest("rs-engine"),
        "dependencies",
        r#"rs-cli = { path = "../rs-cli" }"#,
    );
    // Already in Cargo.lock as a dev-dependency of rs-cli, so this resolves
    // offline.
    add_dependency(
        &manifest("rs-engine"),
        "dependencies",
        r#"serde_json = "1""#,
    );

    let m = metadata_of(&scratch, true);
    assert!(config_problems(&m, &b).is_empty());
    let found = violations(&m, &b);
    for needle in [
        "rs-bots -> rs-goals -> rs-report: core crate `rs-bots` must not depend on `rs-report` (N-4)",
        "rs-bots -> rs-goals: core crate `rs-bots` may depend only",
        "rs-dsl -> rs-translate: core crate `rs-dsl` must not depend on `rs-translate` (N-4)",
        "rs-engine -> rs-cli: core crate `rs-engine` must not depend on `rs-cli` (N-4)",
        "rs-engine -> serde_json: external crate `serde_json` is not in",
    ] {
        assert_violation(&found, needle);
    }
}
