//! US-102 D-7 D-9: every parser code of section 15.1 is reported with the
//! right location (lines and columns from 1, columns in Unicode scalar
//! values), a message and a help line; the code table of the crate is the
//! table of the spec.
//!
//! In the sources below `⟦` and `⟧` mark the expected span and are removed
//! before parsing; `⟦⟧` is an empty span. Many cases put non-ASCII text
//! before the error on the same line, so a column counted in bytes would be
//! wrong.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads docs/dsl-spec.md from the repository"
)]

mod common;

use rs_dsl::{Code, Span};

/// Removes the markers and returns the source and the marked span.
fn marked(src: &str) -> (String, Span) {
    let (mut line, mut col) = (1u32, 1u32);
    let mut start = None;
    let mut end = None;
    let mut out = String::new();
    for c in src.chars() {
        match c {
            '⟦' => start = Some((line, col)),
            '⟧' => end = Some((line, col)),
            '\n' => {
                out.push(c);
                line += 1;
                col = 1;
            }
            _ => {
                out.push(c);
                col += 1;
            }
        }
    }
    let (l, c) = start.expect("no ⟦ marker");
    let (el, ec) = end.expect("no ⟧ marker");
    (out, Span::new(l, c, el, ec))
}

/// A game section whose title holds non-ASCII text, then `rest` on the
/// title's line.
fn after_title(rest: &str) -> String {
    format!("dsl 0\n\ngame g {{\n  title: \"żółw\" {rest}\n}}\n")
}

