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

// US-101 D-1 - D-4 D-8 - D-11 D-5 D-9: every check of tests/spec passes.
#[test]
fn spec_examples_vectors_and_codes_are_consistent() {
    let Some(python) = python() else {
        let required = std::env::var("RULESMITH_REQUIRE_PYTHON").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "RULESMITH_REQUIRE_PYTHON=1 but no python3 >= 3.8 was found"
        );
        eprintln!("skipped: python3 >= 3.8 not found, tests/spec/check_spec.py did not run");
        return;
    };
    let root = repo_root();
    let script = root.join("tests").join("spec").join("check_spec.py");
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
        "{python} -I tests/spec/check_spec.py failed ({}):\n{stdout}{stderr}",
        out.status
    );
    assert!(
        stdout.contains(" checks, 0 failed"),
        "unexpected output of check_spec.py:\n{stdout}{stderr}"
    );
}
