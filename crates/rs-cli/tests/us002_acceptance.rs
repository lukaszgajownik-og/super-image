//! US-002 acceptance tests (black box): module boundaries of the core.
//!
//! The public contract of the story is `[workspace.metadata.rulesmith]` in
//! the root `Cargo.toml` (core crates, non-core crates, forbidden crates and
//! the allowlist of external crates) and the N-3 bans in the `clippy.toml`
//! of every core crate. These tests:
//!
//! 1. read that contract through `cargo metadata` and check the real
//!    workspace against it with an independent checker;
//! 2. copy the workspace to a scratch directory, break one rule at a time and
//!    prove that the CI gate (`cargo test`, `cargo clippy -D warnings`)
//!    really turns red;
//! 3. inject code into a scratch copy of the core and check that the clippy
//!    gate rejects every way of reaching files, network and threads.
//!
//! US-002 N-3 N-4 (and the US-001 follow-ups: `clippy::string_slice` in the
//! core, the full set of lint attributes in every core crate, workspace
//! members checked through `cargo metadata`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

// ---------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------

const STORY_CORE: [&str; 3] = ["rs-dsl", "rs-engine", "rs-bots"];
const STORY_FORBIDDEN: [&str; 4] = ["rs-cli", "rs-report", "rs-translate", "rs-sim"];

fn workspace_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("rs-cli lives in <root>/crates/rs-cli");
    assert!(root.join("Cargo.toml").is_file());
    root.to_path_buf()
}

fn cargo() -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    // The nested cargo must not inherit settings meant for the outer build.
    cmd.env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_MAKEFLAGS")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TERM_COLOR", "never");
    cmd
}

fn run(cmd: &mut Command) -> Output {
    cmd.output().expect("failed to start cargo")
}

fn text(out: &Output) -> String {
    format!(
        "status: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn write(path: &Path, content: &str) {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).expect("mkdir");
    }
    fs::write(path, content).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}

/// `cargo metadata` of the workspace at `root`, all features, all platforms.
fn metadata(root: &Path, no_deps: bool) -> Value {
    let mut cmd = cargo();
    cmd.current_dir(root)
        .args(["metadata", "--offline", "--format-version", "1"]);
    if no_deps {
        cmd.arg("--no-deps");
    } else {
        cmd.arg("--all-features");
    }
    let out = run(&mut cmd);
    assert!(
        out.status.success(),
        "cargo metadata failed\n{}",
        text(&out)
    );
    serde_json::from_slice(&out.stdout).expect("cargo metadata prints JSON")
}

fn str_list(v: &Value, what: &str) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("{what} must be an array of crate names, got {v}"))
        .iter()
        .map(|x| {
            x.as_str()
                .unwrap_or_else(|| panic!("{what} must contain strings, got {x}"))
                .to_owned()
        })
        .collect()
}

struct Config {
    core: Vec<String>,
    non_core: Vec<String>,
    forbidden: Vec<String>,
    allowed_external: BTreeMap<String, Value>,
}

fn config(meta: &Value) -> Config {
    let rs = &meta["metadata"]["rulesmith"];
    assert!(
        rs.is_object(),
        "[workspace.metadata.rulesmith] is missing from the root Cargo.toml"
    );
    let allowed = rs["core-allowed-external"]
        .as_object()
        .expect("[workspace.metadata.rulesmith.core-allowed-external] must be a table")
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Config {
        core: str_list(&rs["core"], "core"),
        non_core: str_list(&rs["non-core"], "non-core"),
        forbidden: str_list(&rs["forbidden-for-core"], "forbidden-for-core"),
        allowed_external: allowed,
    }
}

fn set<I: IntoIterator<Item = S>, S: Into<String>>(items: I) -> BTreeSet<String> {
    items.into_iter().map(Into::into).collect()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for entry in fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        if name == "target" || name == ".git" {
            continue;
        }
        let src = entry.path();
        let dst = to.join(&name);
        if src.is_dir() {
            copy_tree(&src, &dst);
        } else {
            fs::copy(&src, &dst).expect("copy");
        }
    }
}

/// A scratch copy of the workspace (manifests, lock file, toolchain file and
/// the crates) under the test temp directory.
fn scratch_workspace(tag: &str) -> PathBuf {
    let root = workspace_root();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("us002-acceptance")
        .join(tag);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir scratch");
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        fs::copy(root.join(f), dir.join(f)).expect("copy root file");
    }
    copy_tree(&root.join("crates"), &dir.join("crates"));
    // Workspace members outside crates/ (US-202).
    copy_tree(&root.join("reference"), &dir.join("reference"));
    dir
}

/// Replaces exactly one occurrence of `from` with `to` in `file`.
fn replace_once(file: &Path, from: &str, to: &str) {
    let s = read(file);
    assert_eq!(
        s.matches(from).count(),
        1,
        "test setup: expected `{from}` exactly once in {}",
        file.display()
    );
    write(file, &s.replacen(from, to, 1));
}

/// Adds `line` to the TOML table `table` of a crate manifest, creating the
/// table at the end when it does not exist.
fn add_to_table(manifest: &Path, table: &str, line: &str) {
    let s = read(manifest);
    let header = format!("[{table}]\n");
    let new = if s.lines().any(|l| l.trim() == format!("[{table}]")) {
        s.replacen(&header, &format!("{header}{line}\n"), 1)
    } else {
        format!("{s}\n{header}{line}\n")
    };
    write(manifest, &new);
}

/// Workspace copy in which one rule is broken at a time; `reset` restores
/// every file a mutation may touch.
struct Mutable {
    root: PathBuf,
    saved: Vec<(PathBuf, String)>,
    extra_dirs: Vec<PathBuf>,
}

impl Mutable {
    fn new(tag: &str) -> Self {
        let root = scratch_workspace(tag);
        let mut files = vec![root.join("Cargo.toml"), root.join("Cargo.lock")];
        for c in STORY_CORE {
            let dir = root.join("crates").join(c);
            files.push(dir.join("Cargo.toml"));
            files.push(dir.join("clippy.toml"));
            files.push(dir.join("src/lib.rs"));
        }
        let saved = files
            .into_iter()
            .map(|p| {
                let s = read(&p);
                (p, s)
            })
            .collect();
        let extra_dirs = vec![
            root.join("crates/rs-new"),
            root.join("tools"),
            root.with_file_name(format!(
                "{}-ext",
                root.file_name().and_then(|n| n.to_str()).unwrap_or("x")
            )),
        ];
        Mutable {
            root,
            saved,
            extra_dirs,
        }
    }

