//! US-102 D-5 D-9 N-8 (tester): boundary values. Integer literals at
//! 2^53 - 1 and 2^53, names of 64 and 65 characters, nesting of 64 and 65
//! levels, very long lines and files, empty files and the header alone.
//! Deep files are also parsed on a thread with a 1 MiB stack, the size of
//! the main thread on Windows.

mod tester_common;

use rs_dsl::{Code, Program};
use serde_json::{Value, json};
use tester_common::*;

fn code(src: &str) -> Code {
    parse_err(src).code
}

fn invariant_expr(src: &str) -> Value {
    let v = to_json(&parse_ok(src));
    v["invariants"][0]["expr"].clone()
}

// ---------------------------------------------------------------- integers

// US-102 D-4 D-5: 2^53 - 1 is the largest literal and is exact in JSON.
#[test]
fn us102_largest_integer_literal() {
    for lit in [
        "9007199254740991",
        "9_007_199_254_740_991",
        "9_0_0_7_1_9_9_2_5_4_7_4_0_9_9_1",
    ] {
        let e = invariant_expr(&invariant(&format!("{lit} > 0")));
        assert_eq!(e["left"]["node"], "int");
        assert_eq!(
            e["left"]["value"],
            json!(9_007_199_254_740_991_u64),
            "{lit}"
        );
    }
    // The JSON text holds the exact digits.
    let text = serde_json::to_string(&parse_ok(&invariant("9007199254740991 > 0"))).unwrap();
    assert!(text.contains("9007199254740991"));
}

// US-102 D-4 D-5: 2^53 and anything larger is E1007, never a wrap, a
// panic or another code.
#[test]
fn us102_integer_literal_too_large() {
    for lit in [
        "9007199254740992",
        "9_007_199_254_740_992",
        "18446744073709551615",
        "18446744073709551616",
        "99999999999999999999999999999999999999999999999999",
        &"9".repeat(10_000),
    ] {
        let d = parse_err(&invariant(&format!("{lit} > 0")));
        assert_eq!(d.code, Code::E1007, "{lit}: {d:?}");
        assert_eq!(d.span.line, 4);
        assert_eq!(d.span.column, 16, "{d:?}");
        let len = u32::try_from(lit.chars().count()).unwrap();
        assert_eq!(
            d.span.end_column,
            16 + len,
            "the whole literal is marked: {d:?}"
        );
    }
}

// US-102 D-4 D-5: negative numbers are unary minus on a literal, down to
// -(2^53 - 1); in params too (section 4.2 signed_int).
#[test]
fn us102_negative_literals() {
    let e = invariant_expr(&invariant("-9007199254740991 < 0"));
    assert_eq!(e["left"]["node"], "unary");
    assert_eq!(e["left"]["op"], "-");
    assert_eq!(
        e["left"]["operand"]["value"],
        json!(9_007_199_254_740_991_u64)
    );
    assert_eq!(code(&invariant("-9007199254740992 < 0")), Code::E1007);
    let src = "dsl 0\n\nparams {\n  param p: int -9007199254740991 to 9007199254740991 = -9007199254740991\n}\n";
    let v = to_json(&parse_ok(src));
    assert!(schema_errors(&v).is_empty(), "{:?}", schema_errors(&v));
    let p = &v["params"][0];
    assert_eq!(p["type"]["min"]["node"], "unary");
    assert_eq!(p["type"]["max"]["value"], json!(9_007_199_254_740_991_u64));
    let src = "dsl 0\n\nparams {\n  param p: int 0 to 9007199254740992 = 0\n}\n";
    assert_eq!(code(src), Code::E1007);
}

