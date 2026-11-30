//! US-104 D-6 (tester): differential test of the validator.
//!
//! `tests/us104_t_diff.py` mutates `games/nim/nim.rsm` and
//! `games/war/war.rsm` (identifier typos and swaps, deleted lines, inserted
//! lines, hand-written mutations) and lets the independent validator
//! `validate_us104` of `tests/spec/rsm_validate.py` (written by the US-104
//! tester from the spec, without reading rs-dsl) judge every mutated file
//! that the independent parser accepts. Here rs-dsl judges the same files
//! with `rs_dsl::check_bytes`. Both must report the same set of codes,
//! restricted to the codes the Python validator covers (`covered`).
//!
//! A disagreement is a bug in one of the two; each one found while writing
//! this test was settled against the spec and is listed in KNOWN below with
//! the side that is wrong.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

const DATA: &str = include_str!("data/us104_t_diff.json");

// The examples are read at run time through tester_common, not with
// include_str!: the scratch workspaces of the US-002 and US-005 tests copy
// only crates/.
mod tester_common;

fn games(name: &str) -> &'static [u8] {
    match name {
        "nim" => tester_common::nim().as_bytes(),
        _ => tester_common::war().as_bytes(),
    }
}

fn mutated(case: &Value) -> Vec<u8> {
    let base = games(case["game"].as_str().unwrap_or_default());
    let start = usize::try_from(case["start"].as_u64().unwrap_or(0)).unwrap_or(0);
    let end = usize::try_from(case["end"].as_u64().unwrap_or(0)).unwrap_or(0);
    let mut out = base[..start].to_vec();
    out.extend_from_slice(case["replacement"].as_str().unwrap_or_default().as_bytes());
    out.extend_from_slice(&base[end..]);
    out
}

fn code(d: &rs_dsl::Diagnostic) -> String {
    format!("{:?}", d.code)
}

// US-104 D-6 D-7
#[test]
fn rust_and_python_validators_report_the_same_codes_on_mutations() {
    let doc: Value = serde_json::from_str(DATA).expect("data/us104_t_diff.json");
    let covered: BTreeSet<String> = doc["covered"]
        .as_array()
        .expect("covered")
        .iter()
        .filter_map(|c| c.as_str().map(str::to_owned))
        .collect();
    let cases = doc["cases"].as_array().expect("cases");
    let mut parse_disagreements = Vec::new();
    // (only python, only rust) -> examples
    let mut groups: BTreeMap<(Vec<String>, Vec<String>), Vec<String>> = BTreeMap::new();
    let mut compared = 0usize;
    for case in cases {
        let bytes = mutated(case);
        let report = rs_dsl::check_bytes(&bytes);
        let python_parses = case["parses"].as_bool().unwrap_or(false);
        let rust_parses = report.program.is_some();
        let what = format!(
            "{} {} {}..{} {:?}",
            case["game"], case["op"], case["start"], case["end"], case["replacement"]
        );
        if python_parses != rust_parses {
            parse_disagreements.push(what);
            continue;
        }
        if !python_parses {
            continue;
        }
        compared += 1;
        let python: BTreeSet<String> = case["codes"]
            .as_array()
            .expect("codes")
            .iter()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect();
        let rust: BTreeSet<String> = report
            .diagnostics
            .iter()
            .map(code)
            .filter(|c| covered.contains(c))
            .collect();
        // With a duplicate name (E2006) the spec does not say which of the
        // two declarations a later use refers to, so what follows from it
        // is not compared. E2006 itself is tested in us104_t_codes.rs.
        let all_rust: BTreeSet<String> = report.diagnostics.iter().map(code).collect();
        if python.contains("E2006") || all_rust.contains("E2006") {
            continue;
        }
        if python != rust {
            let only_python = python.difference(&rust).cloned().collect();
            let only_rust = rust.difference(&python).cloned().collect();
            groups
                .entry((only_python, only_rust))
                .or_default()
                .push(what);
        }
    }
    assert!(compared > 1500, "only {compared} cases compared");
    let mut msg = String::new();
    for ((p, r), examples) in &groups {
        msg.push_str(&format!(
            "\n{} cases: only python {p:?}, only rust {r:?}; e.g.\n",
            examples.len()
        ));
        for e in examples.iter().take(3) {
            msg.push_str(&format!("    {e}\n"));
        }
    }
    assert!(
        parse_disagreements.is_empty(),
        "parsers disagree on {} files (US-102), e.g. {:?}",
        parse_disagreements.len(),
        parse_disagreements.iter().take(5).collect::<Vec<_>>()
    );
    assert!(groups.is_empty(), "validators disagree:{msg}");
}
