//! US-103 D-5 N-8 (tester): example tests of the formatter, black box.
//!
//! Written from section 3.10 (canonical form) and 13.1 (trivia, equality)
//! of `docs/dsl-spec.md`, the US-103 criteria and the public API
//! (`format`, `format_source`, `MAX_WIDTH`), before reading the
//! implementation. Each test names the rule it checks.
//!
//! Tests marked `BUG` in their comment fail on the branch `us-103` as
//! delivered; they describe the expected behaviour.

mod tester_common;

use rs_dsl::Program;
use serde_json::{Value, json};
use tester_common::*;

fn fmt(source: &str) -> String {
    match rs_dsl::format_source(source) {
        Ok(t) => t,
        Err(d) => panic!("format_source rejected the file: {d:?}\n{source}"),
    }
}

/// `parse(format(x)) == parse(x)` and `format` is idempotent; returns the
/// canonical text.
fn round_trip(source: &str) -> String {
    let ast = parse_ok(source);
    let out = rs_dsl::format(&ast);
    let again = match rs_dsl::parse(&out) {
        Ok(p) => p,
        Err(d) => panic!(
            "the formatter wrote a file the parser rejects: {d:?}\n--- source ---\n{source}\n--- output ---\n{out}"
        ),
    };
    if again != ast {
        let mut a = to_json(&ast);
        let mut b = to_json(&again);
        strip_spans(&mut a);
        strip_spans(&mut b);
        panic!(
            "parse(format(x)) != parse(x)\n--- source ---\n{source:?}\n--- output ---\n{out:?}\n--- ast ---\n{}\n--- ast of output ---\n{}",
            canonical_json(&a),
            canonical_json(&b)
        );
    }
    let out2 = rs_dsl::format(&again);
    assert_eq!(out2, out, "format is not idempotent for\n{source}");
    assert_eq!(
        rs_dsl::format_source(&out).ok().as_deref(),
        Some(out.as_str()),
        "format_source(format(x)) != format(x)"
    );
    out
}

/// A canonical file is its own canonical text (section 13.1).
fn assert_fixed_point(canonical: &str) {
    assert_eq!(round_trip(canonical), canonical);
}

// ----- corpus -----

// US-103 D-5 section 13.1: the corpus files are in canonical form.
#[test]
fn us103_t_corpus_files_are_fixed_points() {
    assert_fixed_point(nim());
    assert_fixed_point(war());
    // The tester's every-construct file is not canonical; it must still
    // reach a fixed point in one step.
    round_trip(EVERYTHING);
}

// US-103 section 3.10: with every optional section absent the file is the
// header alone.
#[test]
fn us103_t_header_only() {
    assert_eq!(fmt("dsl 0"), "dsl 0\n");
    assert_eq!(fmt("\n\n  dsl   0  \n\n\n"), "dsl 0\n");
    assert_eq!(fmt("//\n\n// a\n\n\ndsl 0\n"), "//\n// a\ndsl 0\n");
    assert_eq!(fmt("dsl 0 // x"), "dsl 0  // x\n");
}

// ----- spacing and layout -----

// US-103 section 3.10: one space around binary operators, after `:` and
// `,`, around `{`, inside one-line blocks; none inside parentheses.
#[test]
fn us103_t_spacing() {
    assert_eq!(
        fmt("dsl 0\nzones{zone taken{visibility:public}}\n"),
        "dsl 0\n\nzones {\n  zone taken { visibility: public }\n}\n"
    );
    assert_eq!(
        fmt("dsl 0\ninvariants{\ninvariant x:f( a ,b,c )==1+2*3 mod 4/5-6\n}\n"),
        "dsl 0\n\ninvariants {\n  invariant x: f(a, b, c) == 1 + 2 * 3 mod 4 / 5 - 6\n}\n"
    );
    assert_eq!(
        fmt("dsl 0\n\ninvariants {\n  invariant x: count( z ( p ) ) in 1 to 2\n}\n"),
        "dsl 0\n\ninvariants {\n  invariant x: count(z(p)) in 1 to 2\n}\n"
    );
}

// US-103 section 3.10: no space after unary `-`, one after `not`; the
// AST keeps the parentheses.
#[test]
fn us103_t_unary_operators() {
    let out = fmt(
        "dsl 0\n\ninvariants {\n  invariant a: - - 1 == - (1)\n  invariant b: not   not true\n  invariant c: 1 - - 1 == ((2))\n  invariant d: - top(z).x == -1000\n}\n",
    );
    assert_eq!(
        out,
        "dsl 0\n\ninvariants {\n  invariant a: --1 == -(1)\n  invariant b: not not true\n  invariant c: 1 - -1 == ((2))\n  invariant d: -top(z).x == -1_000\n}\n"
    );
    round_trip(&out);
}

