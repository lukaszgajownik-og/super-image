//! US-102 D-5 D-9: the parser against the syntax corpus of the spec checker
//! in tests/spec/ (the cases of `spec_cases.py`, every DSL fragment of
//! `docs/dsl-spec.md`, the two examples), exported to
//! `tests/data/spec_corpus.json` by `tests/spec_corpus.py`.
//!
//! - every case gives the diagnostic code the spec gives for it;
//! - every fragment and example parses;
//! - every valid input gives the same AST as the independent Python parser
//!   of tests/spec/rsm_parser.py (without trivia and spans, which it does
//!   not track; see `common::comparable`);
//! - with Python available, the committed corpus is up to date.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "host-side integration test: reads the examples and runs tests/spec_corpus.py"
)]

mod common;

use std::process::Command;

use serde_json::Value;

const CORPUS: &str = include_str!("data/spec_corpus.json");

fn corpus() -> Value {
    serde_json::from_str(CORPUS).expect("spec_corpus.json is JSON")
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

fn source(entry: &Value) -> Vec<u8> {
    match (entry["source"].as_str(), entry["source_hex"].as_str()) {
        (Some(s), _) => s.as_bytes().to_vec(),
        (None, Some(h)) => hex(h),
        _ => panic!("corpus entry without source: {entry}"),
    }
}

// US-102 D-5 D-7 D-9: each of the cases taken from the prose of the spec
// (tests/spec/spec_cases.py) gives the documented code, or parses.
#[test]
fn every_spec_case_gives_the_documented_code() {
    let corpus = corpus();
    let cases = corpus["cases"].as_array().expect("cases");
    assert!(cases.len() >= 100, "only {} cases", cases.len());
    let mut failures = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap_or("?");
        let expected = case["code"].as_str();
        let got = rs_dsl::parse_bytes(&source(case));
        let got_code = got.as_ref().err().map(|d| d.code.as_str());
        if got_code != expected {
            failures.push(format!(
                "{name} ({}): expected {}, got {}",
                case["section"],
                expected.unwrap_or("no error"),
                match &got {
                    Ok(_) => "no error".to_owned(),
                    Err(d) => format!("{d}"),
                }
            ));
        }
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

// US-102 D-5: every E1xxx code of section 15.1 that the spec's cases cover
// is produced; together with us102_codes.rs every code is.
#[test]
fn the_cases_cover_most_parser_codes() {
    let corpus = corpus();
    let codes: std::collections::BTreeSet<&str> = corpus["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .filter_map(|c| c["code"].as_str())
        .collect();
    assert!(codes.len() >= 30, "{codes:?}");
}

// US-102 D-5: every DSL code block of the spec parses.
#[test]
fn every_dsl_fragment_of_the_spec_parses() {
    let corpus = corpus();
    let fragments = corpus["fragments"].as_array().expect("fragments");
    assert!(fragments.len() >= 25, "only {} fragments", fragments.len());
    let mut failures = Vec::new();
    for f in fragments {
        if let Err(d) = rs_dsl::parse_bytes(&source(f)) {
            failures.push(format!(
                "docs/dsl-spec.md:{} ({}): {d}",
                f["line"], f["heading"]
            ));
        }
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

fn differences(label: &str, mine: &Value, python: &Value, out: &mut Vec<String>) {
    let mine = common::comparable(mine);
    let python = common::comparable(python);
    if mine != python {
        out.push(format!(
            "{label}:\n    rust   {}\n    python {}",
            serde_json::to_string(&mine).unwrap_or_default(),
            serde_json::to_string(&python).unwrap_or_default()
        ));
    }
}

// US-102 D-5: the AST is the one of section 13, as an independent parser
// written from the spec builds it, for every valid case and fragment.
#[test]
fn ast_matches_the_independent_parser_of_the_spec_checker() {
    let corpus = corpus();
    let mut failures = Vec::new();
    let mut compared = 0;
    for (part, label_key) in [("cases", "name"), ("fragments", "line")] {
        for entry in corpus[part].as_array().expect(part) {
            let Some(python) = entry.get("python_ast").filter(|v| !v.is_null()) else {
                continue;
            };
            let label = format!("{part} {}", entry[label_key]);
            match rs_dsl::parse_bytes(&source(entry)) {
                Ok(p) => differences(&label, &common::ast_json(&p), python, &mut failures),
                Err(d) => failures.push(format!("{label}: {d}")),
            }
            compared += 1;
        }
    }
    assert!(compared >= 60, "only {compared} ASTs compared");
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

// US-102 D-5: the same for the two examples, read from games/.
#[test]
fn examples_match_the_independent_parser_of_the_spec_checker() {
    let corpus = corpus();
    let mut failures = Vec::new();
    for entry in corpus["examples"].as_array().expect("examples") {
        let path = entry["path"].as_str().expect("path");
        let program = rs_dsl::parse(&common::read(path))
            .unwrap_or_else(|d| panic!("{path} does not parse: {d}"));
        differences(
            path,
            &common::ast_json(&program),
            &entry["python_ast"],
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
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

// US-102: the committed corpus is what tests/spec_corpus.py exports now, so
// a change of tests/spec/ or of the spec's fragments reaches these tests.
// Without Python the check is skipped, unless RULESMITH_REQUIRE_PYTHON=1.
#[test]
fn committed_corpus_is_up_to_date() {
    let Some(python) = python() else {
        let required = std::env::var("RULESMITH_REQUIRE_PYTHON").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "RULESMITH_REQUIRE_PYTHON=1 but no python3 >= 3.8 was found"
        );
        eprintln!("skipped: python3 >= 3.8 not found, the corpus was not regenerated");
        return;
    };
    let root = common::repo_root();
    let script = root
        .join("crates")
        .join("rs-dsl")
        .join("tests")
        .join("spec_corpus.py");
    let out = Command::new(python)
        .arg("-I")
        .arg(&script)
        .current_dir(&root)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {python} {}: {e}", script.display()));
    assert!(
        out.status.success(),
        "{python} -I crates/rs-dsl/tests/spec_corpus.py failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let fresh: Value = serde_json::from_slice(&out.stdout).expect("the script prints JSON");
    assert!(
        fresh == corpus(),
        "crates/rs-dsl/tests/data/spec_corpus.json is out of date; regenerate it with\n  \
         python3 -I crates/rs-dsl/tests/spec_corpus.py > crates/rs-dsl/tests/data/spec_corpus.json"
    );
}