    fn reset(&self) {
        for (p, s) in &self.saved {
            write(p, s);
        }
        for d in &self.extra_dirs {
            let _ = fs::remove_dir_all(d);
        }
    }

    fn manifest(&self, krate: &str) -> PathBuf {
        self.root.join("crates").join(krate).join("Cargo.toml")
    }

    fn lib(&self, krate: &str) -> PathBuf {
        self.root.join("crates").join(krate).join("src/lib.rs")
    }

    fn root_manifest(&self) -> PathBuf {
        self.root.join("Cargo.toml")
    }

    /// A path crate outside the scratch workspace (an "external" crate).
    fn external_crate(&self, name: &str, deps: &str) -> String {
        let dir = self.extra_dirs[2].join(name);
        write(
            &dir.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{deps}\n"
            ),
        );
        write(&dir.join("src/lib.rs"), "");
        dir.display().to_string().replace('\\', "/")
    }

    fn allow_external(&self, line: &str) {
        let p = self.root_manifest();
        let s = read(&p);
        write(&p, &format!("{s}{line}\n"));
    }

    /// Runs one test target of rs-cli in the copy (the CI gate step that
    /// owns the rule). Returns `Ok` when the tests pass.
    fn run_tests(&self, test_target: &str) -> Result<String, String> {
        let out = run(cargo().current_dir(&self.root).args([
            "test",
            "--offline",
            "-p",
            "rs-cli",
            "--test",
            test_target,
        ]));
        let t = text(&out);
        if out.status.success() { Ok(t) } else { Err(t) }
    }
}

type Mutation<'a> = (&'a str, Box<dyn Fn(&Mutable) + 'a>);