// US-103 section 3.10: tabs and any indentation become two spaces per
// level; blank lines collapse to one and vanish after `{` and before `}`.
#[test]
fn us103_t_indentation_and_blank_lines() {
    let source = "dsl 0\nplayers {\n count: 2\n}\n\n\n\nsetup {\n\n\n\t\t\tlet a = 1\n\n\n\n let b = 2\n      if a {\n\n\t\t\t\tlet c = 3\n\n}\n\n}\n";
    assert_eq!(
        fmt(source),
        "dsl 0\n\nplayers {\n  count: 2\n}\n\nsetup {\n  let a = 1\n\n  let b = 2\n  if a {\n    let c = 3\n  }\n}\n"
    );
}

// US-103 section 3.10: CRLF and a BOM on the input; the output is LF only,
// without a BOM.
#[test]
fn us103_t_crlf_and_bom() {
    let lf = "// c\ndsl 0  // h\n\nplayers {\n  count: 2  // t\n}\n\n// end\n";
    let crlf = lf.replace('\n', "\r\n");
    let bom = format!("\u{feff}{crlf}");
    assert_eq!(fmt(&crlf), lf);
    assert_eq!(fmt(&bom), lf);
    assert_eq!(fmt(&format!("\u{feff}{lf}")), lf);
    // No final newline in the source.
    assert_eq!(fmt(lf.trim_end()), lf);
    assert_eq!(fmt(crlf.trim_end()), lf);
}

// US-103 section 3.10: a trailing comma in a one-line list is removed;
// `count: 2 to 2` is `count: 2`.
#[test]
fn us103_t_trailing_commas_and_count() {
    assert_eq!(
        fmt(
            "dsl 0\n\nplayers {\n  count: 2 to 2\n}\n\ncomponents {\n  enum e { a, b, }\n  card c(x: int 1 to 2,) { start: z }\n}\n"
        ),
        "dsl 0\n\nplayers {\n  count: 2\n}\n\ncomponents {\n  enum e { a, b }\n  card c(x: int 1 to 2) { start: z }\n}\n"
    );
    assert_eq!(
        fmt("dsl 0\n\nplayers {\n  count: 2 to 4\n}\n"),
        "dsl 0\n\nplayers {\n  count: 2 to 4\n}\n"
    );
}

// ----- integer literals -----

// US-103 section 3.10: `_` between groups of three from 1_000 up, none
// below; the same for percentages and percentage points.
#[test]
fn us103_t_integer_literals() {
    let out = fmt(
        "dsl 0\n\nparams {\n  param a: int -1000 to 9007199254740991 = 1_0_0_0\n  param b: int 0 to 999 = 0\n  param c: int -9_007_199_254_740_991 to 1_00 = 100_0\n}\n\ninvariants {\n  invariant x: 10000 + 99_9 + 123456 == 1000000\n}\n\ngoals {\n  goal g: m(x: 1000, 12345) in -1000pp to 100000%\n  goal h: m >= 1_000%\n  goal i: m != -999pp\n}\n",
    );
    assert_eq!(
        out,
        "dsl 0\n\nparams {\n  param a: int -1_000 to 9_007_199_254_740_991 = 1_000\n  param b: int 0 to 999 = 0\n  param c: int -9_007_199_254_740_991 to 100 = 1_000\n}\n\ninvariants {\n  invariant x: 10_000 + 999 + 123_456 == 1_000_000\n}\n\ngoals {\n  goal g: m(x: 1_000, 12_345) in -1_000pp to 100_000%\n  goal h: m >= 1_000%\n  goal i: m != -999pp\n}\n"
    );
    round_trip(&out);
}

// ----- properties with defaults, empty blocks -----

// US-103 section 3.10: `ordered: false` is dropped unless a comment or
// `@assume` is attached; `ordered: true` stays.
#[test]
fn us103_t_default_bool_properties() {
    assert_eq!(
        fmt(
            "dsl 0\n\nzones {\n  zone a {\n    visibility: public\n    ordered: false\n  }\n  zone b {\n    visibility: public\n    ordered: true\n  }\n}\n"
        ),
        "dsl 0\n\nzones {\n  zone a { visibility: public }\n  zone b {\n    visibility: public\n    ordered: true\n  }\n}\n"
    );
    let kept = "dsl 0\n\nzones {\n  zone a {\n    visibility: public\n    ordered: false  // keep\n  }\n  zone b {\n    visibility: public\n    @assume A1 \"Kept.\"\n    ordered: false\n  }\n  zone c {\n    visibility: public\n    // above\n    ordered: false\n  }\n}\n";
    assert_fixed_point(kept);
}

