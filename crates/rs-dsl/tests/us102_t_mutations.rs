//! US-102 D-5 D-9 (tester): differential test on mutations of Nim and War.
//!
//! `tests/us102_mutations.py` deletes, duplicates, swaps and replaces each
//! token of `games/nim/nim.rsm` and `games/war/war.rsm`, and lets the
//! independent parser of `tests/spec/` (US-101, written from the spec only)
//! judge every mutated file. Here rs-dsl judges the same files. Both must
//! agree on accept or reject, on the code of the first error and its line,
//! and, for accepted files, on the AST (without spans and without the `//`
//! comment and blank-line trivia, which the Python parser does not track).

mod tester_common;

use serde_json::Value;
use tester_common::*;

const DATA: &str = include_str!("data/us102_mutations.json");

const UNTRACKED: &[&str] = &[
    "comments",
    "trailing_comment",
    "end_comments",
    "blank_line_before",
    "span",
];

fn is_empty_value(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// Same as `normalise` in us102_mutations.py.
fn normalise(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, x) in map {
                // Keys holding `null` or `[]` carry no content; see `normalise`
                // in us102_mutations.py for why they are dropped.
                if UNTRACKED.contains(&k.as_str())
                    || x.is_null()
                    || x.as_array().is_some_and(Vec::is_empty)
                {
                    continue;
                }
                let mut x = normalise(x);
                if let (true, Value::Object(m)) =
                    (k == "property_trivia" || k == "section_trivia", &mut x)
                {
                    m.retain(|_, entry| {
                        !entry
                            .as_object()
                            .is_some_and(|e| e.values().all(is_empty_value))
                    });
                }
                out.insert(k.clone(), x);
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(normalise).collect()),
        other => other.clone(),
    }
}

fn ast_hash(program: &rs_dsl::Program) -> String {
    let v = normalise(&to_json(program));
    format!("{:016x}", fnv1a64(canonical_json(&v).as_bytes()))
}

// US-102 D-5: the unmutated examples give the same normalised AST as the
// Python parser (the hash below is what us102_mutations.py computes for a
// no-op splice).
#[test]
fn us102_normalised_examples_match_the_reference() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    // A swap of a token with itself does not exist, so use a duplicate of a
    // blank line: `\n\n` -> `\n\n\n` changes only blank-line trivia, which
    // both sides drop.
    for (game, src) in [("nim", nim()), ("war", war())] {
        let blank = src.find("\n\n").unwrap() + 1;
        let case = data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| {
                c["game"] == game
                    && c["op"] == "duplicate"
                    && c["start"] == blank
                    && c["ok"] == true
            })
            .unwrap_or_else(|| panic!("{game}: no blank-line duplicate in the data"));
        assert_eq!(
            ast_hash(&parse_ok(src)),
            case["ast_fnv1a64"].as_str().unwrap(),
            "{game}"
        );
    }
}

/// A difference in the code of the first error that was looked at by hand
/// (US-102 tester report).
struct Known {
    rs_dsl: &'static str,
    reference: &'static str,
    /// `true` when the spec decides for rs-dsl; `false` when the spec does
    /// not decide and needs a sentence more (section 16 requires both
    /// implementations to give the same codes).
    spec_decides: bool,
    /// What the mutation looks like and which rule decides.
    why: &'static str,
}

const KNOWN_CODE_DIFFERENCES: &[Known] = &[
    Known {
        rs_dsl: "E1010",
        reference: "E1026",
        spec_decides: true,
        why: "`title \"Nim\"`, `title title: ...`: the key is known, the `:` is missing; E1026 is for unknown keys",
    },
    Known {
        rs_dsl: "E1010",
        reference: "E1024",
        spec_decides: true,
        why: "`-=`, `{` or a string at top level: section 5.1 makes an unknown *word* E1024; these are not words",
    },
    Known {
        rs_dsl: "E1021",
        reference: "E1010",
        spec_decides: true,
        why: "`= 55%` in params: section 3.8, a percent outside goals is E1021",
    },
    Known {
        rs_dsl: "E1021",
        reference: "E1024",
        spec_decides: true,
        why: "`55% {` at top level: section 3.8, a percent outside goals is E1021",
    },
    Known {
        rs_dsl: "E1031",
        reference: "E1026",
        spec_decides: true,
        why: "a `///` line followed by a property: section 3.4, E1031",
    },
    Known {
        rs_dsl: "E1031",
        reference: "E1010",
        spec_decides: true,
        why: "a `///` line at the end of a block: section 3.4, E1031",
    },
    Known {
        rs_dsl: "E1035",
        reference: "E1001",
        spec_decides: true,
        why: "`dsl 0 0`: section 3.2, anything after `dsl 0` is E1035",
    },
    Known {
        rs_dsl: "E1010",
        reference: "E1035",
        spec_decides: false,
        why: "`} }`: is a second `}` on the line a second item (E1035) or an unexpected token (E1010)?",
    },
    Known {
        rs_dsl: "E1035",
        reference: "E1010",
        spec_decides: false,
        why: "`{ visibility: public public }`: a second item in a one-line block, E1035 or E1010?",
    },
    Known {
        rs_dsl: "E1029",
        reference: "E1030",
        spec_decides: false,
        why: "`@ A1 \"...\"`: an `@` without a name, malformed `@assume` (E1029) or unknown annotation (E1030)?",
    },
];

