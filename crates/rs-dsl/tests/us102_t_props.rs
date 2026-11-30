//! US-102 D-5 D-9 N-8 (tester): property tests of the parser.
//!
//! - `parse` and `parse_bytes` never panic, on any bytes or text;
//! - an error is a parser code with a span inside the file and a message
//!   in the style of section 15;
//! - an AST from the parser always satisfies the schema, and
//!   AST -> JSON -> AST is lossless;
//! - AST equality ignores spans but not trivia (section 13.1);
//! - CRLF and a BOM change nothing, spans included (section 3.1).

mod tester_common;

use proptest::prelude::*;
use rs_dsl::Program;
use tester_common::*;

/// Words of the DSL, so that random files reach deep into the parser.
const VOCAB: &[&str] = &[
    "dsl",
    "0",
    "game",
    "params",
    "players",
    "components",
    "board",
    "zones",
    "setup",
    "turn",
    "actions",
    "triggers",
    "end",
    "scoring",
    "invariants",
    "goals",
    "param",
    "enum",
    "token",
    "card",
    "counter",
    "graph",
    "node",
    "edge",
    "grid",
    "cell",
    "zone",
    "step",
    "action",
    "trigger",
    "condition",
    "invariant",
    "goal",
    "per",
    "require",
    "cost",
    "effect",
    "final",
    "move",
    "deal",
    "shuffle",
    "let",
    "roll",
    "if",
    "else",
    "for",
    "in",
    "from",
    "to",
    "bottom",
    "of",
    "all",
    "and",
    "or",
    "not",
    "mod",
    "true",
    "false",
    "int",
    "bool",
    "title",
    "count",
    "copies",
    "start",
    "visibility",
    "ordered",
    "order",
    "choose",
    "on",
    "when",
    "outcome",
    "rank_by",
    "width",
    "height",
    "x",
    "y",
    "player",
    "actor",
    "{",
    "}",
    "(",
    ")",
    ",",
    ":",
    ".",
    "=",
    "+=",
    "-=",
    "==",
    "!=",
    "<",
    "<=",
    ">",
    ">=",
    "+",
    "-",
    "*",
    "/",
    "@assume",
    "A1",
    "\"t\"",
    "55%",
    "3pp",
    "1",
    "20",
    "9007199254740991",
    "9007199254740992",
    "//c",
    "///d",
    "\n",
    "\n",
    "\n",
    "\t",
    "\r\n",
    "é",
    "🎲",
    "\u{feff}",
    "\u{301}",
];

/// Byte sequences that are not UTF-8: a lone continuation byte, a
/// truncated sequence, a surrogate, a 5-byte form, an overlong form.
const BAD_UTF8: &[&[u8]] = &[
    &[0xff],
    &[0xc3],
    &[0xe2, 0x82],
    &[0xed, 0xa0, 0x80],
    &[0xf8, 0x88, 0x80, 0x80, 0x80],
    &[0xc0, 0xaf],
];

fn soup() -> impl Strategy<Value = String> {
    let word = prop::sample::select(VOCAB);
    let sep = prop::sample::select(&[" ", " ", "", "\n", "  "][..]);
    prop::collection::vec((word, sep), 0..120).prop_map(|items| {
        let mut s = String::from("dsl 0\n");
        for (w, sep) in items {
            s.push_str(w);
            s.push_str(sep);
        }
        s
    })
}

/// Nim or War with a few random splices: mostly near-valid files.
fn mutated_example() -> impl Strategy<Value = String> {
    let edit = (
        any::<prop::sample::Index>(),
        0usize..6,
        prop::sample::select(VOCAB),
    );
    (any::<bool>(), prop::collection::vec(edit, 1..4)).prop_map(|(is_nim, edits)| {
        let mut chars: Vec<char> = if is_nim { nim() } else { war() }.chars().collect();
        for (at, len, with) in edits {
            let start = at.index(chars.len().max(1)).min(chars.len());
            let end = start.saturating_add(len).min(chars.len());
            chars.splice(start..end, with.chars());
        }
        chars.into_iter().collect()
    })
}