// US-103 section 3.10: empty sections and empty `require` blocks without
// comments disappear; with a comment they stay; empty `cost`, `effect` and
// `final` stay, over two lines.
#[test]
fn us103_t_empty_blocks() {
    assert_eq!(
        fmt(
            "dsl 0\n\nparams {\n}\n\nsetup {\n}\n\nactions {\n  action a {\n    require {\n    }\n    cost {\n    }\n    effect {\n    }\n  }\n}\n\ninvariants {\n}\n"
        ),
        "dsl 0\n\nactions {\n  action a {\n    cost {\n    }\n    effect {\n    }\n  }\n}\n"
    );
    assert_fixed_point("dsl 0\n\nsetup {  // keep\n}\n\ninvariants {\n  // only a comment\n}\n");
    assert_fixed_point(
        "dsl 0\n\nactions {\n  action a {\n    require {  // t\n    }\n  }\n  action b {\n    @assume A1 \"Kept.\"\n    require {\n    }\n  }\n}\n",
    );
}

// BUG US-103 D-5 section 13.1: removing an empty `require` makes the next
// block the first item of the action, whose `blank_line_before` the parser
// always sets to `false`. The formatter keeps the blank line's flag in the
// tree but not in the text, so `parse(format(x)) != parse(x)`.
#[test]
fn us103_t_bug_blank_line_after_removed_empty_require() {
    round_trip(
        "dsl 0\n\nactions {\n  action a {\n    require {\n    }\n\n    effect {\n    }\n  }\n}\n",
    );
    round_trip(
        "dsl 0\n\nactions {\n  action a {\n    require {\n    }\n\n    // c\n    cost {\n    }\n  }\n}\n",
    );
}

// ----- width (MAX_WIDTH) -----

fn line_with(text: &str, prefix: &str) -> String {
    text.lines()
        .find(|l| l.trim_start().starts_with(prefix))
        .unwrap_or_else(|| panic!("no line starting with {prefix:?} in\n{text}"))
        .to_owned()
}

/// A name of exactly `n` characters (n >= 3): `n<i>` padded with `x`.
fn name_of_len(i: usize, n: usize) -> String {
    let mut s = format!("n{i}");
    assert!(s.len() <= n, "name too short");
    while s.len() < n {
        s.push('x');
    }
    s
}

/// Distinct names of at most 30 characters whose list, joined with `sep`,
/// is exactly `len` characters long.
fn names_of_len(len: usize, sep: &str) -> Vec<String> {
    let mut names = vec![];
    let mut remaining = len;
    loop {
        let i = names.len();
        if remaining <= 30 {
            names.push(name_of_len(i, remaining));
            break;
        }
        let mut take = 30;
        if remaining - take - sep.len() < 3 {
            take = remaining - sep.len() - 3;
        }
        names.push(name_of_len(i, take));
        remaining -= take + sep.len();
    }
    assert_eq!(names.join(sep).len(), len);
    names
}

#[test]
fn us103_t_max_width_is_100() {
    assert_eq!(rs_dsl::MAX_WIDTH, 100);
}

// US-103 section 3.10: an `enum` list stays on one line up to exactly 100
// columns, indentation included; at 101 each value is on its own line with
// a trailing comma.
#[test]
fn us103_t_width_enum_list() {
    for total in [99usize, 100, 101] {
        // "  enum e { " + list + " }"
        let names = names_of_len(total - 13, ", ");
        let one = format!("  enum e {{ {} }}", names.join(", "));
        assert_eq!(one.len(), total);
        let out = fmt(&format!("dsl 0\n\ncomponents {{\n{one}\n}}\n"));
        if total <= 100 {
            assert_eq!(line_with(&out, "enum"), one, "{total} columns fit");
        } else {
            let mut expected = String::from("dsl 0\n\ncomponents {\n  enum e {\n");
            for n in &names {
                expected.push_str(&format!("    {n},\n"));
            }
            expected.push_str("  }\n}\n");
            assert_eq!(out, expected, "{total} columns do not fit");
        }
        round_trip(&out);
    }
}

// US-103 section 3.10: a one-line block of exactly 100 columns stays one
// line, 101 becomes multi-line.
#[test]
fn us103_t_width_one_line_block() {
    let name = "z".repeat(64);
    for (per, total) in [("p", 100usize), ("pq", 101)] {
        let one = format!("  zone {name} per {per} {{ visibility: public }}");
        assert_eq!(one.chars().count(), total);
        let out = fmt(&format!("dsl 0\n\nzones {{\n{one}\n}}\n"));
        let expected = if total <= 100 {
            format!("dsl 0\n\nzones {{\n{one}\n}}\n")
        } else {
            format!(
                "dsl 0\n\nzones {{\n  zone {name} per {per} {{\n    visibility: public\n  }}\n}}\n"
            )
        };
        assert_eq!(out, expected);
    }
}