// US-102 D-5 D-9: the known differences of first-error codes are
// documented; the three that the spec does not decide need a spec change.
#[test]
fn us102_known_code_differences_are_documented() {
    let undecided: Vec<String> = KNOWN_CODE_DIFFERENCES
        .iter()
        .filter(|k| !k.spec_decides)
        .map(|k| format!("{} vs {}: {}", k.rs_dsl, k.reference, k.why))
        .collect();
    assert_eq!(undecided.len(), 3, "{undecided:#?}");
}

// US-102 D-5 D-9: every mutation is judged the same by rs-dsl and by the
// reference parser of tests/spec/.
#[test]
fn us102_mutations_agree_with_the_reference_parser() {
    let data: Value = serde_json::from_str(DATA).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert!(cases.len() > 3000, "{} cases", cases.len());
    let mut accept = Vec::new();
    let mut codes = Vec::new();
    let mut lines = Vec::new();
    let mut asts = Vec::new();
    let mut shapes = Vec::new();
    let mut known = vec![0_usize; KNOWN_CODE_DIFFERENCES.len()];
    for c in cases {
        let original = if c["game"] == "nim" { nim() } else { war() }.as_bytes();
        let start = usize::try_from(c["start"].as_u64().unwrap()).unwrap();
        let end = usize::try_from(c["end"].as_u64().unwrap()).unwrap();
        let mut bytes = original[..start].to_vec();
        bytes.extend_from_slice(c["replacement"].as_str().unwrap().as_bytes());
        bytes.extend_from_slice(&original[end..]);
        let source = String::from_utf8(bytes).unwrap();
        let what = format!(
            "{} {} {}..{} {:?} (`{}`)",
            c["game"],
            c["op"],
            start,
            end,
            c["replacement"].as_str().unwrap(),
            String::from_utf8_lossy(&original[start..end]).escape_debug()
        );
        let expected_ok = c["ok"].as_bool().unwrap();
        match (rs_dsl::parse(&source), expected_ok) {
            (Ok(p), true) => {
                if ast_hash(&p) != c["ast_fnv1a64"].as_str().unwrap() {
                    asts.push(what);
                }
            }
            (Err(d), false) => {
                if let Err(e) = check_diagnostic_shape(&source, &d) {
                    shapes.push(format!("{what}: {e}"));
                }
                let code = c["code"].as_str().unwrap();
                if d.code.as_str() != code {
                    if let Some(k) = KNOWN_CODE_DIFFERENCES
                        .iter()
                        .position(|k| k.rs_dsl == d.code.as_str() && k.reference == code)
                    {
                        known[k] += 1;
                        continue;
                    }
                    codes.push(format!(
                        "{what}: rs-dsl {} at {}:{}, reference {code} at line {}",
                        d.code.as_str(),
                        d.span.line,
                        d.span.column,
                        c["line"]
                    ));
                } else if u64::from(d.span.line) != c["line"].as_u64().unwrap() && code != "E1027" {
                    // Section 15 does not say where E1027 (missing required
                    // property) points: the block header or its `}`.
                    lines.push(format!(
                        "{what}: {code} at line {} in rs-dsl, line {} in the reference",
                        d.span.line, c["line"]
                    ));
                }
            }
            (Ok(_), false) => accept.push(format!(
                "{what}: rs-dsl accepts, reference rejects with {} at line {}",
                c["code"].as_str().unwrap(),
                c["line"]
            )),
            (Err(d), true) => accept.push(format!(
                "{what}: rs-dsl rejects with {} at {}:{} ({}), reference accepts",
                d.code.as_str(),
                d.span.line,
                d.span.column,
                d.message
            )),
        }
    }
    let report = |name: &str, v: &[String]| {
        if v.is_empty() {
            String::new()
        } else {
            format!(
                "\n{} {name}:\n  {}",
                v.len(),
                v.iter().take(25).cloned().collect::<Vec<_>>().join("\n  ")
            )
        }
    };
    // Every known difference still occurs; when one disappears, remove it.
    for (k, n) in KNOWN_CODE_DIFFERENCES.iter().zip(&known) {
        assert!(
            *n > 0,
            "known difference {} / {} no longer occurs: remove it",
            k.rs_dsl,
            k.reference
        );
    }
    let total = accept.len() + codes.len() + lines.len() + asts.len() + shapes.len();
    assert!(
        total == 0,
        "{total} of {} mutations disagree:{}{}{}{}{}",
        cases.len(),
        report("accept/reject", &accept),
        report("first error code", &codes),
        report("first error line", &lines),
        report("AST", &asts),
        report("diagnostic shape", &shapes),
    );
}