fn check_outcome(
    source: &str,
    result: Result<Program, rs_dsl::Diagnostic>,
) -> Result<(), TestCaseError> {
    match result {
        Ok(program) => {
            let v = to_json(&program);
            let errors = schema_errors(&v);
            prop_assert!(
                errors.is_empty(),
                "schema errors {:?}\n--- source ---\n{}",
                errors,
                source
            );
            let text = serde_json::to_string(&program).unwrap();
            let back: Result<Program, _> = serde_json::from_str(&text);
            prop_assert!(
                back.is_ok(),
                "does not read back: {:?}\n--- source ---\n{}",
                back.err(),
                source
            );
            let back = back.unwrap();
            prop_assert_eq!(&back, &program);
            prop_assert_eq!(serde_json::to_string(&back).unwrap(), text);
        }
        Err(d) => {
            let shape = check_diagnostic_shape(source, &d);
            prop_assert!(
                shape.is_ok(),
                "{}: {:?}\n--- source ---\n{}",
                shape.unwrap_err(),
                d,
                source
            );
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        // 2000 cases by default; `PROPTEST_CASES=n` overrides it.
        cases: match ProptestConfig::default().cases { 256 => 2000, n => n },
        // No regression files: the tests write nothing (N-3 applies to the
        // test crates through clippy.toml as well).
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    // US-102 N-8: no panic on any bytes; invalid UTF-8 is E1003.
    #[test]
    fn us102_parse_bytes_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let result = rs_dsl::parse_bytes(&bytes);
        match std::str::from_utf8(&bytes) {
            Ok(text) => {
                // parse_bytes and parse agree on valid UTF-8.
                let direct = rs_dsl::parse(text);
                prop_assert_eq!(result.is_ok(), direct.is_ok());
                if let (Err(a), Err(b)) = (&result, &direct) {
                    prop_assert_eq!(a, b);
                }
                check_outcome(text, direct)?;
            }
            Err(_) => {
                prop_assert!(result.is_err());
                let d = result.unwrap_err();
                // Section 3.2 reads the header first, so a bad header may be
                // reported before the encoding; otherwise it is E1003.
                prop_assert!(
                    matches!(d.code, rs_dsl::Code::E1003 | rs_dsl::Code::E1001 | rs_dsl::Code::E1002 | rs_dsl::Code::E1031),
                    "invalid UTF-8 gave {:?}", d
                );
            }
        }
    }

    // US-102 N-8: invalid UTF-8 after a valid header is E1003.
    #[test]
    fn us102_invalid_utf8_after_header_is_e1003(
        before in "[a-z \n]{0,40}",
        bad in prop::sample::select(BAD_UTF8),
    ) {
        let mut bytes = b"dsl 0\n// ".to_vec();
        bytes.extend_from_slice(before.as_bytes());
        bytes.extend_from_slice(bad);
        bytes.extend_from_slice(b"\n");
        let d = rs_dsl::parse_bytes(&bytes).unwrap_err();
        prop_assert_eq!(d.code, rs_dsl::Code::E1003);
    }

    // US-102 N-8: no panic on any text.
    #[test]
    fn us102_parse_never_panics_on_any_text(s in "\\PC{0,300}") {
        check_outcome(&s, rs_dsl::parse(&s))?;
        let with_header = format!("dsl 0\n{s}");
        check_outcome(&with_header, rs_dsl::parse(&with_header))?;
    }

    // US-102 N-8 D-5: random token soup after a valid header.
    #[test]
    fn us102_parse_never_panics_on_token_soup(s in soup()) {
        check_outcome(&s, rs_dsl::parse(&s))?;
    }

    // US-102 N-8 D-5: Nim and War with a few random edits.
    #[test]
    fn us102_mutated_examples_parse_or_fail_cleanly(s in mutated_example()) {
        check_outcome(&s, rs_dsl::parse(&s))?;
    }

    // US-102 D-5: equality ignores spans. Re-indenting with tabs or more
    // spaces moves every span but changes no trivia.
    #[test]
    fn us102_equality_ignores_spans(s in mutated_example(), indent in prop::sample::select(&["\t", "    ", " \t "][..])) {
        if let Ok(original) = rs_dsl::parse(&s) {
            let reindented: String = s
                .split('\n')
                .map(|l| {
                    let trimmed = l.trim_start_matches(' ');
                    if trimmed.len() == l.len() { l.to_owned() } else { format!("{indent}{trimmed}") }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let other = rs_dsl::parse(&reindented);
            prop_assert!(other.is_ok(), "re-indented file fails: {:?}\n{}", other.as_ref().err(), reindented);
            let other = other.unwrap();
            prop_assert_eq!(&other, &original);
            // ... and the JSON without spans is the same.
            let (mut a, mut b) = (to_json(&original), to_json(&other));
            strip_spans(&mut a);
            strip_spans(&mut b);
            prop_assert_eq!(a, b);
        }
    }

    // US-102 D-5: equality depends on trivia. A `//` comment line added
    // anywhere either makes the file invalid (between a doc comment or an
    // annotation and its item) or ends up in the AST.
    #[test]
    fn us102_equality_depends_on_comments(s in mutated_example(), at in any::<prop::sample::Index>()) {
        if let Ok(original) = rs_dsl::parse(&s) {
            let lines: Vec<&str> = s.split('\n').collect();
            let i = at.index(lines.len());
            let mut new_lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
            new_lines.insert(i, "// tester".to_owned());
            let changed = new_lines.join("\n");
            if let Ok(other) = rs_dsl::parse(&changed) {
                prop_assert_ne!(&other, &original, "a comment line was lost:\n{}", changed);
                prop_assert!(serde_json::to_string(&other).unwrap().contains("\" tester\""));
            }
        }
    }

    // US-102 D-5: a trailing comment added at the end of a line is kept.
    #[test]
    fn us102_trailing_comments_are_kept(s in mutated_example(), at in any::<prop::sample::Index>()) {
        if let Ok(original) = rs_dsl::parse(&s) {
            let lines: Vec<&str> = s.split('\n').collect();
            let i = at.index(lines.len());
            let line = lines[i];
            // Only code lines: a comment line would just get longer.
            if line.trim().is_empty() || line.trim_start().starts_with("//") {
                return Ok(());
            }
            let mut new_lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
            new_lines[i] = format!("{line}  // tail");
            let changed = new_lines.join("\n");
            if let Ok(other) = rs_dsl::parse(&changed) {
                prop_assert_ne!(&other, &original, "a trailing comment was lost on line {}:\n{}", i + 1, changed);
            }
        }
    }

    // US-102 D-5 section 3.1: CRLF is read as LF and a BOM is ignored;
    // the AST and every span are the same.
    #[test]
    fn us102_crlf_and_bom_change_nothing(s in mutated_example(), bom in any::<bool>()) {
        // Only LF files: a `\r` already in `s` would become a lone `\r`.
        let s = s.replace(['\r', '\u{feff}'], "");
        let mut crlf = s.replace('\n', "\r\n");
        if bom {
            crlf.insert(0, '\u{feff}');
        }
        let a = rs_dsl::parse(&s);
        let b = rs_dsl::parse(&crlf);
        match (a, b) {
            (Ok(a), Ok(b)) => {
                prop_assert_eq!(&a, &b);
                prop_assert_eq!(to_json(&a), to_json(&b), "spans differ with CRLF/BOM");
            }
            (Err(a), Err(b)) => {
                prop_assert_eq!(a.code, b.code);
                prop_assert!(a.span.same_place(&b.span), "LF {:?} vs CRLF {:?}", a.span, b.span);
            }
            (a, b) => prop_assert!(false, "LF gives {:?}, CRLF/BOM gives {:?}", a.err(), b.err()),
        }
    }

    // US-102 N-1: parsing is a function: same text, same AST and spans.
    #[test]
    fn us102_parse_is_deterministic(s in mutated_example()) {
        let a = rs_dsl::parse(&s).map(|p| to_json(&p)).map_err(|d| format!("{d:?}"));
        let b = rs_dsl::parse(&s).map(|p| to_json(&p)).map_err(|d| format!("{d:?}"));
        prop_assert_eq!(a, b);
    }
}