fn cases() -> Vec<(Code, String)> {
    let long = "a".repeat(65);
    vec![
        (Code::E1001, "dsl ⟦2⟧\n\ngame g {\n".to_owned()),
        (Code::E1001, "// ąę\n\ndsl ⟦0.1⟧\n".to_owned()),
        (Code::E1002, "// ąę\n⟦game g {⟧\n}\n".to_owned()),
        (Code::E1002, "⟦⟧".to_owned()),
        (Code::E1003, after_title("⟦#⟧")),
        (Code::E1004, "dsl 0\n\ngame g {\n  title: ⟦\"żółw⟧\n}\n".to_owned()),
        (Code::E1005, "dsl 0\n\ngame g {\n  title: \"żó⟦\\q⟧\"\n}\n".to_owned()),
        (Code::E1006, after_title("⟦01x⟧")),
        (Code::E1006, after_title("⟦010⟧")),
        (Code::E1007, after_title("⟦9_007_199_254_740_992⟧")),
        (Code::E1008, after_title("⟦2.5e3⟧")),
        (Code::E1009, after_title("⟦trainCard⟧")),
        (Code::E1010, "dsl 0\n\nplayers {\n  count⟦⟧\n}\n".to_owned()),
        (Code::E1010, after_title("⟦}⟧")),
        (Code::E1010, "dsl 0\n\ninvariants ⟦{}⟧\n".to_owned()),
        (Code::E1011, "dsl 0\n\ngame g\n⟦{⟧\n  title: \"G\"\n}\n".to_owned()),
        (Code::E1012, "dsl 0\n\ninvariants {\n  invariant i: turns ⟦=⟧ 3\n}\n".to_owned()),
        (Code::E1013, after_title("⟦&&⟧")),
        (Code::E1013, after_title("⟦!⟧x")),
        (Code::E1014, after_title("⟦;⟧")),
        (
            Code::E1015,
            "dsl 0\n\nsetup {\n  if true {\n    shuffle d\n  }\n  ⟦else⟧ {\n    shuffle d\n  }\n}\n"
                .to_owned(),
        ),
        (
            Code::E1015,
            "dsl 0\n\nsetup {\n  if true {\n    shuffle d\n  } ⟦elif⟧ false {\n    shuffle d\n  }\n}\n"
                .to_owned(),
        ),
        (
            Code::E1016,
            "dsl 0\n\ninvariants {\n  invariant i: true and false ⟦or⟧ true\n}\n".to_owned(),
        ),
        (
            Code::E1017,
            "dsl 0\n\ninvariants {\n  invariant i: 1 < turns ⟦<⟧ 3\n}\n".to_owned(),
        ),
        (
            Code::E1018,
            "dsl 0\n\nzones {\n  zone ⟦end⟧ { visibility: public }\n}\n".to_owned(),
        ),
        (Code::E1019, after_title("⟦ręka⟧")),
        (Code::E1020, after_title("1⟦..⟧20")),
        (Code::E1021, after_title("2 ⟦%⟧ 3")),
        (
            Code::E1021,
            "dsl 0\n\ninvariants {\n  invariant i: turns >= ⟦55%⟧\n}\n".to_owned(),
        ),
        (
            Code::E1022,
            "dsl 0\n\nplayers {\n  count: 2\n}\n\n⟦game⟧ g {\n  title: \"G\"\n}\n".to_owned(),
        ),
        (
            Code::E1023,
            "dsl 0\n\nplayers {\n  count: 2\n}\n\n⟦players⟧ {\n  count: 3\n}\n".to_owned(),
        ),
        (Code::E1024, "dsl 0\n\n⟦rules⟧ {\n}\n".to_owned()),
        (
            Code::E1025,
            "dsl 0\n\ngame g {\n  title: \"ż\"\n  ⟦title⟧: \"ó\"\n}\n".to_owned(),
        ),
        (
            Code::E1026,
            "dsl 0\n\nzones {\n  zone z { ⟦colour⟧: public }\n}\n".to_owned(),
        ),
        (
            Code::E1027,
            "dsl 0\n\nzones {\n  ⟦zone z⟧ { ordered: true }\n}\n".to_owned(),
        ),
        (
            Code::E1028,
            "dsl 0\n\nactions {\n  action a {\n    effect {\n      shuffle d\n    }\n    ⟦require⟧ { true }\n  }\n}\n"
                .to_owned(),
        ),
        (
            Code::E1029,
            "dsl 0\n\nsetup {\n  ⟦@assume A1 \"żółw\"⟧\n\n  shuffle d\n}\n".to_owned(),
        ),
        (
            Code::E1029,
            "dsl 0\n\nsetup {\n  ⟦@assume A01 \"żółw\"⟧\n  shuffle d\n}\n".to_owned(),
        ),
        (
            Code::E1030,
            "dsl 0\n\nsetup {\n  ⟦@note⟧ A1 \"x\"\n  shuffle d\n}\n".to_owned(),
        ),
        (
            Code::E1031,
            "dsl 0\n\n⟦/// Doc.⟧\nplayers {\n  count: 2\n}\n".to_owned(),
        ),
        (Code::E1031, "// ą\n⟦/// Doc.⟧\ndsl 0\n".to_owned()),
        (Code::E1032, after_title("⟦/*⟧ c */")),
        (
            Code::E1033,
            "dsl 0\n\nsetup {\n  let x = 1 + ⟦roll⟧ 1 to 6\n}\n".to_owned(),
        ),
        (
            Code::E1034,
            "dsl 0\n\nactions {\n  action a⟦()⟧ {\n    effect {\n      shuffle d\n    }\n  }\n}\n"
                .to_owned(),
        ),
        (Code::E1035, after_title("⟦title⟧: \"x\"")),
        (Code::E1035, "dsl 0 ⟦game⟧\n".to_owned()),
        (
            Code::E1036,
            "dsl 0\n\ninvariants {\n  invariant i: ⟦\"żółw\"⟧ == 1\n}\n".to_owned(),
        ),
        (Code::E1037, after_title(&format!("⟦{long}⟧"))),
        (
            Code::E1038,
            format!(
                "dsl 0\n\ninvariants {{\n  invariant i: {}⟦1⟧{}\n}}\n",
                // The section is level 1 and each `(` one more: the last
                // `(` opens level MAX_DEPTH + 1, reported at what follows it.
                "(".repeat(rs_dsl::MAX_DEPTH as usize),
                ")".repeat(80)
            ),
        ),
        // US-104: a construct of US-207 that this parser does not read yet.
        (
            Code::E1042,
            "dsl 0\n\ncomponents {\n  ⟦table⟧ t(a: bool): int 0 to 1 {\n    false: 0\n    true: 1\n  }\n}\n"
                .to_owned(),
        ),
    ]
}

