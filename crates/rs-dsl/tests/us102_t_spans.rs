//! US-102 D-5 (tester): spans are exact. Lines and columns from 1, columns
//! in Unicode scalar values, end exclusive (section 1, section 13.1),
//! with multi-byte characters, emoji, combining characters, tabs, CRLF, a
//! BOM and files without a final newline.

mod tester_common;

use serde_json::Value;
use tester_common::*;

fn span_of(v: &Value) -> Option<[u64; 4]> {
    let s = v.get("span")?;
    let g = |f: &str| s.get(f).and_then(Value::as_u64);
    Some([g("line")?, g("column")?, g("end_line")?, g("end_column")?])
}

fn text_of(source: &str, s: [u64; 4]) -> String {
    span_text(source, s[0], s[1], s[2], s[3])
        .unwrap_or_else(|| panic!("span {s:?} does not fit in the source"))
}

const DECL_KEYWORDS: &[(&str, &str)] = &[
    ("param", "param"),
    ("enum", "enum"),
    ("token", "token"),
    ("card", "card"),
    ("counter", "counter"),
    ("graph", "graph"),
    ("node_type", "node"),
    ("edge_type", "edge"),
    ("grid", "grid"),
    ("zone", "zone"),
    ("step", "step"),
    ("action", "action"),
    ("trigger", "trigger"),
    ("condition", "condition"),
    ("invariant", "invariant"),
    ("goal", "goal"),
    ("move", "move"),
    ("deal", "deal"),
    ("shuffle", "shuffle"),
    ("let", "let"),
    ("let_roll", "let"),
    ("if", "if"),
    ("for", "for"),
];