/// Applies each mutation to a fresh state and collects the ones the gate
/// did not reject (or rejected only because the build broke).
fn undetected(ws: &Mutable, test_target: &str, mutations: &[Mutation<'_>]) -> Vec<String> {
    ws.reset();
    if let Err(t) = ws.run_tests(test_target) {
        panic!("baseline: `{test_target}` must pass on the unmodified copy\n{t}");
    }
    let mut missed = Vec::new();
    for (name, mutate) in mutations {
        ws.reset();
        mutate(ws);
        match ws.run_tests(test_target) {
            Ok(_) => missed.push(format!("{name}: `cargo test --test {test_target}` passed")),
            // Since US-104 rs-cli depends on rs-dsl, so the gate's test
            // binary builds rs-dsl too: a dependency of rs-dsl on rs-cli is
            // a cycle cargo rejects, and an inner attribute after the items
            // of rs-dsl's lib.rs does not compile. Both stop the gate before
            // any test runs, which is still a rejection.
            Err(t)
                if (name.starts_with("rs-dsl -> rs-cli")
                    && t.contains("cyclic package dependency"))
                    || (name.starts_with("rs-dsl: crate-level allow at the end")
                        && t.contains("an inner attribute is not permitted")) => {}
            Err(t) if !t.contains("test result: FAILED") => missed.push(format!(
                "{name}: the gate failed, but not in a test (build or setup error)\n{t}"
            )),
            Err(_) => {}
        }
    }
    ws.reset();
    missed
}

// ---------------------------------------------------------------------------
// 1. The contract and the real workspace.
// ---------------------------------------------------------------------------

// US-002 N-4: the config names the story's core crates and forbidden crates.
#[test]
fn config_names_core_crates_and_the_crates_they_must_not_reach() {
    let cfg = config(&metadata(&workspace_root(), true));
    assert_eq!(
        cfg.core, STORY_CORE,
        "core must be rs-dsl, rs-engine, rs-bots, bottom layer first"
    );
    let forbidden = set(cfg.forbidden.iter().cloned());
    for f in STORY_FORBIDDEN {
        assert!(
            forbidden.contains(f),
            "forbidden-for-core lacks `{f}`: {forbidden:?}"
        );
    }
    let non_core = set(cfg.non_core.iter().cloned());
    for f in &forbidden {
        assert!(
            non_core.contains(f),
            "forbidden `{f}` must be a non-core member"
        );
    }
    let core = set(cfg.core.iter().cloned());
    assert!(
        core.is_disjoint(&non_core),
        "a crate is both core and non-core: {:?}",
        core.intersection(&non_core).collect::<Vec<_>>()
    );
}

// US-002 US-001 N-4: workspace members come from `cargo metadata`, and each
// one is classified exactly once.
#[test]
fn every_workspace_member_from_cargo_metadata_is_classified_once() {
    let meta = metadata(&workspace_root(), true);
    let cfg = config(&meta);
    let member_ids = set(str_list(&meta["workspace_members"], "workspace_members"));
    let members: BTreeSet<String> = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter(|p| member_ids.contains(p["id"].as_str().unwrap_or_default()))
        .map(|p| p["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    let mut listed = cfg.core.clone();
    listed.extend(cfg.non_core.iter().cloned());
    let listed_set = set(listed.iter().cloned());
    assert_eq!(listed.len(), listed_set.len(), "duplicates in {listed:?}");
    assert_eq!(
        members, listed_set,
        "workspace members (cargo metadata) and core + non-core differ"
    );
}

// US-002 N-3: the allowlist of external crates is explicit, with reasons.
#[test]
fn allowlist_of_external_crates_is_explicit_and_every_entry_has_a_reason() {
    let root = workspace_root();
    let cfg = config(&metadata(&root, true));
    for (name, why) in &cfg.allowed_external {
        let why = why.as_str().map(str::trim).unwrap_or_default();
        assert!(
            !why.is_empty(),
            "core-allowed-external `{name}` needs a non-empty reason string"
        );
    }
    let manifest = read(&root.join("Cargo.toml"));
    assert!(
        manifest
            .lines()
            .any(|l| l.trim() == "[workspace.metadata.rulesmith.core-allowed-external]"),
        "the allowlist must be a visible table in the root Cargo.toml"
    );
}

/// Independent checker: every package a core crate reaches through normal or
/// build dependencies (any platform, any feature), plus every non-dev
/// dependency it declares even when Cargo ignores it.
fn boundary_violations(meta: &Value) -> Vec<String> {
    let cfg = config(meta);
    let packages = meta["packages"].as_array().expect("packages");
    let by_id: BTreeMap<&str, &Value> = packages
        .iter()
        .map(|p| (p["id"].as_str().unwrap_or_default(), p))
        .collect();
    let name_of = |id: &str| by_id[id]["name"].as_str().unwrap_or_default().to_owned();
    let members = set(str_list(&meta["workspace_members"], "workspace_members")
        .iter()
        .map(|id| name_of(id)));
    let nodes: BTreeMap<&str, &Value> = meta["resolve"]["nodes"]
        .as_array()
        .expect("resolve.nodes")
        .iter()
        .map(|n| (n["id"].as_str().unwrap_or_default(), n))
        .collect();
    let id_of = |name: &str| {
        str_list(&meta["workspace_members"], "workspace_members")
            .into_iter()
            .find(|id| name_of(id) == name)
            .unwrap_or_else(|| panic!("core crate `{name}` is not a workspace member"))
    };

    let mut problems = Vec::new();
    for (layer, core) in cfg.core.iter().enumerate() {
        let lower: BTreeSet<&String> = cfg.core.iter().take(layer).collect();
        let judge = |dep: &str, via: &str, problems: &mut Vec<String>| {
            if dep == core {
                return;
            }
            if cfg.forbidden.iter().any(|f| f == dep) {
                problems.push(format!("{core} -> {via}{dep}: forbidden (N-4)"));
            } else if members.contains(dep) {
                if !lower.contains(&dep.to_owned()) {
                    problems.push(format!(
                        "{core} -> {via}{dep}: not a lower core layer (N-4)"
                    ));
                }
            } else if !cfg.allowed_external.contains_key(dep) {
                problems.push(format!(
                    "{core} -> {via}{dep}: external crate not on the allowlist (N-3)"
                ));
            }
        };
        // Declared, non-dev dependencies (even ones Cargo drops from the
        // resolve, e.g. a dependency on a crate without a lib target).
        let pkg = by_id[id_of(core).as_str()];
        for d in pkg["dependencies"].as_array().into_iter().flatten() {
            if d["kind"].as_str() == Some("dev") {
                continue;
            }
            judge(d["name"].as_str().unwrap_or_default(), "", &mut problems);
        }
        // Transitive closure through the resolve graph.
        let start = id_of(core);
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([start.clone()]);
        while let Some(id) = queue.pop_front() {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(node) = nodes.get(id.as_str()) else {
                continue;
            };
            for dep in node["deps"].as_array().into_iter().flatten() {
                let kinds: Vec<&str> = dep["dep_kinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|k| k["kind"].as_str().unwrap_or("normal"))
                    .collect();
                if kinds.iter().all(|k| *k == "dev") {
                    continue;
                }
                let pkg = dep["pkg"].as_str().unwrap_or_default().to_owned();
                let via = if id == start {
                    String::new()
                } else {
                    format!("{} -> ", name_of(&id))
                };
                judge(&name_of(&pkg), &via, &mut problems);
                queue.push_back(pkg);
            }
        }
    }
    problems.sort();
    problems.dedup();
    problems
}

// US-002 N-3 N-4: the real workspace respects the boundaries (independent
// check, not the implementer's).
#[test]
fn real_workspace_core_reaches_only_lower_core_layers_and_allowlisted_crates() {
    let problems = boundary_violations(&metadata(&workspace_root(), false));
    assert!(
        problems.is_empty(),
        "core module boundaries are broken:\n  {}",
        problems.join("\n  ")
    );
}

/// Source of a crate root as Cargo sees it (`targets[].src_path`), with
/// comments and whitespace removed.
fn lib_root_without_comments(meta: &Value, krate: &str) -> (PathBuf, String) {
    let pkg = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|p| p["name"] == krate)
        .unwrap_or_else(|| panic!("no package {krate}"));
    let lib = pkg["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .find(|t| str_list(&t["kind"], "kind").iter().any(|k| k == "lib"))
        .unwrap_or_else(|| panic!("{krate} has no lib target"));
    let path = PathBuf::from(lib["src_path"].as_str().expect("src_path"));
    let code: String = read(&path)
        .lines()
        .map(|l| l.split("//").next().unwrap_or_default())
        .collect::<String>()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    (path, code)
}

// US-002 US-001 N-3 N-7 N-8: every core crate (from the config) carries the
// full set of lint attributes in the crate root Cargo really compiles.
#[test]
fn every_core_crate_root_has_the_full_set_of_lint_attributes() {
    let meta = metadata(&workspace_root(), true);
    let cfg = config(&meta);
    for krate in &cfg.core {
        let (path, code) = lib_root_without_comments(&meta, krate);
        let p = path.display();
        assert!(
            code.contains("#![forbid(unsafe_code)]"),
            "{p}: #![forbid(unsafe_code)]"
        );
        let deny = code
            .split("#![cfg_attr(not(test),deny(")
            .nth(1)
            .and_then(|s| s.split(")").next())
            .unwrap_or_else(|| panic!("{p}: no #![cfg_attr(not(test), deny(...))]"));
        for lint in [
            "clippy::unwrap_used",
            "clippy::expect_used",
            "clippy::panic",
            "clippy::indexing_slicing",
            "clippy::string_slice",
            "clippy::unreachable",
            "clippy::arithmetic_side_effects",
        ] {
            assert!(
                deny.split(',').any(|l| l == lint),
                "{p}: {lint} not denied ({deny})"
            );
        }
        let forbid = code
            .split("#![cfg_attr(not(test),forbid(")
            .nth(1)
            .and_then(|s| s.split(")").next())
            .unwrap_or_else(|| panic!("{p}: no #![cfg_attr(not(test), forbid(...))]"));
        for lint in [
            "clippy::disallowed_methods",
            "clippy::disallowed_types",
            "clippy::disallowed_macros",
        ] {
            assert!(
                forbid.split(',').any(|l| l == lint),
                "{p}: {lint} not forbidden ({forbid})"
            );
        }
        for weakening in ["allow(clippy::", "expect(clippy::", "warn(clippy::"] {
            assert!(
                !code.contains(&format!("#![{weakening}"))
                    && !code.contains(&format!("#![cfg_attr(not(test),{weakening}")),
                "{p}: a crate-level `{weakening}..` weakens the core lints"
            );
        }
    }
}

// US-002 N-3: the clippy.toml of each core crate is the same and names the
// key bans of every N-3 category.
#[test]
fn core_clippy_toml_is_identical_and_covers_every_n3_category() {
    let root = workspace_root();
    let cfg = config(&metadata(&root, true));
    let first = read(&root.join("crates").join(&cfg.core[0]).join("clippy.toml"));
    for krate in &cfg.core {
        let this = read(&root.join("crates").join(krate).join("clippy.toml"));
        assert_eq!(this, first, "{krate}/clippy.toml differs from the others");
    }
    for path in [
        "std::fs::read",
        "std::fs::write",
        "std::fs::File",
        "std::fs::OpenOptions",
        "std::net::TcpStream",
        "std::net::TcpListener",
        "std::net::UdpSocket",
        "std::thread::spawn",
        "std::thread::Builder",
        "std::thread::scope",
        "std::io::stdin",
        "std::io::stdout",
        "std::process::Command",
        "std::time::Instant",
        "std::time::SystemTime",
        "std::env::var",
    ] {
        assert!(
            first.contains(&format!("path = \"{path}\"")),
            "clippy.toml of the core does not ban {path}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. The CI gate turns red when a rule is broken.
// ---------------------------------------------------------------------------

fn dep_line(name: &str, krate_dir_name: &str) -> String {
    format!("{name} = {{ path = \"../{krate_dir_name}\" }}")
}

// US-002 N-4: criterion 1. The test fails when rs-dsl, rs-engine or rs-bots
// depend on rs-report, rs-translate or rs-sim, in any form Cargo accepts.
#[test]
fn ci_rejects_core_dependency_on_report_translate_or_sim_in_every_form() {
    let ws = Mutable::new("forbidden-deps");
    let mut muts: Vec<Mutation<'_>> = Vec::new();
    for core in STORY_CORE {
        for bad in ["rs-report", "rs-translate", "rs-sim"] {
            let name: &'static str = Box::leak(format!("{core} -> {bad}").into_boxed_str());
            muts.push((
                name,
                Box::new(move |ws: &Mutable| {
                    add_to_table(&ws.manifest(core), "dependencies", &dep_line(bad, bad));
                }),
            ));
        }
    }
    muts.push((
        "renamed: rs-dsl -> report = { package = \"rs-report\" }",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-dsl"),
                "dependencies",
                "report = { package = \"rs-report\", path = \"../rs-report\" }",
            );
        }),
    ));
    muts.push((
        "optional behind a non-default feature: rs-engine -> rs-sim",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-engine"),
                "dependencies",
                "rs-sim = { path = \"../rs-sim\", optional = true }",
            );
            add_to_table(
                &ws.manifest("rs-engine"),
                "features",
                "sim = [\"dep:rs-sim\"]",
            );
        }),
    ));
    muts.push((
        "only for wasm32: rs-dsl -> rs-report",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-dsl"),
                "target.'cfg(target_arch = \"wasm32\")'.dependencies",
                &dep_line("rs-report", "rs-report"),
            );
        }),
    ));
    muts.push((
        "only for windows: rs-bots -> rs-translate",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-bots"),
                "target.'cfg(windows)'.dependencies",
                &dep_line("rs-translate", "rs-translate"),
            );
        }),
    ));
    muts.push((
        "build-dependency: rs-bots -> rs-sim",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-bots"),
                "build-dependencies",
                &dep_line("rs-sim", "rs-sim"),
            );
        }),
    ));
    muts.push((
        "inherited from [workspace.dependencies]: rs-engine -> rs-report",
        Box::new(|ws: &Mutable| {
            replace_once(
                &ws.root_manifest(),
                "[workspace.dependencies]\n",
                "[workspace.dependencies]\nrs-report = { path = \"crates/rs-report\" }\n",
            );
            add_to_table(
                &ws.manifest("rs-engine"),
                "dependencies",
                "rs-report.workspace = true",
            );
        }),
    ));
    muts.push((
        "transitive, behind an allowlisted external crate: rs-dsl -> shim -> rs-sim",
        Box::new(|ws: &Mutable| {
            let sim = ws.root.join("crates/rs-sim").display().to_string();
            let sim = sim.replace('\\', "/");
            let shim = ws.external_crate("shim", &format!("rs-sim = {{ path = \"{sim}\" }}"));
            add_to_table(
                &ws.manifest("rs-dsl"),
                "dependencies",
                &format!("shim = {{ path = \"{shim}\" }}"),
            );
            ws.allow_external("shim = \"test shim\"");
        }),
    ));
    muts.push((
        "non-core but not in forbidden-for-core: rs-dsl -> rs-goals",
        Box::new(|ws: &Mutable| {
            add_to_table(
                &ws.manifest("rs-dsl"),
                "dependencies",
                &dep_line("rs-goals", "rs-goals"),
            );
        }),
    ));
    muts.push((
        "higher core layer: rs-dsl -> rs-bots (rs-bots no longer on rs-engine)",
        Box::new(|ws: &Mutable| {
            replace_once(&ws.manifest("rs-bots"), "rs-engine.workspace = true\n", "");
            add_to_table(
                &ws.manifest("rs-dsl"),
                "dependencies",
                &dep_line("rs-bots", "rs-bots"),
            );
        }),
    ));
    let missed = undetected(&ws, "module_boundaries", &muts);
    assert!(
        missed.is_empty(),
        "the CI gate accepted core dependencies that break N-4:\n  {}",
        missed.join("\n  ")
    );
}

