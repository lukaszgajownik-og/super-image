//! US-003 checks: CI on three systems and WASM, pinned toolchain.
//!
//! GitHub Actions cannot run inside `cargo test`, so these tests check the
//! workflow file and the toolchain settings it relies on. Whether the runs
//! really pass on Linux, macOS and Windows is visible on GitHub after a push.
//!
//! The checks are plain text checks: the workspace has no YAML parser and
//! does not need one for a single, small workflow file.
//!
//! US-003 N-3 N-7 N-10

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

/// The quality gate from docs/process.md, in the order CI runs it.
const GATE: [&str; 4] = [
    "cargo fmt --all -- --check",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo test --workspace",
    "cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown",
];

const WORKFLOW: &str = ".github/workflows/ci.yml";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-cli lives two levels below the repository root")
        .to_path_buf()
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Text without `#` comments (good enough for TOML and YAML files without
/// `#` inside strings).
fn strip_comments(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| match l.find('#') {
            Some(i) => l[..i].trim_end().to_owned(),
            None => l.trim_end().to_owned(),
        })
        .collect()
}

fn workflow() -> Vec<String> {
    strip_comments(&read(WORKFLOW))
}

/// Values of every `run:` line in the workflow (single-line commands).
fn run_commands(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| {
            let t = l.trim_start().trim_start_matches("- ");
            t.strip_prefix("run:").map(|v| v.trim().to_owned())
        })
        .collect()
}

/// Lines of a top-level YAML key (`key:` at column 0) up to the next one.
fn top_level_block(lines: &[String], key: &str) -> Vec<String> {
    let header = format!("{key}:");
    let mut inside = false;
    let mut out = Vec::new();
    for line in lines {
        if !line.starts_with(' ') && !line.is_empty() {
            inside = line == &header;
            continue;
        }
        if inside && !line.trim().is_empty() {
            out.push(line.trim().to_owned());
        }
    }
    out
}

