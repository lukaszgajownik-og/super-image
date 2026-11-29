//! US-101 D-1 - D-4 D-8 - D-11: keeps `docs/dsl-spec.md`, its examples and
//! its test vectors consistent until the real parser (US-102) and engine
//! (US-106) exist.
//!
//! The checks live in `tests/spec/check_spec.py`: an independent lexer,
//! a recogniser that reads the EBNF of section 4 from the spec itself, a
//! parser to the AST of section 13, the RNG of section 11, a hand-coded War
//! and a small interpreter of the parsed examples. They use only the Python
//! standard library and run with `python3 -I`. Without Python the test is
//! skipped with a message, unless `RULESMITH_REQUIRE_PYTHON=1` is set.
//!
//! This file is an integration test, a separate crate that runs on the host.
//! The N-3 bans of `clippy.toml` protect the rs-dsl library (its lib.rs
//! forbids them outside tests); a test that starts a child process has to
//! use `std::process`, `std::path` and stderr, so it allows them here.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "host-side integration test: runs tests/spec/check_spec.py as a child process"
)]

use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    // crates/rs-dsl -> repository root
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .expect("rs-dsl lives two levels below the repository root")
        .to_path_buf()
}

/// The first interpreter that runs and is Python 3.8 or newer.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|name| {
        Command::new(name)
            .args([
                "-I",
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)",
            ])
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

/// Runs `tests/spec/<script>` with `python -I` from the repository root and
/// asserts that every check passed. Skips without Python, like the US-101 test.
fn run_spec_script(script_name: &str) {
    let Some(python) = python() else {
        let required = std::env::var("RULESMITH_REQUIRE_PYTHON").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "RULESMITH_REQUIRE_PYTHON=1 but no python3 >= 3.8 was found"
        );
        eprintln!("skipped: python3 >= 3.8 not found, tests/spec/{script_name} did not run");
        return;
    };
    let root = repo_root();
    let script = root.join("tests").join("spec").join(script_name);
    let out = Command::new(python)
        .arg("-I")
        .arg(&script)
        .current_dir(&root)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {python} {}: {e}", script.display()));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "{python} -I tests/spec/{script_name} failed ({}):\n{stdout}{stderr}",
        out.status
    );
    assert!(
        stdout.contains(" checks, 0 failed"),
        "unexpected output of {script_name}:\n{stdout}{stderr}"
    );
}

// US-101 D-1 - D-4 D-8 - D-11 D-5 D-9: every check of tests/spec passes.
#[test]
fn spec_examples_vectors_and_codes_are_consistent() {
    run_spec_script("check_spec.py");
}

// US-207 D-1 D-3 D-11 E-1 N-1: the constructs of US-207 are executable as
// specified. tests/spec/check_us207.py runs the sketch of section 17.2 with
// an independent interpreter (rsm_exec.py), checks `connected` and
// `longest_trail` against brute force, keeps Nim and War on the vectors of
// section 11.5, and runs the sketch on the data of
// docs/games/ticket-to-ride.data.json against the vectors of part 5 of that
// contract and, decision by decision, against a hand-coded reading of its
// part 3 (tests/spec/ttr_hand.py). This is the short run; `--full` runs
// every vector and more seeds (a few minutes).
#[test]
fn us207_constructs_run_as_specified_and_match_the_ticket_to_ride_contract() {
    run_spec_script("check_us207.py");
}