// US-103 section 3.10: comments do not count for the width, whatever
// their length or alphabet (columns are Unicode scalar values, and a
// comment never moves anything).
#[test]
fn us103_t_width_ignores_comments() {
    let name = "z".repeat(64);
    let one = format!("  zone {name} per p {{ visibility: public }}");
    for comment in ["x".repeat(200), "ą".repeat(200), "🎲".repeat(200)] {
        let source = format!("dsl 0\n\nzones {{\n{one}  //{comment}\n}}\n");
        assert_fixed_point(&source);
    }
    let names = names_of_len(87, ", ");
    let enum_line = format!("  enum e {{ {} }}", names.join(", "));
    assert_fixed_point(&format!(
        "dsl 0\n\ncomponents {{\n{enum_line}  // {}\n}}\n",
        "ż".repeat(150)
    ));
}

// US-103 section 3.10: the `require` block is one line when it fits; an
// expression that does not fit is never broken, the block goes multi-line.
#[test]
fn us103_t_width_require_and_long_expressions() {
    // "    require { " + expr + " }" = 16 + expr
    for total in [100usize, 101] {
        let left = "a".repeat(40);
        let right = "b".repeat(total - 16 - 44);
        let expr = format!("{left} == {right}");
        let one = format!("    require {{ {expr} }}");
        assert_eq!(one.len(), total);
        let out = fmt(&format!(
            "dsl 0\n\nactions {{\n  action a {{\n{one}\n  }}\n}}\n"
        ));
        let expected = if total <= 100 {
            format!("dsl 0\n\nactions {{\n  action a {{\n{one}\n  }}\n}}\n")
        } else {
            format!(
                "dsl 0\n\nactions {{\n  action a {{\n    require {{\n      {expr}\n    }}\n  }}\n}}\n"
            )
        };
        assert_eq!(out, expected);
    }
    // A 300-column expression stays on its line, and line breaks inside
    // parentheses and after commas of a call are removed.
    let terms: Vec<String> = (0..12)
        .map(|i| format!("count(zone_number_{i}(p))"))
        .collect();
    let broken = terms.join(" +\n");
    let source = format!(
        "dsl 0\n\ninvariants {{\n  invariant x: ({broken}\n  ) == max(\n    1,\n    2\n  )\n}}\n"
    );
    let out = fmt(&source);
    let expected = format!(
        "dsl 0\n\ninvariants {{\n  invariant x: ({}) == max(1, 2)\n}}\n",
        terms.join(" + ")
    );
    assert_eq!(out, expected);
    assert!(line_with(&out, "invariant x").len() > 300);
}

// US-103 section 3.10: action parameters stay on the action's line with
// ` {` up to 100 columns; beyond, one per line with a trailing comma.
#[test]
fn us103_t_width_action_parameters() {
    for total in [100usize, 101] {
        // "  action a(" + params + ") {" = 14 + params
        let names = names_of_len(total - 14 - 6, ": bool, ");
        let params: Vec<String> = names.iter().map(|n| format!("{n}: bool")).collect();
        let header = format!("  action a({}) {{", params.join(", "));
        assert_eq!(header.len(), total, "{header}");
        let out = fmt(&format!(
            "dsl 0\n\nactions {{\n{header}\n    effect {{\n    }}\n  }}\n}}\n"
        ));
        if total <= 100 {
            assert_eq!(line_with(&out, "action a("), header);
        } else {
            let mut expected = String::from("dsl 0\n\nactions {\n  action a(\n");
            for p in &params {
                expected.push_str(&format!("    {p},\n"));
            }
            expected.push_str("  ) {\n    effect {\n    }\n  }\n}\n");
            assert_eq!(out, expected);
        }
    }
}

// US-103 section 3.10: `choose:` names. The step is one line while it
// fits; then the `choose:` line on its own while it fits; then the list
// breaks after commas, the first name after `choose:`, the others one
// level deeper.
#[test]
fn us103_t_width_choose_list() {
    // "  step s { choose: " + list + " }" = 21 + list
    // "    choose: " + list                = 12 + list
    for (list_len, shape) in [
        (79usize, "one-line step"),
        (80, "choose line"),
        (88, "choose line"),
        (89, "broken"),
    ] {
        let names = names_of_len(list_len, ", ");
        let list = names.join(", ");
        let out = fmt(&format!(
            "dsl 0\n\nturn {{\n  order: seats\n  step s {{ choose: {list} }}\n}}\n"
        ));
        let expected = match shape {
            "one-line step" => format!("  step s {{ choose: {list} }}\n"),
            "choose line" => format!("  step s {{\n    choose: {list}\n  }}\n"),
            _ => {
                let mut s = format!("  step s {{\n    choose: {},\n", names[0]);
                for (i, n) in names.iter().enumerate().skip(1) {
                    let comma = if i + 1 < names.len() { "," } else { "" };
                    s.push_str(&format!("      {n}{comma}\n"));
                }
                s.push_str("  }\n");
                s
            }
        };
        assert_eq!(
            out,
            format!("dsl 0\n\nturn {{\n  order: seats\n\n{expected}}}\n")
                .replace("seats\n\n  step", "seats\n  step"),
            "{shape} ({list_len})"
        );
        round_trip(&out);
    }
}