// US-102 D-5: section 3.8 integer forms.
#[test]
fn us102_integer_literal_forms() {
    for (lit, expected) in [
        ("0", Ok(0_u64)),
        ("10_000", Ok(10_000)),
        ("1_2_3", Ok(123)),
        ("00", Err(Code::E1006)),
        ("010", Err(Code::E1006)),
        ("0_1", Err(Code::E1006)),
        ("1_", Err(Code::E1006)),
        ("1__0", Err(Code::E1006)),
        ("3abc", Err(Code::E1006)),
        ("1e", Err(Code::E1006)),
        ("1e-3", Err(Code::E1006)),
        ("0.5", Err(Code::E1008)),
        ("1e3", Err(Code::E1008)),
        ("1E3", Err(Code::E1008)),
        ("2.5e3", Err(Code::E1008)),
        ("1..20", Err(Code::E1020)),
        ("55%", Err(Code::E1021)),
        ("3pp", Err(Code::E1021)),
    ] {
        let src = invariant(&format!("{lit} >= 0"));
        match (rs_dsl::parse(&src), expected) {
            (Ok(p), Ok(v)) => {
                let j = to_json(&p);
                assert_eq!(
                    j["invariants"][0]["expr"]["left"]["value"],
                    json!(v),
                    "{lit}"
                );
            }
            (Err(d), Err(c)) => assert_eq!(d.code, c, "{lit}: {d:?}"),
            (got, want) => panic!("{lit}: got {got:?}, want {want:?}"),
        }
    }
}

// US-102 D-5 D-10: goal values have the same limit.
#[test]
fn us102_goal_values_limit() {
    let goal = |v: &str| format!("dsl 0\n\ngoals {{\n  goal g: win_rate(seat: 1) >= {v}\n}}\n");
    let v = to_json(&parse_ok(&goal("9007199254740991%")));
    assert_eq!(
        v["goals"][0]["value"],
        json!({"value": 9_007_199_254_740_991_u64, "unit": "percent", "span": v["goals"][0]["value"]["span"]})
    );
    let v = to_json(&parse_ok(&goal("-9007199254740991pp")));
    assert_eq!(
        v["goals"][0]["value"]["value"],
        json!(-9_007_199_254_740_991_i64)
    );
    assert_eq!(v["goals"][0]["value"]["unit"], "pp");
    for big in [
        "9007199254740992%",
        "9007199254740992pp",
        "9007199254740992",
        "-9007199254740992",
    ] {
        assert_eq!(code(&goal(big)), Code::E1007, "{big}");
    }
}

// US-102 D-5: player counts, which are u64 in the AST, have the same limit.
#[test]
fn us102_player_count_limit() {
    let players = |c: &str| format!("dsl 0\n\nplayers {{\n  count: {c}\n}}\n");
    let v = to_json(&parse_ok(&players("9007199254740991")));
    assert_eq!(v["players"]["max"], json!(9_007_199_254_740_991_u64));
    assert!(schema_errors(&v).is_empty());
    assert_eq!(code(&players("18446744073709551616")), Code::E1007);
    assert_eq!(code(&players("9007199254740992")), Code::E1007);
    // `count: 0` and `count: 5 to 2` are syntactically fine (E2029 is the
    // validator's) and must still satisfy the schema.
    for c in ["0", "5 to 2", "0 to 0"] {
        let v = to_json(&parse_ok(&players(c)));
        assert!(schema_errors(&v).is_empty(), "{c}: {:?}", schema_errors(&v));
    }
}

// ------------------------------------------------------------------- names