/// Value of `key = "value"` in a TOML table.
fn toml_value(text: &str, table: &str, key: &str) -> Option<String> {
    let header = format!("[{table}]");
    let mut inside = false;
    for line in strip_comments(text) {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == header;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((k, v)) = t.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn pinned_channel() -> String {
    toml_value(&read("rust-toolchain.toml"), "toolchain", "channel")
        .expect("rust-toolchain.toml has [toolchain] channel")
}

// ---------------------------------------------------------------------------
// Workflow: triggers, matrix, steps.
// ---------------------------------------------------------------------------

// US-003 N-7: CI runs on every commit (push to any branch) and on PRs.
#[test]
fn ci_runs_on_push_to_every_branch_and_on_pull_requests() {
    let on = top_level_block(&workflow(), "on");
    assert!(on.iter().any(|l| l == "push:"), "no push trigger: {on:?}");
    assert!(
        on.iter().any(|l| l == "branches: [\"**\"]"),
        "push must cover every branch with branches: [\"**\"]: {on:?}"
    );
    assert!(
        on.iter().any(|l| l == "pull_request:"),
        "no pull_request trigger: {on:?}"
    );
    assert!(
        !on.iter().any(|l| l.starts_with("branches-ignore")),
        "CI must not skip branches: {on:?}"
    );
}

// US-003 N-10: Linux, macOS and Windows.
#[test]
fn ci_matrix_covers_linux_macos_and_windows() {
    let lines = workflow();
    let os_line = lines
        .iter()
        .map(|l| l.trim())
        .find(|l| l.starts_with("os: ["))
        .expect("matrix has an `os: [...]` list");
    let list: Vec<&str> = os_line
        .trim_start_matches("os: [")
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .collect();
    assert_eq!(
        list,
        ["ubuntu-latest", "macos-latest", "windows-latest"],
        "unexpected matrix: {os_line}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.trim() == "runs-on: ${{ matrix.os }}"),
        "the gate job must run on the matrix OS"
    );
    assert!(
        lines.iter().any(|l| l.trim() == "fail-fast: false"),
        "one failing OS must not hide the others (fail-fast: false)"
    );
}

// US-003 N-7: test, clippy -D warnings and fmt --check, exactly as the gate.
#[test]
fn ci_runs_fmt_clippy_and_test_like_the_gate() {
    let runs = run_commands(&workflow());
    let mut positions = Vec::new();
    for cmd in GATE {
        let pos = runs
            .iter()
            .position(|r| r == cmd)
            .unwrap_or_else(|| panic!("CI has no step `run: {cmd}`; steps: {runs:#?}"));
        positions.push(pos);
    }
    let mut sorted = positions.clone();
    sorted.sort_unstable();
    assert_eq!(
        positions, sorted,
        "CI should run the gate in order fmt, clippy, test, wasm"
    );
}

// US-003 N-3: a separate step builds the core crates for wasm32.
#[test]
fn ci_builds_core_crates_for_wasm_in_a_separate_step() {
    let lines = workflow();
    let wasm = GATE[3];
    let step = lines
        .iter()
        .position(|l| l.trim() == format!("run: {wasm}"))
        .expect("CI builds the core for wasm32-unknown-unknown");
    // The step has its own name, right above its `run:`.
    let name = step
        .checked_sub(1)
        .and_then(|i| lines.get(i))
        .map(|l| l.trim().to_owned())
        .unwrap_or_default();
    assert!(
        name.starts_with("- name:") && name.contains("wasm32"),
        "the wasm build must be its own named step, found `{name}`"
    );
    // The build covers exactly the three core crates.
    for core in ["-p rs-dsl", "-p rs-engine", "-p rs-bots"] {
        assert!(wasm.contains(core));
    }
}

// US-003 N-7: the gate in CI is the gate in docs/process.md.
#[test]
fn ci_gate_matches_the_gate_documented_in_process_md() {
    let doc = read("docs/process.md");
    let section = doc
        .split("## Bramka jakości")
        .nth(1)
        .expect("docs/process.md has a `## Bramka jakości` section");
    let block = section
        .split("```")
        .nth(1)
        .expect("the gate section has a code block");
    let documented: Vec<&str> = block
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(documented, GATE, "docs/process.md and CI disagree");
}

// ---------------------------------------------------------------------------
// Workflow: cache, concurrency, timeouts, pinned actions, toolchain.
// ---------------------------------------------------------------------------

// US-003: every third-party action is pinned to a full commit SHA.
#[test]
fn ci_actions_are_pinned_to_commit_shas() {
    let uses: Vec<String> = workflow()
        .iter()
        .filter_map(|l| {
            let t = l.trim().trim_start_matches("- ");
            t.strip_prefix("uses:").map(|v| v.trim().to_owned())
        })
        .collect();
    assert!(!uses.is_empty(), "the workflow uses no actions");
    for action in &uses {
        let (_, rev) = action
            .split_once('@')
            .unwrap_or_else(|| panic!("action without a version: {action}"));
        assert!(
            rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()),
            "action `{action}` is not pinned to a commit SHA"
        );
    }
    assert!(
        uses.iter().any(|u| u.starts_with("Swatinem/rust-cache@")),
        "dependencies and target are not cached (Swatinem/rust-cache)"
    );
}

// US-003: old runs of the same branch are cancelled.
#[test]
fn ci_cancels_superseded_runs() {
    let block = top_level_block(&workflow(), "concurrency");
    assert!(
        block.iter().any(|l| l.starts_with("group:")
            && l.contains("github.workflow")
            && l.contains("github.ref")),
        "concurrency group must be per workflow and ref: {block:?}"
    );
    assert!(
        block.iter().any(|l| l == "cancel-in-progress: true"),
        "concurrency must cancel runs in progress: {block:?}"
    );
}

// US-003: every job has a timeout.
#[test]
fn ci_jobs_have_timeouts() {
    let lines = workflow();
    // Jobs are the keys indented by two spaces inside `jobs:`.
    let jobs_start = lines
        .iter()
        .position(|l| l == "jobs:")
        .expect("workflow has jobs");
    let mut jobs = 0;
    let mut with_timeout = 0;
    for line in lines.iter().skip(jobs_start + 1) {
        if !line.starts_with(' ') && !line.is_empty() {
            break;
        }
        let is_job_key = line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':');
        if is_job_key {
            jobs += 1;
        }
        if let Some(v) = line.trim().strip_prefix("timeout-minutes:") {
            let minutes: u32 = v.trim().parse().expect("timeout-minutes is a number");
            assert!(
                (5..=60).contains(&minutes),
                "timeout-minutes {minutes} is not reasonable"
            );
            with_timeout += 1;
        }
    }
    assert!(jobs > 0, "no jobs found");
    assert_eq!(jobs, with_timeout, "every job needs timeout-minutes");
}