// US-103 section 3.10: card fields. When the one-line card does not fit
// but its header with ` {` does, the block goes multi-line and the fields
// stay on the header line.
#[test]
fn us103_t_width_card_fields() {
    // "  card c(" + fields + ") { start: z }" = 23 + fields
    let fields_100 = format!(
        "{}: bool, {}: bool",
        "a".repeat(30),
        "b".repeat(77 - 30 - 14)
    );
    let fields_101 = format!(
        "{}: bool, {}: bool",
        "a".repeat(30),
        "b".repeat(78 - 30 - 14)
    );
    let one = format!("  card c({fields_100}) {{ start: z }}");
    assert_eq!(one.len(), 100);
    assert_eq!(
        fmt(&format!("dsl 0\n\ncomponents {{\n{one}\n}}\n")),
        format!("dsl 0\n\ncomponents {{\n{one}\n}}\n")
    );
    let out = fmt(&format!(
        "dsl 0\n\ncomponents {{\n  card c({fields_101}) {{ start: z }}\n}}\n"
    ));
    assert_eq!(
        out,
        format!("dsl 0\n\ncomponents {{\n  card c({fields_101}) {{\n    start: z\n  }}\n}}\n")
    );
}

// US-103 section 3.10: `rank_by:` breaks like `choose:`.
#[test]
fn us103_t_width_rank_by() {
    // "  rank_by: " + list = 11 + list
    for list_len in [89usize, 90] {
        let names = names_of_len(list_len, ", ");
        let out = fmt(&format!(
            "dsl 0\n\nscoring {{\n  rank_by: {}\n}}\n",
            names.join(", ")
        ));
        if list_len + 11 <= 100 {
            assert_eq!(
                out,
                format!("dsl 0\n\nscoring {{\n  rank_by: {}\n}}\n", names.join(", "))
            );
        } else {
            let mut s = format!("dsl 0\n\nscoring {{\n  rank_by: {},\n", names[0]);
            for (i, n) in names.iter().enumerate().skip(1) {
                let comma = if i + 1 < names.len() { "," } else { "" };
                s.push_str(&format!("    {n}{comma}\n"));
            }
            s.push_str("}\n");
            assert_eq!(out, s);
        }
    }
}

// ----- comments and trivia -----

// US-103 section 3.10 / 13.1: comment texts are verbatim: no space after
// `//`, empty comments, trailing whitespace and tabs inside a comment.
#[test]
fn us103_t_comment_texts_are_verbatim() {
    let source = "//\n//x\ndsl 0  //\n\n//  two   \nplayers {  //\t\n  //\n  count: 2  // trailing \t \n  //end  \n}\n\n////\n//// four\n";
    assert_fixed_point(source);
}

// US-103 section 3.10: doc comments: `///x` is written `/// x`, an empty
// line `///`, more spaces are kept.
#[test]
fn us103_t_doc_comments() {
    assert_eq!(
        fmt(
            "dsl 0\n\n///x\n///\n/// \n///  two\n/// /slash\n/// trailing  \ngame g {\n  title: \"x\"\n}\n"
        ),
        "dsl 0\n\n/// x\n///\n///\n///  two\n/// /slash\n/// trailing  \ngame g {\n  title: \"x\"\n}\n"
    );
}

// US-103 section 3.10: strings keep their escapes; `//` inside a string is
// not a comment.
#[test]
fn us103_t_strings() {
    assert_fixed_point(
        "dsl 0\n\n@assume A1 \"x // y \\\" \\\\ \\n ą 🎲\"\ngame g {\n  title: \"a // b \\\"c\\\" \\\\ \\n\"  // real\n}\n",
    );
}

// US-103 section 3.10: the order above an item is blank line, comments,
// doc comment, `@assume`; a trailing comment of a multi-line block item
// sits after its `{`.
#[test]
fn us103_t_prefix_order_and_trailing_comments() {
    let canonical = "// header\ndsl 0  // after header\n\n// above game\n/// Doc.\n@assume A1 \"One.\"\n@assume A2 \"Two.\"\ngame g {  // after brace\n  // above title\n  title: \"G\"  // after title\n  // end of game\n}\n\n// above zones\nzones {\n  zone a { visibility: public }  // one-line block\n\n  // above b\n  /// Doc of b.\n  zone b {  // b\n    visibility: hidden\n    ordered: true  // ordered\n    // end of b\n  }\n}\n\n// end of file\n";
    assert_fixed_point(canonical);
}