/// Checks every span of the AST of `source` against the text it covers.
fn check_spans(source: &str) -> usize {
    let v = to_json(&parse_ok(source));
    let mut checked = 0;
    fn walk(source: &str, v: &Value, path: &str, parent: Option<[u64; 4]>, checked: &mut usize) {
        match v {
            Value::Object(map) => {
                let own = span_of(v);
                if let Some(s) = own {
                    *checked += 1;
                    let text = text_of(source, s);
                    let first = text.chars().next();
                    let last = text.chars().last();
                    assert!(
                        first.is_some_and(|c| !c.is_whitespace())
                            && last.is_some_and(|c| !c.is_whitespace()),
                        "{path}: span {s:?} covers {text:?}, which is empty or starts/ends with whitespace"
                    );
                    if let Some(p) = parent {
                        assert!(
                            (p[0], p[1]) <= (s[0], s[1]) && (s[2], s[3]) <= (p[2], p[3]),
                            "{path}: span {s:?} is not inside its parent {p:?}"
                        );
                    }
                    let node = map.get("node").and_then(Value::as_str);
                    let child = |k: &str| map.get(k).and_then(span_of);
                    match node {
                        Some("name") => assert_eq!(text, map["name"].as_str().unwrap(), "{path}"),
                        Some("int") => assert_eq!(
                            text.replace('_', ""),
                            map["value"].to_string(),
                            "{path}: int literal span"
                        ),
                        Some("bool") => assert_eq!(text, map["value"].to_string(), "{path}"),
                        Some("paren") => assert!(
                            text.starts_with('(') && text.ends_with(')'),
                            "{path}: {text:?}"
                        ),
                        Some("call") => assert!(
                            text.starts_with(map["callee"].as_str().unwrap())
                                && text.ends_with(')'),
                            "{path}: call span {text:?}"
                        ),
                        Some("comprehension") => assert!(
                            text.starts_with(map["callee"].as_str().unwrap())
                                && text.ends_with(')'),
                            "{path}: comprehension span {text:?}"
                        ),
                        Some("unary") => assert!(
                            text.starts_with(map["op"].as_str().unwrap()),
                            "{path}: {text:?}"
                        ),
                        Some("binary") => {
                            let (l, r) = (child("left").unwrap(), child("right").unwrap());
                            assert_eq!(
                                (s[0], s[1]),
                                (l[0], l[1]),
                                "{path}: binary starts where its left operand does"
                            );
                            assert_eq!(
                                (s[2], s[3]),
                                (r[2], r[3]),
                                "{path}: binary ends where its right operand does"
                            );
                        }
                        Some("in_range") => {
                            let (l, r) = (child("value").unwrap(), child("max").unwrap());
                            assert_eq!((s[0], s[1]), (l[0], l[1]), "{path}");
                            assert_eq!((s[2], s[3]), (r[2], r[3]), "{path}");
                        }
                        Some("attr") => {
                            let o = child("object").unwrap();
                            assert_eq!((s[0], s[1]), (o[0], o[1]), "{path}");
                            assert!(
                                text.ends_with(map["attr"].as_str().unwrap()),
                                "{path}: {text:?}"
                            );
                        }
                        Some("edge") => assert!(
                            text.starts_with(map["name"].as_str().unwrap()),
                            "{path}: {text:?}"
                        ),
                        Some("assign") => assert!(
                            text.starts_with(map["target"]["name"].as_str().unwrap()),
                            "{path}: {text:?}"
                        ),
                        Some(n) => {
                            if let Some((_, kw)) = DECL_KEYWORDS.iter().find(|(k, _)| *k == n) {
                                assert!(
                                    text.starts_with(kw)
                                        && !text[kw.len()..].starts_with(|c: char| c
                                            .is_ascii_alphanumeric()
                                            || c == '_'),
                                    "{path}: `{n}` span should start at its keyword `{kw}`, covers {text:?}"
                                );
                            }
                        }
                        None => {}
                    }
                    if matches!(
                        node,
                        Some(
                            "if" | "for"
                                | "zone"
                                | "enum"
                                | "token"
                                | "card"
                                | "graph"
                                | "node_type"
                                | "edge_type"
                                | "grid"
                                | "step"
                                | "action"
                                | "trigger"
                                | "condition"
                        )
                    ) {
                        assert!(
                            text.ends_with('}'),
                            "{path}: a block declaration ends at its `}}`, covers {text:?}"
                        );
                    }
                }
                for (k, x) in map {
                    if k != "span" {
                        // `@assume` lines stand above their item, outside its span.
                        let p = if k == "assume" { None } else { own.or(parent) };
                        walk(source, x, &format!("{path}/{k}"), p, checked);
                    }
                }
            }
            Value::Array(items) => {
                for (i, x) in items.iter().enumerate() {
                    walk(source, x, &format!("{path}/{i}"), parent, checked);
                }
            }
            _ => {}
        }
    }
    walk(source, &v, "", None, &mut checked);
    // Section 13.1: game, players, turn and scoring sections run from their
    // keyword to the closing `}`.
    for (key, kw) in [
        ("game", "game"),
        ("players", "players"),
        ("turn", "turn"),
        ("scoring", "scoring"),
    ] {
        if let Some(s) = span_of(&v[key]) {
            let text = text_of(source, s);
            assert!(
                text.starts_with(kw) && text.ends_with('}'),
                "section `{key}` span covers {text:?}"
            );
        }
    }
    checked
}

// US-102 D-5: every span of Nim, War and a file with every construct.
#[test]
fn us102_spans_cover_exactly_their_text() {
    for src in [nim(), war(), SMALL, EVERYTHING] {
        let n = check_spans(src);
        assert!(n > 50 || src == SMALL, "only {n} spans checked");
    }
}

/// Variants of a file that move columns around without changing meaning.
fn variants(src: &str) -> Vec<(&'static str, String)> {
    vec![
        ("tabs", src.replace("  ", "\t")),
        ("tab + spaces", src.replace("\n  ", "\n \t ")),
        ("crlf", src.replace('\n', "\r\n")),
        ("bom", format!("\u{feff}{src}")),
        ("no final newline", src.trim_end_matches('\n').to_owned()),
        (
            "bom crlf no final newline",
            format!(
                "\u{feff}{}",
                src.trim_end_matches('\n').replace('\n', "\r\n")
            ),
        ),
    ]
}

// US-102 D-5 section 3.1: tabs, CRLF, BOM, no final newline.
#[test]
fn us102_spans_exact_with_tabs_crlf_bom_and_no_final_newline() {
    for src in [nim(), war(), EVERYTHING] {
        let base = to_json(&parse_ok(src));
        for (what, v) in variants(src) {
            let n = check_spans(&v);
            assert!(n > 50, "{what}: only {n} spans");
            let program = parse_ok(&v);
            let mut a = to_json(&program);
            let mut b = base.clone();
            if !what.starts_with("tab") {
                // Same lines and columns as the LF file.
                assert_eq!(a, b, "{what}: spans differ from the LF file");
            }
            strip_spans(&mut a);
            strip_spans(&mut b);
            assert_eq!(a, b, "{what}: AST differs");
        }
    }
}

