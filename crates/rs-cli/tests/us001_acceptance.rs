//! US-001 acceptance tests (black box): workspace with module boundaries.
//!
//! These tests look at the repository from the outside: they read the
//! manifests, ask Cargo about the dependency graph and build throw-away
//! copies of the core crates with deliberately broken code to prove that
//! the lint configuration really rejects it.
//!
//! US-001 N-3 N-4 N-7

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CORE: [&str; 3] = ["rs-dsl", "rs-engine", "rs-bots"];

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

fn workspace_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("rs-cli lives in <root>/crates/rs-cli");
    assert!(
        root.join("Cargo.toml").is_file(),
        "no Cargo.toml in {}",
        root.display()
    );
    root.to_path_buf()
}

fn cargo() -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    // The nested cargo must not inherit settings meant for the outer build.
    cmd.env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET");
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

/// Returns a manifest with comments removed, so that commented-out
/// settings do not satisfy the checks.
fn manifest_without_comments(path: &Path) -> String {
    read(path)
        .lines()
        .map(|l| match l.find('#') {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Lines of a TOML table `[name]` (until the next table header).
fn toml_table(manifest: &str, name: &str) -> Vec<String> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut lines = Vec::new();
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == header;
            continue;
        }
        if inside && !t.is_empty() {
            lines.push(t.replace(' ', ""));
        }
    }
    lines
}