// US-103 section 13.1: comments without a place of their own (inside a
// list, after `}` of a multi-line item, after `{` of `else if` / `else`)
// go above the item.
#[test]
fn us103_t_comments_without_a_place_move_above() {
    assert_eq!(
        fmt(
            "dsl 0\n\ncomponents {\n  // above\n  enum e {  // after brace\n    a,  // after a\n    // own line\n    b  // after b\n  }  // after close\n}\n"
        ),
        "dsl 0\n\ncomponents {\n  // above\n  // after brace\n  // after a\n  // own line\n  // after b\n  enum e { a, b }  // after close\n}\n"
    );
    let out = fmt(
        "dsl 0\n\nsetup {\n  if a {  // first\n    let x = 1\n  } else if b {  // second\n    let x = 2\n  } else {  // third\n    let x = 3\n  }  // after\n}\n",
    );
    assert_eq!(
        out,
        "dsl 0\n\nsetup {\n  // second\n  // third\n  // after\n  if a {  // first\n    let x = 1\n  } else if b {\n    let x = 2\n  } else {\n    let x = 3\n  }\n}\n"
    );
}

// US-103 section 3.10: when a list of the item's first line is broken,
// its trailing comment is on the last line of the list.
#[test]
fn us103_t_trailing_comment_on_a_broken_list() {
    let params: Vec<String> = (0..4)
        .map(|i| format!("parameter_{i}: int 1 to 1_000"))
        .collect();
    let source = format!(
        "dsl 0\n\nactions {{\n  action a({}) {{  // c\n    effect {{\n    }}\n  }}\n}}\n",
        params.join(", ")
    );
    let mut expected = String::from("dsl 0\n\nactions {\n  action a(\n");
    for p in &params {
        expected.push_str(&format!("    {p},\n"));
    }
    expected.push_str("  ) {  // c\n    effect {\n    }\n  }\n}\n");
    assert_eq!(fmt(&source), expected);
    round_trip(&expected);
}

// US-103 section 3.5 / 13.1: `@assume` in every place the parser of this
// branch accepts it survives the formatter in place.
#[test]
fn us103_t_assume_everywhere() {
    let canonical = r#"dsl 0

@assume A1 "Game."
game g {
  @assume A2 "Title."
  title: "x"
}

@assume A3 "Params section."
params {
  @assume A4 "Param."
  param a: bool = true
}

players {
  @assume A5 "Count."
  count: 2
}

components {
  @assume A6 "Enum."
  enum e { a, b }
  token t {
    @assume A7 "Copies."
    copies: 1
    @assume A8 "Start."
    start: z
  }
}

board {
  grid g2 {
    @assume A9 "Cell."
    cell sq
    width: 1
    @assume A10 "Height."
    height: 1
  }
  graph m {
    @assume A11 "Node."
    node n { a, b }
    edge e {
      @assume A12 "Edge row."
      ab: a, b
    }
  }
}

zones {
  zone z {
    visibility: public
    @assume A13 "Ordered."
    ordered: false
  }
}

turn {
  @assume A14 "Order."
  order: seats
  step s {
    @assume A15 "Choose."
    choose: a
  }
}

actions {
  action a {
    @assume A16 "Require block."
    require {
      @assume A17 "Condition."
      true
    }
    @assume A18 "Effect block."
    effect {
      @assume A19 "Statement."
      if true {
        @assume A20 "Nested."
        let x = 1
      } else {
        let y = 2
      }
    }
  }
}

end {
  condition c {
    @assume A21 "When."
    when: true
    @assume A22 "Outcome."
    outcome: draw
  }
}

scoring {
  @assume A23 "Final."
  final {
  }
  @assume A24 "Rank by."
  rank_by: s
}

invariants {
  @assume A25 "Invariant."
  invariant i: true
}

goals {
  @assume A26 "Goal."
  goal o: m >= 1
}
"#;
    assert_fixed_point(canonical);
}

// BUG US-103 D-5 section 3.4 / 13.1: `///` after code on the same line is
// read as a `//` comment with the text `/ x`. Where the comment has no place
// of its own the formatter writes it above the item as `/// x`, a doc
// comment: the declaration's `doc` changes silently, or the output does
// not parse (E1031). Reported by the implementer for the list case; the
// other places are the tester's. The fix decided by the orchestrator is in
// the lexer: `///` after code is E1031. So each of these tests accepts
// either that error on the source or a correct round trip.
fn slash_comment_is_rejected_or_round_trips(source: &str) {
    match rs_dsl::parse(source) {
        Err(d) => assert_eq!(
            d.code,
            rs_dsl::Code::E1031,
            "`///` after code must be E1031 if it is rejected: {d:?}"
        ),
        Ok(_) => {
            round_trip(source);
        }
    }
}