// US-003 N-7: CI takes the toolchain from rust-toolchain.toml and does not
// name another one.
#[test]
fn ci_takes_the_toolchain_from_rust_toolchain_toml() {
    let lines = workflow();
    // Without arguments, rustup reads the toolchain from rust-toolchain.toml.
    assert!(
        lines
            .iter()
            .any(|l| l.trim().starts_with("rustup toolchain install ||")),
        "CI must install the toolchain from rust-toolchain.toml"
    );
    for line in &lines {
        let t = line.trim();
        assert!(
            !t.starts_with("toolchain:") && !t.contains("rustup default"),
            "CI overrides the toolchain from rust-toolchain.toml: `{t}`"
        );
        assert!(
            !t.contains("+stable") && !t.contains("+nightly"),
            "CI selects a toolchain on the command line: `{t}`"
        );
    }
}

// US-003: YAML forbids tabs for indentation; catch the most common slip.
#[test]
fn ci_workflow_is_indented_with_spaces() {
    let raw = read(WORKFLOW);
    assert!(!raw.contains('\t'), "{WORKFLOW} contains a tab");
    assert!(raw.ends_with('\n'), "{WORKFLOW} must end with a newline");
}

// ---------------------------------------------------------------------------
// Toolchain and MSRV.
// ---------------------------------------------------------------------------

// US-003 N-7: the toolchain is an exact release, not `stable`.
#[test]
fn toolchain_is_pinned_to_an_exact_release() {
    let channel = pinned_channel();
    let parts: Vec<&str> = channel.split('.').collect();
    assert!(
        parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
        "rust-toolchain.toml channel must be an exact version like 1.97.0, got `{channel}`"
    );
}

// US-003 N-7: `rust-version` of the workspace equals the pinned toolchain.
#[test]
fn workspace_rust_version_matches_the_pinned_toolchain() {
    let msrv = toml_value(&read("Cargo.toml"), "workspace.package", "rust-version")
        .expect("[workspace.package] has rust-version");
    assert_eq!(
        msrv,
        pinned_channel(),
        "rust-version and the toolchain channel must be bumped together"
    );
}

// US-003 N-7: every crate inherits `rust-version` from the workspace.
#[test]
fn every_crate_inherits_rust_version() {
    for name in ALL_CRATES {
        let manifest = read(&format!("crates/{name}/Cargo.toml"));
        let inherited = toml_value(&manifest, "package", "rust-version.workspace");
        assert_eq!(
            inherited.as_deref(),
            Some("true"),
            "crates/{name}/Cargo.toml must have `rust-version.workspace = true`"
        );
    }
}

// ---------------------------------------------------------------------------
// Line endings (Windows).
// ---------------------------------------------------------------------------

// US-003 N-10: text files are checked out with LF on every OS.
#[test]
fn gitattributes_forces_lf_line_endings() {
    let attrs = strip_comments(&read(".gitattributes"));
    assert!(
        attrs.iter().any(|l| l.trim() == "* text=auto eol=lf"),
        ".gitattributes must contain `* text=auto eol=lf`"
    );
}

fn collect_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            collect_files(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

// US-003 N-10: on Windows this proves .gitattributes works in the checkout.
#[test]
fn source_and_config_files_have_lf_line_endings() {
    let root = repo_root();
    let mut files = vec![
        root.join("Cargo.toml"),
        root.join("rust-toolchain.toml"),
        root.join(WORKFLOW),
    ];
    collect_files(&root.join("crates"), "rs", &mut files);
    collect_files(&root.join("crates"), "toml", &mut files);
    assert!(files.len() > ALL_CRATES.len(), "found too few files");
    for path in files {
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            !bytes.contains(&b'\r'),
            "{} has CRLF line endings",
            path.display()
        );
    }
}