// US-102 D-7 D-9: each case gives its code at the marked span, with a
// message and a help line.
#[test]
fn every_parser_code_is_reported_with_its_span_and_help() {
    let mut failures = Vec::new();
    for (code, src) in cases() {
        let (text, span) = marked(&src);
        match rs_dsl::parse(&text) {
            Ok(_) => failures.push(format!("{code}: parsed without error:\n{text}")),
            Err(d) => {
                if d.code != code || !d.span.same_place(&span) {
                    failures.push(format!(
                        "{code} at {}:{}-{}:{} expected, got {} at {}:{}-{}:{} ({})\n{text}",
                        span.line,
                        span.column,
                        span.end_line,
                        span.end_column,
                        d.code,
                        d.span.line,
                        d.span.column,
                        d.span.end_line,
                        d.span.end_column,
                        d.message
                    ));
                }
                if d.message.is_empty()
                    || d.message.ends_with('.')
                    || d.message.starts_with(|c: char| c.is_uppercase())
                {
                    failures.push(format!("{code}: message `{}` breaks section 15", d.message));
                }
                if d.help.as_deref().is_none_or(str::is_empty) {
                    failures.push(format!("{code}: no help line"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// US-102 D-7: the cases above cover every code of the crate.
#[test]
fn the_span_cases_cover_every_parser_code() {
    let covered: std::collections::BTreeSet<Code> = cases().into_iter().map(|(c, _)| c).collect();
    let missing: Vec<Code> = Code::ALL
        .iter()
        .copied()
        .filter(|c| !covered.contains(c) && *c != Code::E1003)
        .collect();
    assert!(missing.is_empty(), "no span case for {missing:?}");
    assert!(covered.contains(&Code::E1003));
}

// US-102 D-7: invalid UTF-8 is E1003 at the first invalid byte, the column
// counted in characters of the valid text before it.
#[test]
fn invalid_utf8_is_reported_at_the_first_invalid_byte() {
    let d = rs_dsl::parse_bytes(b"dsl 0\n// \xc5\xbc\xc3\xb3\xff\n").unwrap_err();
    assert_eq!(d.code, Code::E1003);
    assert!(d.span.same_place(&Span::new(2, 6, 2, 7)), "{d:?}");
    assert!(d.help.is_some());
}

// US-102 D-9: after E1001 and E1002 the parser reads nothing else, so a file
// in an unknown grammar gets one clear message, not a cascade.
#[test]
fn unknown_version_stops_the_parser() {
    for (src, code) in [
        ("dsl 1\n\n/* a later grammar */ x := 0.5;\n", Code::E1001),
        ("rules {\n  x = 0.5;\n}\n", Code::E1002),
        ("\u{feff}dsl 2\r\n", Code::E1001),
    ] {
        let d = rs_dsl::parse(src).unwrap_err();
        assert_eq!(d.code, code, "{src:?}: {d}");
        assert!(d.code.stops_the_parser());
    }
    let d = rs_dsl::parse("dsl 1\n").unwrap_err();
    assert_eq!(d.message, "unsupported DSL version `1`");
    assert_eq!(
        d.help.as_deref(),
        Some("change the header to `dsl 0` or upgrade rulesmith")
    );
    assert_eq!(
        d.label.as_deref(),
        Some("this rulesmith reads DSL version 0")
    );
}

/// The rows of the table in section 15.1: (code, meaning).
fn spec_table() -> Vec<(String, String)> {
    let spec = common::read("docs/dsl-spec.md");
    let start = spec
        .find("### 15.1 ")
        .expect("docs/dsl-spec.md has section 15.1");
    let end = spec[start..]
        .find("### 15.2 ")
        .map_or(spec.len(), |e| start + e);
    spec[start..end]
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.split(" | ").collect();
            let code = cells.first()?.strip_prefix("| `")?.strip_suffix('`')?;
            Some((code.to_owned(), cells.get(1)?.replace("\\|", "|")))
        })
        .collect()
}

/// Parser codes of section 15.1 for the constructs of US-207, which rs-dsl
/// reads (and reports) from US-208 on.
const US208_CODES: [&str; 3] = ["E1039", "E1040", "E1041"];

// US-102 D-7: the codes of the crate are exactly the codes of section 15.1,
// with the same meanings, so a new code reaches the spec in the same branch;
// only the codes of US-208 are not in the crate yet.
#[test]
fn codes_are_the_table_of_section_15_1() {
    let mut table = spec_table();
    for code in US208_CODES {
        assert!(table.iter().any(|(c, _)| c == code), "{code} not in 15.1");
    }
    table.retain(|(c, _)| !US208_CODES.contains(&c.as_str()));
    let mine: Vec<(String, String)> = Code::ALL
        .iter()
        .map(|c| (c.as_str().to_owned(), c.meaning().to_owned()))
        .collect();
    assert_eq!(mine, table);
}

// US-102 D-5: every keyword of section 3.7 is reserved (E1018 as a name),
// including the five that US-207 added for constructs of US-208.
#[test]
fn every_keyword_of_section_3_7_is_reserved() {
    let spec = common::read("docs/dsl-spec.md");
    let start = spec.find("**Keywords** are reserved").expect("section 3.7");
    let block = spec[start..]
        .split("```text\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .expect("the keyword block");
    let words: Vec<&str> = block.split_whitespace().collect();
    assert!(words.len() >= 64, "{words:?}");
    for word in words {
        let src = format!("dsl 0\n\nzones {{\n  zone {word} {{ visibility: public }}\n}}\n");
        let d = rs_dsl::parse(&src).unwrap_err();
        assert_eq!(d.code, Code::E1018, "`{word}`: {d}");
    }
}