#[test]
fn us103_t_bug_comment_starting_with_a_slash_in_a_list() {
    slash_comment_is_rejected_or_round_trips(
        "dsl 0\n\ncomponents {\n  enum e { a, /// x\n  b }\n}\n",
    );
}

#[test]
fn us103_t_bug_comment_starting_with_a_slash_after_a_closing_brace() {
    slash_comment_is_rejected_or_round_trips(
        "dsl 0\n\nzones {\n  zone z {\n    visibility: public\n  }  /// done\n}\n",
    );
}

#[test]
fn us103_t_bug_comment_starting_with_a_slash_in_parentheses() {
    slash_comment_is_rejected_or_round_trips(
        "dsl 0\n\ninvariants {\n  invariant i: (1 ///\n  ) == 1\n}\n",
    );
}

// Today the output does not even parse: the moved comment lands above a
// statement (E1031).
#[test]
fn us103_t_bug_comment_starting_with_a_slash_after_else() {
    slash_comment_is_rejected_or_round_trips(
        "dsl 0\n\nsetup {\n  if true {\n    let x = 1\n  } else {  /// e\n    let y = 1\n  }\n}\n",
    );
}

// Today the output does not parse: the moved comment lands above a section
// other than `game` (E1031).
#[test]
fn us103_t_bug_comment_starting_with_a_slash_after_a_section() {
    slash_comment_is_rejected_or_round_trips("dsl 0\n\nplayers {\n  count: 2\n}  /// s\n");
}

// Where the comment keeps its place, `///` after code is harmless today;
// after the lexer fix it is E1031.
#[test]
fn us103_t_comment_starting_with_a_slash_in_place() {
    slash_comment_is_rejected_or_round_trips(
        "dsl 0\n\nzones {\n  zone z { visibility: public }  /// x\n}\n",
    );
}

// BUG US-103 D-5 section 3.1: a comment that ends with `\r`. CRLF is one
// line end, so in a line ending `\r\r\n` (a CRLF file converted to CRLF a
// second time) or in a last line ending with a lone `\r`, the first `\r`
// belongs to the comment text. The formatter writes the text verbatim and
// then `\n`, which the parser reads as CRLF: the `\r` disappears, so
// `parse(format(x)) != parse(x)` and the output is not a fixed point.
#[test]
fn us103_t_bug_comment_ending_with_cr_trailing() {
    round_trip("dsl 0\n\nplayers {  // x\r\r\n  count: 2\n}\n");
}

#[test]
fn us103_t_bug_comment_ending_with_cr_doc_header_end() {
    round_trip("dsl 0\n\n/// doc\r\r\ngame g {\n  title: \"x\"\n}\n");
    round_trip("// h\r\r\ndsl 0  // t\r\r\n\nplayers {\n  count: 2\n  // ec\r\r\n}\n");
}

#[test]
fn us103_t_bug_comment_ending_with_cr_at_end_of_file() {
    let source = "dsl 0\n\nplayers {\n  count: 2\n}\n// end\r";
    let out = fmt(source);
    assert!(!out.contains('\r'), "the formatter writes LF only: {out:?}");
    assert_eq!(fmt(&out), out);
}

// ----- ASTs not produced by the parser -----

/// A program whose only invariant has the expression `expr` (JSON of
/// section 13.3, without spans).
fn program_with(expr: Value) -> Program {
    let mut v = to_json(&parse_ok("dsl 0\n\ninvariants {\n  invariant x: true\n}\n"));
    strip_spans(&mut v);
    v["invariants"][0]["expr"] = expr;
    serde_json::from_value(v).expect("the AST deserialises")
}

fn int(v: u64) -> Value {
    json!({"node": "int", "value": v})
}
fn name(n: &str) -> Value {
    json!({"node": "name", "name": n})
}
fn bin(op: &str, l: Value, r: Value) -> Value {
    json!({"node": "binary", "op": op, "left": l, "right": r})
}
fn un(op: &str, e: Value) -> Value {
    json!({"node": "unary", "op": op, "operand": e})
}