// US-002 N-4: control for the independent checker used on the real
// workspace: it does see a declared dependency on the bin-only rs-cli and a
// forbidden crate behind a feature.
#[test]
fn independent_checker_flags_declared_cli_dependency_and_optional_sim() {
    let ws = Mutable::new("checker-control");
    add_to_table(
        &ws.manifest("rs-bots"),
        "dependencies",
        &dep_line("rs-cli", "rs-cli"),
    );
    add_to_table(
        &ws.manifest("rs-dsl"),
        "dependencies",
        "rs-sim = { path = \"../rs-sim\", optional = true }",
    );
    let problems = boundary_violations(&metadata(&ws.root, false));
    ws.reset();
    let joined = problems.join("\n");
    assert!(
        joined.contains("rs-bots -> rs-cli: forbidden"),
        "rs-cli missed:\n{joined}"
    );
    assert!(
        joined.contains("rs-dsl -> rs-sim: forbidden"),
        "rs-sim missed:\n{joined}"
    );
}

// US-002 N-4: criterion 1 for rs-cli. rs-cli is a bin-only crate, so Cargo
// drops a dependency on it from the resolve graph with only a warning;
// the manifest still says the core depends on the CLI.
#[test]
fn ci_rejects_core_dependency_on_rs_cli() {
    let ws = Mutable::new("cli-dep");
    let mut muts: Vec<Mutation<'_>> = Vec::new();
    for core in STORY_CORE {
        let name: &'static str = Box::leak(format!("{core} -> rs-cli").into_boxed_str());
        muts.push((
            name,
            Box::new(move |ws: &Mutable| {
                add_to_table(
                    &ws.manifest(core),
                    "dependencies",
                    &dep_line("rs-cli", "rs-cli"),
                );
            }),
        ));
    }
    let missed = undetected(&ws, "module_boundaries", &muts);
    assert!(
        missed.is_empty(),
        "the CI gate accepted a core crate that declares a dependency on rs-cli:\n  {}",
        missed.join("\n  ")
    );
}

