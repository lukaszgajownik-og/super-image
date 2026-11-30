//! US-102 D-5 D-9: the parser against the syntax corpus of the spec checker
//! in tests/spec/ (the cases of `spec_cases.py`, every DSL fragment of
//! `docs/dsl-spec.md`, the examples in `games/`), exported to
//! `tests/data/spec_corpus.json` by `tests/spec_corpus.py`.
//!
//! - every case gives the diagnostic code the spec gives for it;
//! - every fragment and example parses;
//! - every valid input gives the same AST as the independent Python parser
//!   of tests/spec/rsm_parser.py (without trivia and spans, which it does
//!   not track; see `common::comparable`);
//! - with Python available, the committed corpus is up to date.
//!
//! **US-207 syntax.** The constructs of US-207 (sections 13.4 and 18.1) are
//! read by rs-dsl from US-208 on. The corpus marks every input in which the
//! reference parser entered such a construct (`us207`, recorded by
//! tests/spec/rsm_parser.py). Those inputs, and only those, are listed in
//! [`NEEDS_US208`] with the code rs-dsl gives for them today; the tests check
//! both directions, so nothing is skipped silently. US-208 empties the list.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "host-side integration test: reads the examples and runs tests/spec_corpus.py"
)]

mod common;

use std::collections::BTreeMap;
use std::process::Command;

use serde_json::Value;

const CORPUS: &str = include_str!("data/spec_corpus.json");

/// Inputs with US-207 syntax that rs-dsl does not read yet (US-208), with
/// the first error rs-dsl reports for each today: `E1042` (US-104) where the
/// input is valid DSL 0, the parser's own code where it is an error anyway. Keys: the name of a case,
/// `<heading> #<n>` for the n-th fragment under a heading, or the path of an
/// example.
const NEEDS_US208: &[(&str, &str)] = &[
    ("table", "E1042"),
    ("card with faces", "E1042"),
    ("one-line faces", "E1042"),
    ("copies per face", "E1042"),
    ("edge fields", "E1042"),
    ("step guard, repeat and otherwise", "E1042"),
    ("procedures and do", "E1042"),
    ("turn_end trigger", "E1042"),
    ("move with a pattern", "E1042"),
    ("move one component", "E1042"),
    ("filters and graph functions", "E1042"),
    ("filtered set in count", "E1042"),
    ("doc above a procedure", "E1042"),
    ("pattern after the source zone", "E1010"),
    ("bare procedure name", "E1010"),
    ("bare call", "E1010"),
    ("while", "E1010"),
    ("break", "E1010"),
    ("empty parentheses after a procedure name", "E1042"),
    ("do with empty parentheses", "E1042"),
    ("repeat that is not a boolean", "E1042"),
    ("guard after choose", "E1042"),
    ("two otherwise lines", "E1042"),
    ("faces in a token", "E1042"),
    ("empty faces", "E1042"),
    ("doc above a face row", "E1042"),
    ("table row without a value", "E1042"),
    ("2. Syntax at a glance #1", "E1042"),
    ("Cards with listed faces #1", "E1042"),
    ("Tables #1", "E1042"),
    ("Graphs #2", "E1042"),
    ("7.8 `turn` #2", "E1042"),
    ("7.10 `triggers` #2", "E1042"),
    ("7.15 `procedures` #1", "E1042"),
    ("8.7 Graph functions (US-207) #1", "E1042"),
    ("9.1 `move` #2", "E1042"),
    ("9.8 Moving one component (US-207) #1", "E1042"),
    ("9.8 Moving one component (US-207) #2", "E1042"),
    ("9.9 `do` #1", "E1042"),
    ("17.2 Sketch: a route-building game (US-207) #1", "E1042"),
    ("games/rail-sketch/rail_sketch.rsm", "E1042"),
];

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
        (None, None) => match entry["path"].as_str() {
            Some(path) => common::read(path).into_bytes(),
            None => panic!("corpus entry without source: {entry}"),
        },
    }
}

/// Every entry with its key (see [`NEEDS_US208`]).
fn entries(corpus: &Value) -> Vec<(String, &'static str, Value)> {
    let mut out = Vec::new();
    for c in corpus["cases"].as_array().expect("cases") {
        let key = c["name"].as_str().expect("name").to_owned();
        out.push((key, "cases", c.clone()));
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for f in corpus["fragments"].as_array().expect("fragments") {
        let heading = f["heading"].as_str().expect("heading").to_owned();
        let n = seen.entry(heading.clone()).or_default();
        *n += 1;
        out.push((format!("{heading} #{n}"), "fragments", f.clone()));
    }
    for e in corpus["examples"].as_array().expect("examples") {
        let key = e["path"].as_str().expect("path").to_owned();
        out.push((key, "examples", e.clone()));
    }
    out
}

fn uses_us207(entry: &Value) -> bool {
    entry["us207"].as_array().is_some_and(|a| !a.is_empty())
}

fn needs_us208(key: &str) -> Option<&'static str> {
    NEEDS_US208.iter().find(|(k, _)| *k == key).map(|(_, c)| *c)
}