/// Removes `paren` nodes, so trees can be compared by meaning.
fn without_parens(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            if map.get("node") == Some(&json!("paren")) {
                return without_parens(&map["expr"]);
            }
            Value::Object(
                map.iter()
                    .filter(|(k, _)| k.as_str() != "span")
                    .map(|(k, x)| (k.clone(), without_parens(x)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(without_parens).collect()),
        other => other.clone(),
    }
}

// US-103 section 3.10: for an AST without the parentheses that precedence
// needs, the formatter adds them, so the text keeps the meaning.
#[test]
fn us103_t_adds_parentheses_that_precedence_needs() {
    let cases = [
        ("(1 + 2) * 3", bin("*", bin("+", int(1), int(2)), int(3))),
        ("1 - (2 - 3)", bin("-", int(1), bin("-", int(2), int(3)))),
        ("1 / (2 * 3)", bin("/", int(1), bin("*", int(2), int(3)))),
        ("-(a + b)", un("-", bin("+", name("a"), name("b")))),
        ("not (a and b)", un("not", bin("and", name("a"), name("b")))),
        (
            "(a + b).x",
            json!({"node": "attr", "object": bin("+", name("a"), name("b")), "attr": "x"}),
        ),
        (
            "(a == b) == c",
            bin("==", bin("==", name("a"), name("b")), name("c")),
        ),
        (
            "(a or b) and c",
            bin("and", bin("or", name("a"), name("b")), name("c")),
        ),
        (
            "a or (b and c)",
            bin("or", name("a"), bin("and", name("b"), name("c"))),
        ),
        (
            "(a < b) in 1 to 2",
            json!({"node": "in_range", "value": bin("<", name("a"), name("b")), "min": int(1), "max": int(2)}),
        ),
        ("not (a < b)", un("not", bin("<", name("a"), name("b")))),
    ];
    let mut failures = vec![];
    for (what, expr) in cases {
        let program = program_with(expr.clone());
        let text = rs_dsl::format(&program);
        match rs_dsl::parse(&text) {
            Err(d) => failures.push(format!(
                "{what}: the text does not parse ({:?}): {text}",
                d.code
            )),
            Ok(back) => {
                let got = without_parens(&to_json(&back)["invariants"][0]["expr"]);
                if got != without_parens(&expr) {
                    failures.push(format!("{what}: the meaning changed: {text}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// US-103 N-8: `format` never panics, even on an AST no source can produce.
#[test]
fn us103_t_format_never_panics_on_odd_trees() {
    let odd = [
        json!({"node": "int", "value": i64::MAX}),
        json!({"node": "int", "value": -5}),
        name(""),
        name("Not An Identifier"),
        json!({"node": "call", "callee": "f", "args": []}),
        json!({"node": "comprehension", "callee": "all", "args": [], "body": name("x"), "var": "x", "over": json!({"node": "range", "min": int(1), "max": int(0)}), "filter": null}),
        un("not", un("not", un("-", un("-", int(0))))),
    ];
    for expr in odd {
        let _ = rs_dsl::format(&program_with(expr));
    }
    let mut v = to_json(&parse_ok(EVERYTHING));
    strip_spans(&mut v);
    v["header_comments"] = json!(["line\nbreak", "\r", ""]);
    v["end_comments"] = json!(["/", "/ doc?"]);
    v["components"][0]["values"] = json!([]);
    v["components"][0]["doc"] = json!("");
    let program: Program = serde_json::from_value(v).expect("deserialises");
    let _ = rs_dsl::format(&program);
}

// ----- depth (N-8) -----

// US-103 N-8: the deepest files the parser accepts format on a 1 MiB
// stack (the main thread on Windows), in a debug build.
#[test]
fn us103_t_deepest_files_format_on_a_small_stack() {
    on_stack(WINDOWS_MAIN_STACK, || {
        for (what, source) in deep_expressions(rs_dsl::MAX_DEPTH as usize - 1) {
            let ast = rs_dsl::parse(&source).unwrap_or_else(|d| panic!("{what}: {d:?}"));
            let out = rs_dsl::format(&ast);
            let again = rs_dsl::parse(&out).unwrap_or_else(|d| panic!("{what}: {d:?}\n{out}"));
            assert!(again == ast, "{what}: parse(format(x)) != parse(x)");
            assert_eq!(rs_dsl::format(&again), out, "{what}");
        }
    });
}

// US-103: `format_source` reports the parser's first error, unchanged.
#[test]
fn us103_t_format_source_reports_the_parse_error() {
    for source in [
        "dsl 1\n",
        "",
        "players {\n}\n",
        "dsl 0\n\nplayers {\n  count: 2\n",
        "dsl 0\n\nzones {\n  zone z { visibility: public public }\n}\n",
        "/// doc\ndsl 0\n",
        "dsl 0\n\ninvariants {\n  invariant x: a and b or c\n}\n",
    ] {
        let from_parse = rs_dsl::parse(source).expect_err("the file is invalid");
        let from_format = rs_dsl::format_source(source).expect_err("the file is invalid");
        assert_eq!(from_format, from_parse, "{source:?}");
    }
}