// US-102 D-5: a name of exactly 64 characters is fine, 65 is E1037 and the
// whole name is marked.
#[test]
fn us102_name_length_64_and_65() {
    let n64 = format!("a{}", "b_".repeat(31)) + "z";
    assert_eq!(n64.len(), 64);
    let n65 = format!("{n64}x");
    let zone = |n: &str| format!("dsl 0\n\nzones {{\n  zone {n} {{ visibility: public }}\n}}\n");
    let v = to_json(&parse_ok(&zone(&n64)));
    assert_eq!(v["zones"][0]["name"], json!(n64));
    assert!(schema_errors(&v).is_empty(), "{:?}", schema_errors(&v));
    let d = parse_err(&zone(&n65));
    assert_eq!(d.code, Code::E1037, "{d:?}");
    assert_eq!(
        (d.span.line, d.span.column, d.span.end_column),
        (4, 8, 8 + 65),
        "{d:?}"
    );
    // In every name position: a reference in an expression, a param, a
    // call, an attribute, a local, a metric, an enum value.
    for src in [
        invariant(&format!("{n65} == 1")),
        invariant(&format!("count({n65}) == 1")),
        invariant(&format!("top(z).{n65} == 1")),
        format!("dsl 0\n\nparams {{\n  param {n65}: bool = true\n}}\n"),
        format!("dsl 0\n\ncomponents {{\n  enum e {{ a, {n65} }}\n}}\n"),
        format!("dsl 0\n\nsetup {{\n  let {n65} = 1\n}}\n"),
        format!("dsl 0\n\ngoals {{\n  goal g: {n65} >= 1\n}}\n"),
        format!("dsl 0\n\ngame {n65} {{\n  title: \"t\"\n}}\n"),
    ] {
        assert_eq!(code(&src), Code::E1037, "{src}");
        let ok = src.replace(&n65, &n64);
        let v = to_json(&parse_ok(&ok));
        assert!(
            schema_errors(&v).is_empty(),
            "{ok}: {:?}",
            schema_errors(&v)
        );
    }
}

// US-102 D-5 N-8: a very long name is one E1037, not a slow or quadratic
// path.
#[test]
fn us102_huge_name() {
    let n = "a".repeat(1_000_000);
    let d = parse_err(&invariant(&format!("{n} == 1")));
    assert_eq!(d.code, Code::E1037);
}

// US-102 D-5: names that break section 3.6.
#[test]
fn us102_bad_names() {
    let zone = |n: &str| format!("dsl 0\n\nzones {{\n  zone {n} {{ visibility: public }}\n}}\n");
    for (n, c) in [
        ("trainCard", Code::E1009),
        ("_x", Code::E1009),
        ("Hand", Code::E1009),
        ("ręka", Code::E1019),
        ("move", Code::E1018),
        ("players", Code::E1018),
        ("int", Code::E1018),
    ] {
        let d = parse_err(&zone(n));
        assert_eq!(d.code, c, "{n}: {d:?}");
        assert!(d.help.is_some(), "{n}: a help line: {d:?}");
    }
    // E1009 help gives the snake_case form (section 3.6).
    let d = parse_err(&zone("trainCard"));
    assert!(d.help.unwrap().contains("train_card"));
}

// ------------------------------------------------------------------ depth

// US-102 D-5 N-8: MAX_DEPTH (20) levels are allowed, one more is E1038
// (section 4.4), for every construct that counts a level. The section block
// is level 1 and each of the `n` nested constructs one more, so
// `n` = MAX_DEPTH - 1 is exactly MAX_DEPTH levels. (Changed in the fix round
// of US-102: the limit went from 64 to 20, see section 4.4.)
#[test]
fn us102_depth_max_ok_max_plus_one_is_e1038() {
    let max = rs_dsl::MAX_DEPTH as usize;
    let mut wrong = Vec::new();
    for (what, src) in deep_expressions(max - 1) {
        if let Err(d) = rs_dsl::parse(&src) {
            wrong.push(format!(
                "{what}: {max} levels rejected with {:?} at {}:{}",
                d.code, d.span.line, d.span.column
            ));
        }
    }
    for (what, src) in deep_expressions(max) {
        match rs_dsl::parse(&src) {
            Err(d) if d.code == Code::E1038 => check_diagnostic_shape(&src, &d).unwrap(),
            other => wrong.push(format!("{what}: {} levels gave {:?}", max + 1, other.err())),
        }
    }
    for (what, src) in deep_expressions(1000) {
        assert_eq!(parse_err(&src).code, Code::E1038, "{what}");
    }
    assert_eq!(rs_dsl::MAX_DEPTH, 20);
    assert!(
        wrong.is_empty(),
        "nesting limit off the spec:\n{}",
        wrong.join("\n")
    );
}