/// A Nim line with non-ASCII text in its string and its comment.
fn nim_with(title: &str) -> String {
    nim().replace(
        "  title: \"Nim\"\n",
        &format!("  title: \"{title}\"  // {title}\n"),
    )
}

// US-102 D-5: columns count Unicode scalar values, not bytes and not
// grapheme clusters, in error spans.
#[test]
fn us102_error_columns_count_scalar_values() {
    // (title text, its length in scalar values)
    let cases = [
        ("Nim", 3),
        ("Żółć", 4),
        ("🎲🎲", 2),
        // `e` + combining acute: one grapheme, two scalar values.
        ("e\u{301}e\u{301}", 4),
        // ZWJ family emoji: one grapheme, five scalar values.
        ("👩\u{200d}👩\u{200d}👧", 5),
        ("\t", 1),
    ];
    for (title, len) in cases {
        // `title: "<t>" x` is E1035, more than one item on a line; `x` is at
        // column 3 + len("title: \"") + len + len("\" ") = 13 + len.
        let src = nim().replace("  title: \"Nim\"\n", &format!("  title: \"{title}\" x\n"));
        let d = parse_err(&src);
        assert_eq!(d.code, rs_dsl::Code::E1035, "{title:?}: {d:?}");
        let col = 13 + len;
        assert_eq!((d.span.line, d.span.column), (7, col), "{title:?}: {d:?}");
        assert_eq!(
            d.span.end_column,
            col + 1,
            "{title:?}: `x` is one column wide: {d:?}"
        );
        // Same with CRLF and a BOM.
        let crlf = format!("\u{feff}{}", src.replace('\n', "\r\n"));
        let d2 = parse_err(&crlf);
        assert_eq!(d2.code, rs_dsl::Code::E1035);
        assert!(
            d2.span.same_place(&d.span),
            "{title:?}: CRLF+BOM {d2:?} vs LF {d:?}"
        );
    }
}

// US-102 D-5: spans of `@assume` entries end after the closing quote,
// counted in scalar values.
#[test]
fn us102_assume_span_counts_scalar_values() {
    for (text, len) in [
        ("plain", 5),
        ("Żółć 🎲 e\u{301}", 9),
        ("tab\there", 8),
        ("\\\"q\\\"", 5),
    ] {
        let line = format!("    @assume A1 \"{text}\"");
        let src = nim().replace(
            "    @assume A1 \"A player may not pass. The rules never mention passing.\"",
            &line,
        );
        let v = to_json(&parse_ok(&src));
        let entry = &v["turn"]["steps"][0]["property_trivia"]["choose"]["assume"][0];
        let s = span_of(entry).expect("an @assume entry has a span");
        // 4 spaces, `@assume A1 "` is 12 columns, then the text, then `"`.
        assert_eq!(s, [61, 5, 61, 5 + 12 + len + 1], "{text:?}: {entry}");
    }
}

// US-102 D-5 D-9: an unknown version points at the value, also after a
// BOM, comments, tabs and CRLF.
#[test]
fn us102_e1001_points_at_the_version() {
    let cases: &[(&str, (u32, u32, u32))] = &[
        ("dsl 1\n", (1, 5, 6)),
        ("dsl 01\n", (1, 5, 7)),
        ("dsl 0.1\n", (1, 5, 8)),
        ("dsl x\n", (1, 5, 6)),
        ("dsl 12345678901234567890\n", (1, 5, 25)),
        ("\u{feff}dsl 1\n", (1, 5, 6)),
        ("// Żółć 🎲\r\n\r\ndsl\t2\r\n", (3, 5, 6)),
        ("   \t\n  dsl   7  // x\n", (2, 9, 10)),
    ];
    for (src, (line, col, end)) in cases {
        let d = parse_err(src);
        assert_eq!(d.code, rs_dsl::Code::E1001, "{src:?}: {d:?}");
        assert_eq!(
            (d.span.line, d.span.column, d.span.end_column),
            (*line, *col, *end),
            "{src:?}: {d:?}"
        );
        assert!(
            d.help.as_deref().is_some_and(|h| h.contains("dsl 0")),
            "{src:?}: help names `dsl 0`: {d:?}"
        );
    }
}