// US-002 N-3: criterion 2. An external crate the core reaches must be on the
// allowlist, also when it is only used for wasm32, only on one OS, optional,
// or pulled in by a feature of an allowlisted crate.
#[test]
fn ci_rejects_external_core_dependency_missing_from_the_allowlist() {
    let ws = Mutable::new("external-deps");
    let muts: Vec<Mutation<'_>> = vec![
        (
            "normal: rs-dsl -> memchr",
            Box::new(|ws: &Mutable| {
                add_to_table(&ws.manifest("rs-dsl"), "dependencies", "memchr = \"2\"");
            }),
        ),
        (
            "only for wasm32: rs-engine -> memchr",
            Box::new(|ws: &Mutable| {
                add_to_table(
                    &ws.manifest("rs-engine"),
                    "target.'cfg(target_arch = \"wasm32\")'.dependencies",
                    "memchr = { version = \"2\", default-features = false }",
                );
            }),
        ),
        (
            "only for unix, optional: rs-bots -> memchr",
            Box::new(|ws: &Mutable| {
                add_to_table(
                    &ws.manifest("rs-bots"),
                    "target.'cfg(unix)'.dependencies",
                    "memchr = { version = \"2\", optional = true }",
                );
            }),
        ),
        (
            "build-dependency: rs-dsl -> itoa",
            Box::new(|ws: &Mutable| {
                add_to_table(&ws.manifest("rs-dsl"), "build-dependencies", "itoa = \"1\"");
            }),
        ),
        (
            "allowlisted crate, its non-default feature pulls more: rs-dsl -> serde/derive",
            Box::new(|ws: &Mutable| {
                // rs-dsl uses serde with derive since US-102: take the derive
                // and what it pulls off the allowlist, and ask for it only
                // through an optional feature of rs-dsl.
                replace_once(
                    &ws.manifest("rs-dsl"),
                    "serde.workspace = true\n",
                    "serde = { version = \"1\", default-features = false }\n",
                );
                add_to_table(
                    &ws.manifest("rs-dsl"),
                    "features",
                    "derive = [\"serde/derive\"]",
                );
                let root = ws.root_manifest();
                let kept: Vec<String> = read(&root)
                    .lines()
                    .filter(|l| {
                        ![
                            "serde_derive",
                            "proc-macro2",
                            "quote",
                            "syn",
                            "unicode-ident",
                        ]
                        .iter()
                        .any(|c| l.starts_with(&format!("{c} = ")))
                    })
                    .map(str::to_owned)
                    .collect();
                write(&root, &(kept.join("\n") + "\n"));
            }),
        ),
        (
            "allowlist entry with an empty reason",
            Box::new(|ws: &Mutable| {
                add_to_table(&ws.manifest("rs-dsl"), "dependencies", "memchr = \"2\"");
                ws.allow_external("memchr = \"\"");
            }),
        ),
    ];
    let missed = undetected(&ws, "module_boundaries", &muts);
    assert!(
        missed.is_empty(),
        "the CI gate accepted external core dependencies without a reviewed allowlist entry:\n  {}",
        missed.join("\n  ")
    );

    // Positive controls: an allowlisted external crate and a dev-dependency
    // on a forbidden crate are fine.
    ws.reset();
    add_to_table(&ws.manifest("rs-dsl"), "dependencies", "memchr = \"2\"");
    ws.allow_external("memchr = \"fast byte search for the lexer\"");
    add_to_table(
        &ws.manifest("rs-engine"),
        "dev-dependencies",
        &dep_line("rs-report", "rs-report"),
    );
    let result = ws.run_tests("module_boundaries");
    ws.reset();
    if let Err(t) = result {
        panic!("an allowlisted crate and a dev-dependency must be accepted\n{t}");
    }
}