// US-102 D-5: one level below the limit is accepted in any reading of
// section 4.4, and its AST satisfies the schema.
#[test]
fn us102_depth_below_max_is_accepted() {
    for (what, src) in deep_expressions(rs_dsl::MAX_DEPTH as usize - 2) {
        let p = rs_dsl::parse(&src).unwrap_or_else(|d| panic!("{what}: {d:?}"));
        let v = to_json(&p);
        assert!(
            schema_errors(&v).is_empty(),
            "{what}: {:?}",
            schema_errors(&v)
        );
    }
}

// US-102 D-5: the AST of the deepest allowed files reads back from its JSON
// with serde_json (section 13.1: no file can make a reader of the AST run
// out of stack). serde_json's default recursion limit is 128 levels of
// JSON, so this fails if one DSL level costs more than two JSON levels.
#[test]
fn us102_deepest_ast_reads_back_from_json() {
    let mut failures = Vec::new();
    for (what, src) in deep_expressions(rs_dsl::MAX_DEPTH as usize - 1) {
        let Ok(program) = rs_dsl::parse(&src) else {
            continue;
        };
        let text = serde_json::to_string(&program).unwrap();
        match serde_json::from_str::<Program>(&text) {
            Ok(back) => assert_eq!(back, program, "{what}"),
            Err(e) => failures.push(format!("{what}: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "the AST of a valid file does not read back from its own JSON:\n{}",
        failures.join("\n")
    );
}

// US-102 N-8: the real examples need far less than 1 MiB.
#[test]
fn us102_examples_fit_in_256kib_stack() {
    on_stack(256 * 1024, || {
        for src in [nim(), war(), EVERYTHING] {
            let p = parse_ok(src);
            let back: Program = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            assert_eq!(back, p);
        }
    });
}

// US-102 N-8: constructs that the grammar repeats without nesting must not
// recurse: thousands of `else if`, statements, values, comments.
#[test]
fn us102_long_flat_repetitions_fit_in_1mib_stack() {
    let n = 20_000;
    let mut else_ifs = String::from("dsl 0\n\nsetup {\n  if false {\n    let x = 1\n  }");
    for _ in 0..n {
        else_ifs.push_str(" else if false {\n    let x = 1\n  }");
    }
    else_ifs.push_str(" else {\n    let x = 2\n  }\n}\n");
    let mut stmts = String::from("dsl 0\n\nsetup {\n");
    for i in 0..n {
        stmts.push_str(&format!("  let x{i} = {i}\n"));
    }
    stmts.push_str("}\n");
    let values: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
    let enum_one_line = format!(
        "dsl 0\n\ncomponents {{\n  enum e {{ {} }}\n}}\n",
        values.join(", ")
    );
    let enum_lines = format!(
        "dsl 0\n\ncomponents {{\n  enum e {{\n    {},\n  }}\n}}\n",
        values.join(",\n    ")
    );
    let comments = format!("{}dsl 0\n{}", "// c\n".repeat(n), "// d\n".repeat(n));
    let docs = format!(
        "dsl 0\n\nparams {{\n{}  param p: bool = true\n}}\n",
        "  /// d\n".repeat(n)
    );
    let args = invariant(&format!("f({}) == 1", vec!["1"; n].join(", ")));
    let choose = format!(
        "dsl 0\n\nturn {{\n  order: seats\n  step s {{ choose: {} }}\n}}\n",
        values.join(", ")
    );
    let assumes: String = (1..=n).map(|i| format!("  @assume A{i} \"t\"\n")).collect();
    let assumes = format!("dsl 0\n\nsetup {{\n{assumes}  let x = 1\n}}\n");
    let cases = [
        ("else if", else_ifs),
        ("statements", stmts),
        ("enum on one line", enum_one_line),
        ("enum over lines", enum_lines),
        ("comments", comments),
        ("doc lines", docs),
        ("call args", args),
        ("choose", choose),
        ("annotations", assumes),
    ];
    for (what, src) in cases {
        on_stack(WINDOWS_MAIN_STACK, move || {
            let p = rs_dsl::parse(&src).unwrap_or_else(|d| panic!("{what}: {d:?}"));
            let text = serde_json::to_string(&p).unwrap();
            let back: Program =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(back, p, "{what}");
        });
    }
}

// US-102 N-8: a very long line (1 MB in a comment and in a string) parses
// and spans past it are right.
#[test]
fn us102_very_long_lines() {
    let long = "x".repeat(1_000_000);
    let src = format!("dsl 0  // {long}\n\ngame g {{\n  title: \"{long}\" ;\n}}\n");
    let d = parse_err(&src);
    assert_eq!(d.code, Code::E1014, "{d:?}");
    assert_eq!(
        (d.span.line, d.span.column),
        (4, 3 + 7 + 1 + 1_000_000 + 1 + 1),
        "{d:?}"
    );
    let ok = src.replace(" ;", "");
    let v = to_json(&parse_ok(&ok));
    assert_eq!(v["game"]["title"].as_str().unwrap().len(), 1_000_000);
}

// ----------------------------------------------------------- header, D-9

// US-102 D-9: empty and comment-only files have no header (E1002).
#[test]
fn us102_empty_files_are_e1002() {
    for src in [
        "",
        "\n",
        "\n\n\n",
        "   \t  ",
        "\u{feff}",
        "\r\n",
        "// only a comment\n",
        "// a\n\n// b",
        "game g {\n}\n",
    ] {
        let d = parse_err(src);
        assert_eq!(d.code, Code::E1002, "{src:?}: {d:?}");
        assert!(
            d.help.as_deref().is_some_and(|h| h.contains("dsl 0")),
            "{src:?}: {d:?}"
        );
        check_diagnostic_shape(src, &d).unwrap();
    }
    assert_eq!(rs_dsl::parse_bytes(b"").unwrap_err().code, Code::E1002);
}

// US-102 D-9: the header alone is a valid (empty) file.
#[test]
fn us102_header_alone() {
    let empty = to_json(&parse_ok("dsl 0\n"));
    for src in [
        "dsl 0",
        "dsl 0\n",
        "dsl 0\n\n\n",
        "\u{feff}dsl 0\r\n",
        "\n\n  dsl 0",
        "dsl\t0",
        "dsl  0  ",
        "// c\ndsl 0",
    ] {
        let mut v = to_json(&parse_ok(src));
        v["header_comments"] = json!([]);
        assert_eq!(v, empty, "{src:?}");
        assert!(schema_errors(&v).is_empty());
    }
    let v = to_json(&parse_ok("dsl 0 // after\n"));
    assert_eq!(v["header_trailing_comment"], " after");
    assert_eq!(v["end_comments"], json!([]));
}

// US-102 D-5: a comment after `dsl 0` is the header's trailing comment
// whether or not the file ends with a newline. The formatter always writes
// the final newline (section 3.10), so otherwise parse(format(x)) !=
// parse(x) for `dsl 0 // c` without a newline.
#[test]
fn us102_header_trailing_comment_without_final_newline() {
    let with_nl = to_json(&parse_ok("dsl 0 // after\n"));
    let without = to_json(&parse_ok("dsl 0 // after"));
    assert_eq!(
        without["header_trailing_comment"], " after",
        "without final newline: {without}"
    );
    assert_eq!(without["end_comments"], json!([]));
    let (mut a, mut b) = (with_nl, without);
    strip_spans(&mut a);
    strip_spans(&mut b);
    assert_eq!(a, b);
}

// US-102 D-5: a final newline changes nothing, also when the last line has
// a trailing comment.
#[test]
fn us102_final_newline_changes_nothing() {
    let mut failures = Vec::new();
    for src in [
        nim(),
        war(),
        EVERYTHING,
        SMALL,
        "dsl 0\n",
        "dsl 0 // c\n",
        "dsl 0\n// c\n",
    ] {
        let base = src.trim_end_matches('\n');
        for tail in ["", "  // tail"] {
            let without = format!("{base}{tail}");
            let with = format!("{without}\n");
            match (rs_dsl::parse(&with), rs_dsl::parse(&without)) {
                (Ok(a), Ok(b)) if a == b => {}
                (a, b) => failures.push(format!(
                    "{without:?}\n  with newline:    {:?}\n  without newline: {:?}",
                    a.map(|p| to_json(&p)["end_comments"].clone()),
                    b.map(|p| to_json(&p)["end_comments"].clone())
                )),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures
            .iter()
            .map(|f| f.chars().take(400).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// US-102 D-9: an unknown version is E1001 with a clear message, whatever
// the rest of the file holds; the parser reads nothing after it.
#[test]
fn us102_unknown_versions_are_e1001() {
    for v in [
        "1",
        "2",
        "01",
        "00",
        "-0",
        "0.1",
        "0.0",
        "1..2",
        "x",
        "v0",
        "0x0",
        "0_0",
        "9007199254740992",
        "99999999999999999999999999",
        "1 2",
        "\"0\"",
        "ż",
    ] {
        let src = format!("dsl {v}\n\nthis is {{ not ; the && grammar /* of v0 */ 1e9 \"\n");
        let d = parse_err(&src);
        assert_eq!(d.code, Code::E1001, "dsl {v}: {d:?}");
        assert!(d.code.stops_the_parser());
        assert_eq!(d.span.line, 1);
        assert_eq!(d.span.column, 5, "dsl {v}: points at the value: {d:?}");
        assert!(d.message.contains("version"), "{d:?}");
        let help = d.help.unwrap_or_default();
        assert!(
            help.contains("`dsl 0`") && help.contains("upgrade"),
            "dsl {v}: help {help:?}"
        );
    }
}

// US-102 D-9: what is not a header.
#[test]
fn us102_missing_header_is_e1002() {
    for src in [
        "dsl\n",
        "dsl\n0\n",
        "dls 0\n",
        "DSL 0\n",
        "game g {\n}\ndsl 0\n",
        "dsl0\n",
        "@assume A1 \"x\"\ndsl 0\n",
    ] {
        let d = parse_err(src);
        assert_eq!(d.code, Code::E1002, "{src:?}: {d:?}");
        assert!(d.code.stops_the_parser());
    }
    // A doc comment before the header is E1031 (section 3.2), code after
    // the header E1035.
    assert_eq!(code("/// doc\ndsl 0\n"), Code::E1031);
    assert_eq!(code("dsl 0 game\n"), Code::E1035);
}

// US-102 D-9: a second header is not a header.
#[test]
fn us102_second_header() {
    let d = parse_err("dsl 0\ndsl 0\n");
    check_diagnostic_shape("dsl 0\ndsl 0\n", &d).unwrap();
    assert_eq!(d.span.line, 2);
}

// US-102 D-5: `{}` is E1010 with the help of section 4.1; empty sections
// over two lines are fine and still satisfy the schema.
#[test]
fn us102_empty_blocks() {
    let d = parse_err("dsl 0\n\ninvariants {}\n");
    assert_eq!(d.code, Code::E1010);
    assert_eq!(code("dsl 0\n\ninvariants { }\n"), Code::E1010);
    for section in [
        "params",
        "components",
        "board",
        "zones",
        "setup",
        "actions",
        "triggers",
        "end",
        "invariants",
        "goals",
    ] {
        let src = format!("dsl 0\n\n{section} {{\n}}\n");
        let v = to_json(&parse_ok(&src));
        assert!(
            schema_errors(&v).is_empty(),
            "{section}: {:?}",
            schema_errors(&v)
        );
        assert_eq!(v[section], json!([]), "{section}");
    }
    for section in ["game", "players", "turn", "scoring"] {
        // Required properties are missing: E1027.
        let src = format!("dsl 0\n\n{section} {{\n}}\n");
        let r = rs_dsl::parse(&src);
        if let Ok(p) = r {
            let v = to_json(&p);
            assert!(
                schema_errors(&v).is_empty(),
                "{section}: {:?}",
                schema_errors(&v)
            );
        }
    }
}