// US-102 D-5: a non-ASCII name (E1019) is marked whole, in scalar values.
#[test]
fn us102_non_ascii_name_span() {
    for (name, len) in [("ręka", 4), ("hand_ż", 6), ("żółw", 4)] {
        let src = nim().replace("zone taken {", &format!("zone {name} {{"));
        let d = parse_err(&src);
        assert_eq!(d.code, rs_dsl::Code::E1019, "{name}: {d:?}");
        assert_eq!(
            (d.span.column, d.span.end_column),
            (8, 8 + len),
            "{name}: {d:?}"
        );
    }
}

// US-102 D-5: the title keeps its exact text, emoji and combining
// characters included; a comment after it is kept verbatim.
#[test]
fn us102_non_ascii_strings_and_comments_are_verbatim() {
    let title = "Żółć 🎲 e\u{301} 👩\u{200d}👧 \u{feff}";
    let src = nim_with(title);
    let v = to_json(&parse_ok(&src));
    assert_eq!(v["game"]["title"], title);
    assert_eq!(
        v["game"]["property_trivia"]["title"]["trailing_comment"],
        format!(" {title}")
    );
}

// US-102 D-5: a file without a final newline parses; an error at the end
// of such a file points inside it.
#[test]
fn us102_no_final_newline() {
    let src = nim().trim_end_matches('\n');
    assert_eq!(parse_ok(src), parse_ok(nim()));
    // Missing closing brace at the very end.
    let cut = src.strip_suffix('}').unwrap();
    let d = parse_err(cut);
    check_diagnostic_shape(cut, &d).unwrap();
    let d = parse_err("dsl 0\n\ngame g {");
    check_diagnostic_shape("dsl 0\n\ngame g {", &d).unwrap();
    // An unterminated string at the end of the file is E1004.
    let src2 = "dsl 0\n\ngame g {\n  title: \"abc";
    let d = parse_err(src2);
    assert_eq!(d.code, rs_dsl::Code::E1004, "{d:?}");
    check_diagnostic_shape(src2, &d).unwrap();
    assert!(d.span.line == 4 && d.span.column >= 10, "{d:?}");
}

// US-102 D-5: E1004 in a CRLF file is the same as in the LF file: the
// `\r` is not part of the string.
#[test]
fn us102_unterminated_string_crlf() {
    let lf = "dsl 0\n\ngame g {\n  title: \"abc\n}\n";
    let crlf = lf.replace('\n', "\r\n");
    let (a, b) = (parse_err(lf), parse_err(&crlf));
    assert_eq!(a.code, rs_dsl::Code::E1004);
    assert_eq!(b.code, rs_dsl::Code::E1004);
    assert!(a.span.same_place(&b.span), "LF {a:?} vs CRLF {b:?}");
}

// US-102 D-5: a lone `\r` (old Mac line end) is not a line end; it is not
// whitespace either, so outside a comment or string it is an error with a
// span on its line.
#[test]
fn us102_lone_carriage_return() {
    let src = "dsl 0\r\rgame g {\n  title: \"G\"\n}\n";
    let d = parse_err(src);
    check_diagnostic_shape(src, &d).unwrap();
    assert_eq!(d.span.line, 1, "{d:?}");
}

// US-102 D-5: a BOM in the middle of the file is not ignored (only at
// the start, section 3.1).
#[test]
fn us102_bom_only_at_the_start() {
    let src = nim().replace("players {", "\u{feff}players {");
    let d = parse_err(&src);
    check_diagnostic_shape(&src, &d).unwrap();
    assert_eq!((d.span.line, d.span.column), (24, 1), "{d:?}");
    // Two BOMs: only the first one is ignored.
    let two = format!("\u{feff}\u{feff}{}", nim());
    let d = parse_err(&two);
    assert_eq!(
        d.code,
        rs_dsl::Code::E1002,
        "the second BOM is not the header: {d:?}"
    );
}