// US-002 US-001 N-4: the boundary config must stay consistent with the
// workspace members reported by `cargo metadata`.
#[test]
fn ci_rejects_boundary_config_out_of_sync_with_workspace_members() {
    let ws = Mutable::new("config");
    let core_line = "core = [\"rs-dsl\", \"rs-engine\", \"rs-bots\"]";
    let muts: Vec<Mutation<'_>> = vec![
        (
            "new member crates/rs-new in no list",
            Box::new(|ws: &Mutable| {
                let dir = ws.root.join("crates/rs-new");
                write(
                    &dir.join("Cargo.toml"),
                    "[package]\nname = \"rs-new\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                );
                write(&dir.join("src/lib.rs"), "");
            }),
        ),
        (
            "new member outside crates/ (tools/x) in no list",
            Box::new(|ws: &Mutable| {
                let dir = ws.root.join("tools/x");
                write(
                    &dir.join("Cargo.toml"),
                    "[package]\nname = \"tool-x\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                );
                write(&dir.join("src/lib.rs"), "");
                replace_once(
                    &ws.root_manifest(),
                    "members = [\"crates/*\"",
                    "members = [\"crates/*\", \"tools/x\"",
                );
            }),
        ),
        (
            "listed crate rs-goals is no longer a member (exclude)",
            Box::new(|ws: &Mutable| {
                replace_once(
                    &ws.root_manifest(),
                    "resolver = \"3\"",
                    "resolver = \"3\"\nexclude = [\"crates/rs-goals\"]",
                );
            }),
        ),
        (
            "rs-goals both core and non-core",
            Box::new(move |ws: &Mutable| {
                replace_once(
                    &ws.root_manifest(),
                    core_line,
                    "core = [\"rs-dsl\", \"rs-engine\", \"rs-bots\", \"rs-goals\"]",
                );
            }),
        ),
        (
            "rs-sim removed from forbidden-for-core",
            Box::new(|ws: &Mutable| {
                replace_once(&ws.root_manifest(), ", \"rs-sim\"]", "]");
            }),
        ),
        (
            "core layers in the wrong order",
            Box::new(move |ws: &Mutable| {
                replace_once(
                    &ws.root_manifest(),
                    core_line,
                    "core = [\"rs-bots\", \"rs-engine\", \"rs-dsl\"]",
                );
            }),
        ),
    ];
    let missed = undetected(&ws, "module_boundaries", &muts);
    assert!(
        missed.is_empty(),
        "the CI gate accepted an inconsistent boundary config:\n  {}",
        missed.join("\n  ")
    );
}

// US-002 US-001 N-3 N-7 N-8: weakening the lint attributes or the clippy.toml
// of any core crate turns CI red.
#[test]
fn ci_rejects_weakened_core_lints() {
    let ws = Mutable::new("lints");
    let mut muts: Vec<Mutation<'_>> = Vec::new();
    for core in STORY_CORE {
        let n: &'static str =
            Box::leak(format!("{core}: no clippy::string_slice").into_boxed_str());
        muts.push((
            n,
            Box::new(move |ws: &Mutable| {
                replace_once(&ws.lib(core), "        clippy::string_slice,\n", "");
            }),
        ));
        let n: &'static str = Box::leak(format!("{core}: N-3 bans only deny").into_boxed_str());
        muts.push((
            n,
            Box::new(move |ws: &Mutable| {
                replace_once(
                    &ws.lib(core),
                    "    forbid(\n        clippy::disallowed_methods",
                    "    deny(\n        clippy::disallowed_methods",
                );
            }),
        ));
        let n: &'static str =
            Box::leak(format!("{core}: crate-level allow at the end").into_boxed_str());
        muts.push((
            n,
            Box::new(move |ws: &Mutable| {
                let lib = ws.lib(core);
                let s = read(&lib);
                write(
                    &lib,
                    &format!("{s}#![allow(clippy::string_slice, clippy::indexing_slicing)]\n"),
                );
            }),
        ));
        let n: &'static str =
            Box::leak(format!("{core}: one ban missing in clippy.toml").into_boxed_str());
        muts.push((
            n,
            Box::new(move |ws: &Mutable| {
                let p = ws.root.join("crates").join(core).join("clippy.toml");
                let s = read(&p);
                let kept: Vec<&str> = s
                    .lines()
                    .filter(|l| !l.contains("\"std::thread::spawn\""))
                    .collect();
                write(&p, &(kept.join("\n") + "\n"));
            }),
        ));
    }
    muts.push((
        "rs-dsl: lints switched off by cfg_attr(any(), ..)",
        Box::new(|ws: &Mutable| {
            let lib = ws.lib("rs-dsl");
            write(&lib, &read(&lib).replace("not(test)", "any()"));
        }),
    ));
    muts.push((
        "rs-engine: no #![forbid(unsafe_code)]",
        Box::new(|ws: &Mutable| {
            replace_once(&ws.lib("rs-engine"), "#![forbid(unsafe_code)]\n", "");
        }),
    ));
    muts.push((
        "the same ban removed from all three clippy.toml",
        Box::new(|ws: &Mutable| {
            for core in STORY_CORE {
                let p = ws.root.join("crates").join(core).join("clippy.toml");
                let s = read(&p);
                let kept: Vec<&str> = s
                    .lines()
                    .filter(|l| !l.contains("\"std::fs::read_to_string\""))
                    .collect();
                write(&p, &(kept.join("\n") + "\n"));
            }
        }),
    ));
    muts.push((
        "rs-goals promoted to core without lint attributes or clippy.toml",
        Box::new(|ws: &Mutable| {
            replace_once(
                &ws.root_manifest(),
                "core = [\"rs-dsl\", \"rs-engine\", \"rs-bots\"]",
                "core = [\"rs-dsl\", \"rs-engine\", \"rs-bots\", \"rs-goals\"]",
            );
            replace_once(
                &ws.root_manifest(),
                "\"rs-goals\", \"rs-report\"",
                "\"rs-report\"",
            );
        }),
    ));
    let missed = undetected(&ws, "core_lints", &muts);
    assert!(
        missed.is_empty(),
        "the CI gate accepted weakened core lints:\n  {}",
        missed.join("\n  ")
    );
}

// ---------------------------------------------------------------------------
// 3. The clippy gate rejects every way to files, network and threads.
// ---------------------------------------------------------------------------

/// The lints a probe may trip.
const BAN_LINTS: [&str; 5] = [
    "clippy::disallowed_methods",
    "clippy::disallowed_types",
    "clippy::disallowed_macros",
    "clippy::string_slice",
    "clippy::indexing_slicing",
];

/// Copies the core, adds `dsl_items` to rs-dsl and one probe per line to a
/// new module of rs-engine, runs the clippy step of the gate and returns,
/// for each probe, the ban lints reported on its line.
fn clippy_probes(
    tag: &str,
    dsl_items: &str,
    probes: &[(&str, &str)],
) -> Vec<(String, Vec<String>)> {
    let ws = scratch_workspace(tag);
    let dsl = ws.join("crates/rs-dsl/src/lib.rs");
    write(&dsl, &format!("{}\n{dsl_items}\n", read(&dsl)));
    let engine = ws.join("crates/rs-engine/src/lib.rs");
    write(&engine, &format!("{}\nmod us002_probes;\n", read(&engine)));

    let mut src = String::from(
        "// US-002 probes injected by the acceptance test.\n\
         #![allow(dead_code, unused_imports, unused_must_use, deprecated)]\n",
    );
    let first_line = 3;
    for (name, code) in probes {
        assert!(!code.contains('\n'), "probe {name} must be one line");
        src.push_str(code);
        src.push('\n');
    }
    write(&ws.join("crates/rs-engine/src/us002_probes.rs"), &src);

    let out = run(cargo().current_dir(&ws).args([
        "clippy",
        "--offline",
        "-p",
        "rs-engine",
        "--message-format=json",
        "--",
        "-D",
        "warnings",
    ]));
    let mut by_line: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let mut hard_errors = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if msg["reason"] != "compiler-message" {
            continue;
        }
        let m = &msg["message"];
        let code = m["code"]["code"].as_str().unwrap_or_default().to_owned();
        if code.starts_with('E')
            || (m["level"] == "error"
                && code.is_empty()
                && m["spans"].as_array().is_some_and(|s| !s.is_empty()))
        {
            hard_errors.push(m["rendered"].as_str().unwrap_or_default().to_owned());
        }
        if !BAN_LINTS.contains(&code.as_str()) {
            continue;
        }
        // The probe line is the primary span or somewhere up the macro
        // expansion chain.
        let mut stack: Vec<&Value> = m["spans"].as_array().into_iter().flatten().collect();
        while let Some(span) = stack.pop() {
            let in_probes = span["file_name"]
                .as_str()
                .is_some_and(|f| f.ends_with("us002_probes.rs"));
            if let (true, Some(l)) = (in_probes, span["line_start"].as_u64()) {
                by_line.entry(l).or_default().push(code.clone());
            }
            if span["expansion"]["span"].is_object() {
                stack.push(&span["expansion"]["span"]);
            }
        }
    }
    assert!(
        hard_errors.is_empty(),
        "test setup: the probes do not compile\n{}\n{}",
        hard_errors.join("\n"),
        text(&out)
    );
    probes
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            let line = first_line + i as u64;
            (
                (*name).to_owned(),
                by_line.remove(&line).unwrap_or_default(),
            )
        })
        .collect()
}