/// Package names in `cargo tree` output with `--prefix depth`, at the given depth.
fn tree_names_at_depth(out: &str, depth: char) -> BTreeSet<String> {
    out.lines()
        .filter_map(|l| l.strip_prefix(depth))
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

fn cargo_tree(package: &str, extra: &[&str]) -> String {
    cargo_tree_edges(package, "normal,build,dev", extra)
}

fn cargo_tree_edges(package: &str, edges: &str, extra: &[&str]) -> String {
    let root = workspace_root();
    let out = run(cargo()
        .current_dir(&root)
        .args(["tree", "--offline", "-p", package, "--prefix", "depth"])
        .args(["-e", edges])
        .args(extra));
    assert!(out.status.success(), "cargo tree failed\n{}", text(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// External crates the core may reach (US-002):
/// `[workspace.metadata.rulesmith.core-allowed-external]`.
fn core_allowed_external() -> BTreeSet<String> {
    let manifest = manifest_without_comments(&workspace_root().join("Cargo.toml"));
    toml_table(
        &manifest,
        "workspace.metadata.rulesmith.core-allowed-external",
    )
    .iter()
    .filter_map(|l| {
        l.split_once('=')
            .map(|(k, _)| k.trim_matches('"').to_owned())
    })
    .collect()
}

// ---------------------------------------------------------------------------
// Criterion 1: the workspace contains the nine crates from the PRD.
// ---------------------------------------------------------------------------

// US-001 N-4
#[test]
fn workspace_has_all_nine_crates_from_prd_under_crates_dir() {
    let root = workspace_root();
    let out = run(cargo()
        .current_dir(&root)
        .args(["tree", "--offline", "--workspace", "--depth", "0"])
        .args(["--prefix", "none", "-e", "normal"]));
    assert!(out.status.success(), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);

    let mut members = BTreeSet::new();
    for line in stdout.lines().filter(|l| !l.trim().is_empty()) {
        let name = line.split_whitespace().next().unwrap_or_default();
        // US-202: reference implementations live in reference/<game>/.
        if line.contains(&format!("({}", root.join("reference").display())) {
            continue;
        }
        members.insert(name.to_owned());
        let expected_dir = root.join("crates").join(name);
        assert!(
            line.contains(&format!("({})", expected_dir.display())),
            "member `{name}` is not at crates/{name}: {line}"
        );
    }
    for name in ALL_CRATES {
        assert!(
            members.contains(name),
            "workspace is missing `{name}`; members: {members:?}"
        );
    }
}

// US-001 N-7
#[test]
fn every_crate_inherits_workspace_lints() {
    let root = workspace_root();
    for name in ALL_CRATES {
        let manifest =
            manifest_without_comments(&root.join("crates").join(name).join("Cargo.toml"));
        let lints = toml_table(&manifest, "lints");
        assert!(
            lints.iter().any(|l| l == "workspace=true"),
            "crates/{name}/Cargo.toml must have `[lints] workspace = true`, got {lints:?}"
        );
    }
}

// US-001 N-7
#[test]
fn workspace_lints_deny_unsafe_everywhere() {
    let manifest = manifest_without_comments(&workspace_root().join("Cargo.toml"));
    let rust = toml_table(&manifest, "workspace.lints.rust");
    assert!(
        rust.iter()
            .any(|l| l == "unsafe_code=\"deny\"" || l == "unsafe_code=\"forbid\""),
        "[workspace.lints.rust] must deny or forbid unsafe_code, got {rust:?}"
    );
}

// ---------------------------------------------------------------------------
// Criterion 2: games/, reference/, docs/ exist (and survive a fresh clone).
// ---------------------------------------------------------------------------

fn contains_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .expect("readable dir")
        .filter_map(Result::ok)
        .any(|e| {
            let p = e.path();
            p.is_file() || (p.is_dir() && contains_file(&p))
        })
}

// US-001
#[test]
fn top_level_directories_from_prd_exist_and_are_not_empty() {
    let root = workspace_root();
    for dir in ["games", "reference", "docs", "crates"] {
        let path = root.join(dir);
        assert!(path.is_dir(), "{dir}/ is missing");
        // Git does not keep empty directories, so an empty one would vanish
        // in a fresh clone.
        let has_file = contains_file(&path);
        assert!(
            has_file,
            "{dir}/ has no tracked file, it would not exist in a clone"
        );
    }
    assert!(
        root.join("PRD.md").is_file(),
        "PRD.md is missing at the root"
    );
}

// ---------------------------------------------------------------------------
// Module boundaries at the level of US-001: rs-engine -> rs-dsl,
// rs-bots -> rs-engine, nothing else.
// ---------------------------------------------------------------------------

fn direct_deps(package: &str) -> BTreeSet<String> {
    tree_names_at_depth(&cargo_tree(package, &["--depth", "1"]), '1')
}

/// Workspace crates among `names`.
fn workspace_crates(names: BTreeSet<String>) -> BTreeSet<String> {
    names
        .into_iter()
        .filter(|n| ALL_CRATES.contains(&n.as_str()))
        .collect()
}

/// Crates that `package` reaches through normal and build dependencies:
/// what ends up in the browser build. Dev-dependencies of the core are not
/// restricted (US-002, CLAUDE.md).
fn shipped_deps(package: &str) -> BTreeSet<String> {
    cargo_tree_edges(package, "normal,build", &[])
        .lines()
        .filter_map(|l| {
            let l = l.trim_start_matches(|c: char| c.is_ascii_digit());
            l.split_whitespace().next().map(str::to_owned)
        })
        .filter(|n| !n.is_empty() && !n.starts_with('[') && n != package)
        .collect()
}

fn all_deps(package: &str) -> BTreeSet<String> {
    let out = cargo_tree(package, &[]);
    out.lines()
        .filter_map(|l| {
            let l = l.trim_start_matches(|c: char| c.is_ascii_digit());
            l.split_whitespace().next().map(str::to_owned)
        })
        .filter(|n| !n.is_empty() && !n.starts_with('[') && n != package)
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

// US-001 N-4: rs-dsl depends on no workspace crate. Since US-002 (and the
// serde derive of US-102) a core crate may use the external crates of
// `core-allowed-external`; that part is checked below.
#[test]
fn rs_dsl_depends_on_no_workspace_crate() {
    assert_eq!(workspace_crates(direct_deps("rs-dsl")), set(&[]));
    assert_eq!(workspace_crates(all_deps("rs-dsl")), set(&[]));
}

// US-001 N-4
#[test]
fn rs_engine_depends_only_on_rs_dsl() {
    assert_eq!(workspace_crates(direct_deps("rs-engine")), set(&["rs-dsl"]));
    assert_eq!(workspace_crates(all_deps("rs-engine")), set(&["rs-dsl"]));
}

// US-001 N-4
#[test]
fn rs_bots_depends_only_on_rs_engine() {
    assert_eq!(
        workspace_crates(direct_deps("rs-bots")),
        set(&["rs-engine"])
    );
    assert_eq!(
        workspace_crates(all_deps("rs-bots")),
        set(&["rs-dsl", "rs-engine"])
    );
}

// US-001 N-4: nothing the core ships may reach outside the core, except the
// reviewed external crates of `core-allowed-external` (US-002).
#[test]
fn core_dependency_closure_stays_inside_core() {
    let mut allowed = set(&CORE);
    allowed.extend(core_allowed_external());
    for name in CORE {
        let outside: Vec<_> = shipped_deps(name).difference(&allowed).cloned().collect();
        assert!(
            outside.is_empty(),
            "{name} reaches outside the core: {outside:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// The binary is called `rulesmith`.
// ---------------------------------------------------------------------------

// US-001
#[test]
fn binary_is_named_rulesmith_and_runs() {
    // Compile-time: Cargo only sets this for a bin target named `rulesmith`.
    let exe = Path::new(env!("CARGO_BIN_EXE_rulesmith"));
    assert!(exe.is_file(), "{} does not exist", exe.display());
    assert_eq!(exe.file_stem().and_then(|s| s.to_str()), Some("rulesmith"));
    let out = Command::new(exe).output().expect("rulesmith starts");
    // US-004 will define real behaviour; here it only has to start and exit.
    assert!(
        out.status.code().is_some(),
        "rulesmith was killed by a signal"
    );
}

// US-001: exactly one binary in the whole workspace, so no stray `rs-cli`.
#[test]
fn workspace_has_exactly_one_binary_target() {
    let root = workspace_root();
    let out = run(cargo().current_dir(&root).args([
        "metadata",
        "--offline",
        "--no-deps",
        "--format-version",
        "1",
    ]));
    assert!(out.status.success(), "{}", text(&out));
    let json = String::from_utf8_lossy(&out.stdout);
    let bins = json.matches("\"kind\":[\"bin\"]").count();
    assert_eq!(
        bins, 1,
        "expected exactly one bin target (rulesmith), found {bins}"
    );
    assert!(json.contains("\"name\":\"rulesmith\""));
}

// ---------------------------------------------------------------------------
// Toolchain and portability.
// ---------------------------------------------------------------------------

// US-001 N-3 N-7
#[test]
fn rust_toolchain_file_provides_wasm_target_clippy_and_rustfmt() {
    let path = workspace_root().join("rust-toolchain.toml");
    assert!(path.is_file(), "rust-toolchain.toml is missing");
    let toml = manifest_without_comments(&path);
    let table = toml_table(&toml, "toolchain");
    let joined = table.join("\n");
    assert!(
        table.iter().any(|l| l.starts_with("channel=")),
        "no channel in [toolchain]: {table:?}"
    );
    for needle in ["\"wasm32-unknown-unknown\"", "\"clippy\"", "\"rustfmt\""] {
        assert!(
            joined.contains(needle),
            "[toolchain] lacks {needle}: {table:?}"
        );
    }
}

// US-001 N-3
#[test]
fn core_crates_build_for_wasm32_unknown_unknown() {
    let root = workspace_root();
    let target_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("us001-wasm");
    let out = run(cargo()
        .current_dir(&root)
        .args(["build", "--offline", "--target", "wasm32-unknown-unknown"])
        .args(["-p", "rs-dsl", "-p", "rs-engine", "-p", "rs-bots"])
        .env("CARGO_TARGET_DIR", &target_dir));
    assert!(out.status.success(), "wasm build failed\n{}", text(&out));
    for lib in ["librs_dsl.rlib", "librs_engine.rlib", "librs_bots.rlib"] {
        let p = target_dir.join("wasm32-unknown-unknown/debug").join(lib);
        assert!(p.is_file(), "{} was not produced", p.display());
    }
}

// ---------------------------------------------------------------------------
// Criterion 3 and the no-panic lints: prove they bite, by compiling a
// scratch copy of the core with deliberately bad code injected.
// ---------------------------------------------------------------------------

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("mkdir");
    for entry in fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            fs::copy(&src, &dst).expect("copy");
        }
    }
}

/// Copies the root manifest, the toolchain file and the three core crates
/// (without their `target` and `tests` directories, so only the library is
/// built, with the files it includes) into a fresh directory and appends
/// `injected` to `crate_name`'s lib.rs.
fn scratch_core(tag: &str, crate_name: &str, injected: &str) -> PathBuf {
    let root = workspace_root();
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("us001")
        .join(format!("{tag}-{crate_name}"));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(scratch.join("crates")).expect("mkdir");
    // Cargo.lock too, so the offline build uses the locked versions.
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        fs::copy(root.join(f), scratch.join(f)).expect("copy root file");
    }
    for name in CORE {
        let src = root.join("crates").join(name);
        let dst = scratch.join("crates").join(name);
        fs::create_dir_all(&dst).expect("mkdir");
        for entry in fs::read_dir(&src).expect("read_dir") {
            let entry = entry.expect("entry");
            let (from, to) = (entry.path(), dst.join(entry.file_name()));
            if from.is_dir() {
                if entry.file_name() != "target" && entry.file_name() != "tests" {
                    copy_dir(&from, &to);
                }
            } else {
                fs::copy(&from, &to).expect("copy");
            }
        }
    }
    // Workspace members outside crates/ (US-202): the root manifest names
    // them, so the copy needs them to load.
    copy_dir(&root.join("reference"), &scratch.join("reference"));
    let lib = scratch.join("crates").join(crate_name).join("src/lib.rs");
    let mut code = read(&lib);
    code.push_str("\n// US-001 probe injected by the acceptance test\n");
    code.push_str(injected);
    fs::write(&lib, code).expect("write lib.rs");
    scratch
}

fn cargo_in(scratch: &Path, args: &[&str]) -> Output {
    run(cargo()
        .current_dir(scratch)
        .arg(args[0])
        .arg("--offline")
        .args(&args[1..])
        .env("CARGO_TARGET_DIR", scratch.join("target")))
}

const PANICKY: &str = r#"
pub fn us001_probe(v: &[u8], o: Option<u8>, r: Result<u8, ()>) -> u8 {
    let a = o.unwrap();
    let b = r.expect("probe");
    let c = v[0];
    if a == 0 {
        panic!("probe");
    }
    if b == 0 {
        unreachable!("probe");
    }
    a.wrapping_add(b).wrapping_add(c)
}
"#;

// US-001 N-7 N-8: without `-D warnings`, so the lints are `deny` on their own.
#[test]
fn core_crates_reject_unwrap_expect_panic_indexing_unreachable() {
    for name in CORE {
        let scratch = scratch_core("panic", name, PANICKY);
        let out = cargo_in(&scratch, &["clippy", "-p", name]);
        let log = text(&out);
        assert!(
            !out.status.success(),
            "{name}: clippy accepted panicking code\n{log}"
        );
        for lint in [
            "unwrap_used",
            "expect_used",
            "panic",
            "indexing_slicing",
            "unreachable",
        ] {
            let url_anchor = format!("index.html#{lint}");
            assert!(
                log.contains(&url_anchor),
                "{name}: lint clippy::{lint} did not fire\n{log}"
            );
        }
    }
}

// US-001 N-8: tests in a core crate may unwrap (documented exception).
#[test]
fn core_crates_allow_unwrap_in_unit_tests() {
    const TEST_ONLY: &str = r#"
#[cfg(test)]
mod us001_probe_tests {
    #[test]
    fn unwrap_is_fine_in_tests() {
        assert_eq!("1".parse::<u8>().unwrap(), 1);
    }
}
"#;
    for name in CORE {
        let scratch = scratch_core("testonly", name, TEST_ONLY);
        let out = cargo_in(
            &scratch,
            &[
                "clippy",
                "-p",
                name,
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        );
        assert!(
            out.status.success(),
            "{name}: unwrap in tests rejected\n{}",
            text(&out)
        );
    }
}

// US-001 N-7: `unsafe` does not compile in a core crate.
#[test]
fn core_crates_reject_unsafe_code() {
    const UNSAFE: &str = r#"
pub fn us001_probe() -> u8 {
    let x = 7u8;
    let p = &x as *const u8;
    unsafe { *p }
}
"#;
    for name in CORE {
        let scratch = scratch_core("unsafe", name, UNSAFE);
        let out = cargo_in(&scratch, &["check", "-p", name]);
        let log = text(&out);
        assert!(!out.status.success(), "{name}: unsafe code compiled\n{log}");
        assert!(log.contains("unsafe"), "{name}: unexpected failure\n{log}");
    }
}

// US-001 N-7: it is `forbid`, not `deny`, so a local `allow` cannot undo it.
#[test]
fn core_crates_forbid_cannot_be_overridden_locally() {
    const ALLOWED_UNSAFE: &str = r#"
#[allow(unsafe_code)]
pub fn us001_probe() -> u8 {
    let x = 7u8;
    let p = &x as *const u8;
    unsafe { *p }
}
"#;
    for name in CORE {
        let scratch = scratch_core("allow", name, ALLOWED_UNSAFE);
        let out = cargo_in(&scratch, &["check", "-p", name]);
        let log = text(&out);
        assert!(
            !out.status.success(),
            "{name}: `allow(unsafe_code)` overrode the ban\n{log}"
        );
        assert!(
            log.contains("E0453") || log.contains("incompatible with previous forbid"),
            "{name}: expected E0453 (forbid overruled)\n{log}"
        );
    }
}