// US-102 US-207 D-5: the inputs that need US-208 are exactly the listed
// ones; rs-dsl rejects each with the listed code, and each uses a construct
// of US-207 according to the reference parser.
#[test]
fn us207_syntax_is_listed_and_rejected_until_us208() {
    let corpus = corpus();
    let all = entries(&corpus);
    let mut failures = Vec::new();
    for (key, _) in NEEDS_US208 {
        match all.iter().find(|(k, _, _)| k == key) {
            None => failures.push(format!("{key}: listed, but not in the corpus")),
            Some((_, _, e)) if !uses_us207(e) => failures.push(format!(
                "{key}: listed, but the reference parser enters no US-207 construct"
            )),
            Some(_) => {}
        }
    }
    let mut listed = 0;
    for (key, _, entry) in &all {
        if !uses_us207(entry) {
            continue;
        }
        let got = rs_dsl::parse_bytes(&source(entry));
        let got = got.as_ref().err().map(|d| d.code.as_str());
        match needs_us208(key) {
            Some(code) if got == Some(code) => listed += 1,
            Some(code) => failures.push(format!("{key}: rs-dsl gives {got:?}, listed {code}")),
            // US-207 syntax that rs-dsl already reads like the reference:
            // the other tests compare it fully.
            None => {}
        }
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
    assert_eq!(listed, NEEDS_US208.len());
}

/// The entries the other tests compare fully: not listed in
/// [`NEEDS_US208`].
fn compared<'a>(
    all: &'a [(String, &'static str, Value)],
    part: &str,
) -> Vec<&'a (String, &'static str, Value)> {
    all.iter()
        .filter(|(k, p, _)| *p == part && needs_us208(k).is_none())
        .collect()
}

// US-102 D-5 D-7 D-9: each of the cases taken from the prose of the spec
// (tests/spec/spec_cases.py) gives the documented code, or parses.
#[test]
fn every_spec_case_gives_the_documented_code() {
    let corpus = corpus();
    let all = entries(&corpus);
    let cases = compared(&all, "cases");
    assert!(cases.len() >= 100, "only {} cases", cases.len());
    let mut failures = Vec::new();
    for (name, _, case) in cases {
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

// US-102 D-5: the cases cover most E1xxx codes of section 15.1; together
// with us102_codes.rs every code is.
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
    let all = entries(&corpus);
    let fragments = compared(&all, "fragments");
    assert!(fragments.len() >= 25, "only {} fragments", fragments.len());
    let mut failures = Vec::new();
    for (key, _, f) in fragments {
        if let Err(d) = rs_dsl::parse_bytes(&source(f)) {
            failures.push(format!("docs/dsl-spec.md:{} ({key}): {d}", f["line"]));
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
// written from the spec builds it, for every valid case, fragment and
// example.
#[test]
fn ast_matches_the_independent_parser_of_the_spec_checker() {
    let corpus = corpus();
    let all = entries(&corpus);
    let mut failures = Vec::new();
    let mut compared_asts = 0;
    for part in ["cases", "fragments", "examples"] {
        for (key, _, entry) in compared(&all, part) {
            let Some(python) = entry.get("python_ast").filter(|v| !v.is_null()) else {
                continue;
            };
            let label = format!("{part} {key}");
            match rs_dsl::parse_bytes(&source(entry)) {
                Ok(p) => differences(&label, &common::ast_json(&p), python, &mut failures),
                Err(d) => failures.push(format!("{label}: {d}")),
            }
            compared_asts += 1;
        }
    }
    assert!(compared_asts >= 60, "only {compared_asts} ASTs compared");
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

// US-102 D-5: Nim and War are among the compared examples.
#[test]
fn nim_and_war_are_compared() {
    let corpus = corpus();
    let all = entries(&corpus);
    let examples: Vec<&str> = compared(&all, "examples")
        .iter()
        .map(|(k, _, _)| k.as_str())
        .collect();
    assert_eq!(examples, ["games/nim/nim.rsm", "games/war/war.rsm"]);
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