fn unflagged(results: &[(String, Vec<String>)]) -> Vec<String> {
    results
        .iter()
        .filter(|(_, lints)| lints.is_empty())
        .map(|(n, _)| n.clone())
        .collect()
}

const DSL_HELPERS: &str = r#"
// US-002 probe helpers: a re-export and macros another core crate could use.
pub use std::fs::read as load_bytes;
#[macro_export]
macro_rules! us002_read {
    ($p:expr) => {
        ::std::fs::read($p)
    };
}
#[macro_export]
macro_rules! us002_say {
    ($p:expr) => {
        ::std::println!("{}", $p)
    };
}
"#;

// US-002 N-3: banned std paths are caught however they are spelled: alias,
// full path, glob import, renamed `extern crate`, function pointer, a macro
// of the same crate, a macro or re-export of another core crate.
#[test]
fn clippy_gate_rejects_banned_std_through_aliases_macros_and_reexports() {
    let probes: &[(&str, &str)] = &[
        (
            "direct std::fs::read",
            r#"pub fn p_direct() { let _ = std::fs::read("x"); }"#,
        ),
        (
            "use std::fs as f",
            r#"pub fn p_alias() { use std::fs as f; let _ = f::read_to_string("x"); }"#,
        ),
        (
            "leading ::std path",
            r#"pub fn p_full() { let _ = ::std::fs::write("x", b""); }"#,
        ),
        (
            "glob import std::fs::*",
            r#"pub fn p_glob() { use std::fs::*; let _ = read("x"); }"#,
        ),
        (
            "renamed use read as load",
            r#"pub fn p_rename() { use std::fs::read as harmless; let _ = harmless("x"); }"#,
        ),
        (
            "extern crate std as s",
            r#"pub fn p_extern() { extern crate std as s; let _ = s::fs::read("x"); }"#,
        ),
        (
            "function pointer",
            r#"pub fn p_fnptr() { let g = std::fs::read::<&str>; let _ = g("x"); }"#,
        ),
        (
            "passed to Iterator::map",
            r#"pub fn p_map() { let _: Vec<_> = ["x"].iter().map(std::fs::read).collect(); }"#,
        ),
        (
            "File::open",
            r#"pub fn p_file() { let _ = std::fs::File::open("x"); }"#,
        ),
        (
            "<File>::create (qualified)",
            r#"pub fn p_ufcs() { let _ = <std::fs::File>::create("x"); }"#,
        ),
        (
            "OpenOptions",
            r#"pub fn p_oo() { let _ = std::fs::OpenOptions::new().read(true).open("x"); }"#,
        ),
        (
            "Path::exists",
            r#"pub fn p_path() { let _ = std::path::Path::new("x").exists(); }"#,
        ),
        (
            "local macro_rules!",
            r#"macro_rules! us002_local { () => { std::fs::read("x") } } pub fn p_local_macro() { let _ = us002_local!(); }"#,
        ),
        (
            "macro exported by rs-dsl",
            r#"pub fn p_core_macro() { let _ = rs_dsl::us002_read!("x"); }"#,
        ),
        (
            "re-export from rs-dsl",
            r#"pub fn p_reexport() { let _ = rs_dsl::load_bytes("x"); }"#,
        ),
        (
            "println! via rs-dsl macro",
            r#"pub fn p_core_print() { rs_dsl::us002_say!(1); }"#,
        ),
        ("println!", r#"pub fn p_println() { println!("x"); }"#),
        (
            "std::io::stdin",
            r#"pub fn p_stdin() { let _ = std::io::read_to_string(std::io::stdin()); }"#,
        ),
        (
            "stdin().lines()",
            r#"pub fn p_stdin_lines() { let _ = std::io::stdin().lines(); }"#,
        ),
        (
            "stdout().write_all",
            r#"pub fn p_stdout() { use std::io::Write; let _ = std::io::stdout().write_all(b"x"); }"#,
        ),
        (
            "TcpStream::connect",
            r#"pub fn p_tcp() { let _ = std::net::TcpStream::connect("127.0.0.1:1"); }"#,
        ),
        (
            "UdpSocket::bind",
            r#"pub fn p_udp() { let _ = std::net::UdpSocket::bind("0.0.0.0:0"); }"#,
        ),
        (
            "to_socket_addrs (DNS)",
            r#"pub fn p_dns() { use std::net::ToSocketAddrs; let _ = "example.com:80".to_socket_addrs(); }"#,
        ),
        (
            "thread::spawn",
            r#"pub fn p_spawn() { let _ = std::thread::spawn(|| ()); }"#,
        ),
        (
            "thread::Builder",
            r#"pub fn p_builder() { let _ = std::thread::Builder::new().spawn(|| ()); }"#,
        ),
        (
            "thread::scope",
            r#"pub fn p_scope() { std::thread::scope(|_| ()); }"#,
        ),
        (
            "thread_local!",
            r#"thread_local! { static US002_T: u8 = const { 0 }; }"#,
        ),
        (
            "Instant::now",
            r#"pub fn p_instant() { let _ = std::time::Instant::now(); }"#,
        ),
        (
            "UNIX_EPOCH.elapsed()",
            r#"pub fn p_epoch() { let _ = std::time::UNIX_EPOCH.elapsed(); }"#,
        ),
        (
            "env::var",
            r#"pub fn p_env() { let _ = std::env::var("X"); }"#,
        ),
        (
            "process::Command",
            r#"pub fn p_cmd() { let _ = std::process::Command::new("ls"); }"#,
        ),
        (
            "process::exit",
            r#"pub fn p_exit() { std::process::exit(1); }"#,
        ),
        (
            "string slice &s[1..] (US-001 follow-up)",
            r#"pub fn p_str_slice(s: &str) -> &str { &s[1..] }"#,
        ),
        (
            "slice index v[0]",
            r#"pub fn p_index(v: &[u8]) -> u8 { v[0] }"#,
        ),
    ];
    let results = clippy_probes("probes-spelling", DSL_HELPERS, probes);
    let missed = unflagged(&results);
    assert!(
        missed.is_empty(),
        "the clippy gate of the core let these through:\n  {}",
        missed.join("\n  ")
    );

    // Control: pure code is not flagged.
    let clean = clippy_probes(
        "probes-clean",
        "",
        &[(
            "pure code",
            "pub fn p_pure(v: &[u8]) -> Option<u8> { v.first().copied() }",
        )],
    );
    assert!(
        clean[0].1.is_empty(),
        "pure code was flagged: {:?}",
        clean[0].1
    );
}

// US-002 N-3: deprecated std functions still touch files and threads. They
// exist on every platform, compile for wasm32-unknown-unknown and pass
// `clippy -D warnings` with a local `#[allow(deprecated)]`.
#[test]
fn clippy_gate_rejects_deprecated_std_file_and_thread_functions() {
    let probes: &[(&str, &str)] = &[
        (
            "std::fs::soft_link (creates a symlink)",
            r#"#[allow(deprecated)] pub fn p_soft_link() { let _ = std::fs::soft_link("a", "b"); }"#,
        ),
        (
            "std::thread::sleep_ms",
            r#"#[allow(deprecated)] pub fn p_sleep_ms() { std::thread::sleep_ms(1); }"#,
        ),
        (
            "std::thread::park_timeout_ms",
            r#"#[allow(deprecated)] pub fn p_park_ms() { std::thread::park_timeout_ms(1); }"#,
        ),
    ];
    let results = clippy_probes("probes-deprecated", "", probes);
    let missed = unflagged(&results);
    assert!(
        missed.is_empty(),
        "the clippy gate of the core let these N-3 calls through:\n  {}",
        missed.join("\n  ")
    );
}

// US-002 N-3: platform-specific std modules reach files and sockets too.
// Behind `#[cfg(unix)]` they are invisible to the wasm32 build, so clippy on
// Linux and macOS (the CI matrix) is the only gate that can see them.
#[cfg(unix)]
#[test]
fn clippy_gate_rejects_unix_specific_files_and_sockets() {
    let probes: &[(&str, &str)] = &[
        (
            "std::os::unix::fs::symlink",
            r#"#[cfg(unix)] pub fn p_symlink() { let _ = std::os::unix::fs::symlink("a", "b"); }"#,
        ),
        (
            "std::os::unix::fs::chown",
            r#"#[cfg(unix)] pub fn p_chown() { let _ = std::os::unix::fs::chown("a", None, None); }"#,
        ),
        (
            "std::os::unix::fs::lchown",
            r#"#[cfg(unix)] pub fn p_lchown() { let _ = std::os::unix::fs::lchown("a", None, None); }"#,
        ),
        (
            "std::os::unix::fs::chroot",
            r#"#[cfg(unix)] pub fn p_chroot() { let _ = std::os::unix::fs::chroot("/"); }"#,
        ),
        (
            "std::os::unix::net::UnixStream",
            r#"#[cfg(unix)] pub fn p_unix_stream() { let _ = std::os::unix::net::UnixStream::connect("s"); }"#,
        ),
        (
            "std::os::unix::net::UnixListener",
            r#"#[cfg(unix)] pub fn p_unix_listener() { let _ = std::os::unix::net::UnixListener::bind("s"); }"#,
        ),
        (
            "std::os::unix::net::UnixDatagram",
            r#"#[cfg(unix)] pub fn p_unix_dgram() { let _ = std::os::unix::net::UnixDatagram::unbound(); }"#,
        ),
        (
            "std::os::unix::process::parent_id",
            r#"#[cfg(unix)] pub fn p_ppid() { let _ = std::os::unix::process::parent_id(); }"#,
        ),
    ];
    let results = clippy_probes("probes-unix", "", probes);
    let missed = unflagged(&results);
    assert!(
        missed.is_empty(),
        "the clippy gate of the core let these N-3 calls through:\n  {}",
        missed.join("\n  ")
    );
}
