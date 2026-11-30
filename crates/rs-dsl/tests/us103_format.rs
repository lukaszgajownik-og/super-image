//! US-103 D-5: the formatter, against the examples, the spec corpus and the
//! rules of section 3.10 of `docs/dsl-spec.md`.
//!
//! The property tests (generated programs and mutations) are in
//! `us103_props.rs`.

mod common;
mod tester_common;

use rs_dsl::ast::{BinaryOp, Expr, UnaryOp};
use rs_dsl::{Program, format, format_source, parse};
use serde_json::Value;

const CORPUS: &str = include_str!("data/spec_corpus.json");

/// Formats `source` and checks the two properties of US-103 on the way:
/// `parse(format(x)) == parse(x)` and `format(format(x)) == format(x)`.
fn try_fmt(source: &str) -> Result<String, String> {
    let program = parse(source).map_err(|d| format!("the source does not parse: {d}"))?;
    let text = format(&program);
    let again = parse(&text)
        .map_err(|d| format!("the formatted text does not parse: {d}\n--- text ---\n{text}"))?;
    if again != program {
        return Err(format!(
            "parse(format(x)) != parse(x)\n--- source ---\n{source}\n--- text ---\n{text}"
        ));
    }
    if format(&again) != text {
        return Err(format!("format is not idempotent\n--- text ---\n{text}"));
    }
    Ok(text)
}

fn fmt(source: &str) -> String {
    try_fmt(source).unwrap_or_else(|e| panic!("{e}"))
}

/// A whole file around the given `components`, `zones` and `actions` items,
/// so that the rule tests stay short.
fn file(components: &str, zones: &str, actions: &str) -> String {
    let mut s = String::from("dsl 0\n\ngame g {\n  title: \"G\"\n}\n\nplayers {\n  count: 2\n}\n");
    if !components.is_empty() {
        s.push_str(&format!("\ncomponents {{\n{components}}}\n"));
    }
    if !zones.is_empty() {
        s.push_str(&format!("\nzones {{\n{zones}}}\n"));
    }
    s.push_str("\nturn {\n  order: seats\n  step main { choose: a }\n}\n");
    if !actions.is_empty() {
        s.push_str(&format!("\nactions {{\n{actions}}}\n"));
    }
    s
}

/// The lines of `text` between the line that starts with `from` (trimmed)
/// and the next line with the same indentation, both included.
fn excerpt(text: &str, from: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.trim_start().starts_with(from))
        .unwrap_or_else(|| panic!("no line starts with {from:?} in\n{text}"));
    let indent = lines[start].len() - lines[start].trim_start().len();
    if lines[start].trim_end().ends_with('{') || lines[start].trim_end().ends_with('(') {
        let end = (start + 1..lines.len())
            .find(|&i| {
                let l = lines[i];
                !l.trim().is_empty() && l.len() - l.trim_start().len() == indent
            })
            .unwrap_or(start);
        lines[start..=end].join("\n")
    } else {
        lines[start].to_owned()
    }
}

// ---------------------------------------------------------------------------
// Acceptance: the examples and the spec corpus.
// ---------------------------------------------------------------------------

// US-103 D-5: Nim and War are in canonical form, so `format(parse(x)) == x`
// byte for byte (section 13.1).
#[test]
fn us103_nim_and_war_come_back_byte_for_byte() {
    for path in common::EXAMPLES {
        let source = common::read(path);
        let program = tester_common::parse_ok(&source);
        assert_eq!(format(&program), source, "{path} is not in canonical form");
        assert_eq!(fmt(&source), source);
    }
}

fn corpus_sources(part: &str) -> Vec<(String, String)> {
    let corpus: Value = serde_json::from_str(CORPUS).expect("spec_corpus.json is JSON");
    corpus[part]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|e| {
            let label = format!("{part} {} line {}", e["name"], e["line"]);
            let source = match (e["source"].as_str(), e["source_hex"].as_str()) {
                (Some(s), _) => s.to_owned(),
                (None, Some(hex)) => {
                    let bytes: Vec<u8> = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
                        .collect();
                    // Invalid UTF-8 (E1003) has nothing to format.
                    String::from_utf8(bytes).ok()?
                }
                (None, None) => common::read(e["path"].as_str()?),
            };
            Some((label, source))
        })
        .collect()
}

// US-103 D-5: every DSL code block of the spec that the parser reads is in
// canonical form (section 1: "Code examples are in the canonical form
// produced by the formatter"), so the formatter gives it back unchanged.
#[test]
fn us103_spec_fragments_are_canonical() {
    let mut checked = 0;
    let mut failures = Vec::new();
    for (label, source) in corpus_sources("fragments") {
        let Ok(program) = parse(&source) else {
            // Constructs of US-207, read from US-208 on (spec_corpus.rs).
            continue;
        };
        checked += 1;
        let text = format(&program);
        if text != source {
            failures.push(format!(
                "{label}:\n--- source ---\n{source}--- formatted ---\n{text}"
            ));
        }
    }
    assert!(checked >= 25, "only {checked} fragments checked");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// US-103 D-5: every input of the spec corpus that parses (cases, fragments,
// examples, many not canonical) satisfies both properties of US-103.
#[test]
fn us103_every_valid_corpus_input_round_trips() {
    let mut checked = 0;
    for part in ["cases", "fragments", "examples"] {
        for (label, source) in corpus_sources(part) {
            if parse(&source).is_err() {
                continue;
            }
            checked += 1;
            match try_fmt(&source) {
                Ok(text) => assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{label}"),
                Err(e) => panic!("{label}: {e}"),
            }
        }
    }
    assert!(checked >= 70, "only {checked} inputs checked");
}

// US-103 D-5: the fixtures of the parser's tests, with comments, doc
// comments and annotations in many places, satisfy both properties.
#[test]
fn us103_parser_fixtures_round_trip() {
    for source in [tester_common::EVERYTHING, tester_common::SMALL] {
        fmt(source);
    }
}

// US-103 D-5: `format_source` is `parse` then `format`, and returns the
// parse error of a file that does not parse.
#[test]
fn us103_format_source_parses_then_formats() {
    let source = tester_common::EVERYTHING;
    assert_eq!(
        format_source(source).unwrap(),
        format(&tester_common::parse_ok(source))
    );
    assert_eq!(
        format_source("dsl 1\n").unwrap_err().code,
        rs_dsl::Code::E1001
    );
    assert_eq!(
        format_source("dsl 0\nzones {}\n").unwrap_err().code,
        rs_dsl::Code::E1010
    );
}

// ---------------------------------------------------------------------------
// Section 3.10, rule by rule.
// ---------------------------------------------------------------------------

// US-103 D-5: indentation, spaces, tabs, blank lines after `{`, before `}`
// and between items are normalised (sections 3.3 and 3.10).
#[test]
fn us103_whitespace_is_normalised() {
    let messy = "\n\n// c\n   dsl 0\ngame   g{\n\n\ttitle :   \"G\"\n\n}\nplayers{count:2}\nzones {\n\n  zone a{visibility:public}\n\n\n\n      zone b{ visibility : public }\n\n}\n";
    assert_eq!(
        fmt(messy),
        "// c\ndsl 0\n\ngame g {\n  title: \"G\"\n}\n\nplayers {\n  count: 2\n}\n\n\
         zones {\n  zone a { visibility: public }\n\n  zone b { visibility: public }\n}\n"
    );
}

// US-103 D-5: no trailing whitespace, no tabs, LF line ends and one final
// newline (section 3.10), also for CRLF input with a byte order mark.
#[test]
fn us103_output_has_lf_no_tabs_no_trailing_whitespace() {
    let source = tester_common::war()
        .replace('\n', "\r\n")
        .replace("  ", "\t");
    let text = format_source(&format!("\u{feff}{source}")).unwrap();
    assert_eq!(text, tester_common::war());
    for source in [tester_common::EVERYTHING, tester_common::nim()] {
        let text = fmt(source);
        assert!(!text.contains('\t') && !text.contains('\r'));
        assert!(text.lines().all(|l| l == l.trim_end()), "{text}");
        assert!(text.ends_with("}\n") || text.ends_with("file\n"));
    }
}

// US-103 D-5: a block with one plain item is one line when it fits; a
// section or statement block never is (section 3.10).
#[test]
fn us103_one_line_blocks() {
    let text = fmt(&file(
        "",
        "  zone a {\n    visibility: public\n  }\n  zone   b   {visibility:hidden}\n",
        "  action a {\n    require {\n      true\n    }\n  }\n  action b { effect { let x = 1 } }\n",
    ));
    assert_eq!(excerpt(&text, "zone a"), "  zone a { visibility: public }");
    assert_eq!(excerpt(&text, "zone b"), "  zone b { visibility: hidden }");
    // Nested one-line blocks: the whole action is one line.
    assert_eq!(
        excerpt(&text, "action a"),
        "  action a { require { true } }"
    );
    // `effect` is a statement block: always multi-line, and so is `b`.
    assert_eq!(
        excerpt(&text, "action b"),
        "  action b {\n    effect {\n      let x = 1\n    }\n  }"
    );
    // A section block is never one line.
    assert!(text.contains("players {\n  count: 2\n}\n"));
}

// US-103 D-5: a block whose single item has a comment, a doc comment or an
// annotation, or with a comment before its `}`, is multi-line.
#[test]
fn us103_one_line_block_needs_a_plain_item() {
    let text = fmt(&file(
        "",
        "  zone a {\n    // why\n    visibility: public\n  }\n  zone b {\n    @assume A1 \"x\"\n    visibility: public\n  }\n  zone c {\n    visibility: public  // after\n  }\n  zone d {\n    visibility: public\n    // end\n  }\n",
        "",
    ));
    assert_eq!(
        excerpt(&text, "zone a"),
        "  zone a {\n    // why\n    visibility: public\n  }"
    );
    assert_eq!(
        excerpt(&text, "zone b"),
        "  zone b {\n    @assume A1 \"x\"\n    visibility: public\n  }"
    );
    assert_eq!(
        excerpt(&text, "zone c"),
        "  zone c {\n    visibility: public  // after\n  }"
    );
    assert_eq!(
        excerpt(&text, "zone d"),
        "  zone d {\n    visibility: public\n    // end\n  }"
    );
}

// US-103 D-5: a one-line block that would be longer than 100 columns is
// written over three lines; exactly 100 columns still fits (section 3.10).
#[test]
fn us103_one_line_block_width_limit() {
    // Names have at most 64 characters (section 3.6), so `per` makes up
    // the width: `  zone <64> per k { visibility: public }` is 100 columns.
    let a = format!("{}a", "z".repeat(63));
    let b = format!("{}b", "z".repeat(63));
    let text = fmt(&file(
        "",
        &format!(
            "  zone {a} per k {{ visibility: public }}\n  zone {b} per kk {{ visibility: public }}\n"
        ),
        "",
    ));
    let one = format!("  zone {a} per k {{ visibility: public }}");
    assert_eq!(one.chars().count(), 100);
    assert!(text.contains(&format!("{one}\n")));
    assert!(text.contains(&format!(
        "  zone {b} per kk {{\n    visibility: public\n  }}\n"
    )));
}

// US-103 D-5: comments do not count towards the width (section 3.10).
#[test]
fn us103_comments_do_not_count_towards_the_width() {
    let comment = "c".repeat(120);
    let text = fmt(&file(
        "",
        &format!("  zone a {{  //{comment}\n    visibility: public\n  }}\n"),
        "",
    ));
    assert_eq!(
        excerpt(&text, "zone a"),
        format!("  zone a {{ visibility: public }}  //{comment}")
    );
}

// US-103 D-5: lists that fit are one line and lose a trailing comma; lists
// that do not fit have one element per line with a trailing comma, or are
// broken after commas for `choose:` (section 3.10).
#[test]
fn us103_lists_one_line_or_broken() {
    let long: Vec<String> = (1..=8).map(|i| format!("value_number_{i}")).collect();
    let components = format!(
        "  enum short {{\n    a,\n    b,\n  }}\n  enum long {{ {} }}\n  card c(x: short, y: long,) {{ start: pile }}\n",
        long.join(", ")
    );
    let params: Vec<String> = (1..=5)
        .map(|i| format!("parameter_{i}: int 1 to 9"))
        .collect();
    let actions = format!(
        "  action a({}) {{\n    require {{ true }}\n  }}\n",
        params.join(", ")
    );
    let mut source = file(
        &components,
        "  zone pile { visibility: public }\n",
        &actions,
    );
    let names: Vec<String> = (1..=8).map(|i| format!("action_number_{i}")).collect();
    source = source.replace("choose: a", &format!("choose: a, {}", names.join(", ")));
    let text = fmt(&source);
    assert_eq!(excerpt(&text, "enum short"), "  enum short { a, b }");
    assert_eq!(
        excerpt(&text, "enum long"),
        format!(
            "  enum long {{\n{}\n  }}",
            long.iter()
                .map(|v| format!("    {v},"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    );
    assert_eq!(
        excerpt(&text, "card c"),
        "  card c(x: short, y: long) { start: pile }"
    );
    let action = format!(
        "\n  action a(\n{}\n  ) {{\n    require {{ true }}\n  }}\n",
        params
            .iter()
            .map(|p| format!("    {p},"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(text.contains(&action), "{text}");
    let mut choose = String::from("  step main {\n    choose: a,\n");
    for (i, n) in names.iter().enumerate() {
        let comma = if i + 1 < names.len() { "," } else { "" };
        choose.push_str(&format!("      {n}{comma}\n"));
    }
    choose.push_str("  }");
    assert_eq!(excerpt(&text, "step main"), choose);
}

// US-103 D-5: when a list is broken, the trailing comment of the item goes
// on the last line of the list, where it keeps its place (section 3.10).
#[test]
fn us103_trailing_comment_of_a_broken_list() {
    let long: Vec<String> = (1..=8).map(|i| format!("value_number_{i}")).collect();
    let params: Vec<String> = (1..=5)
        .map(|i| format!("parameter_{i}: int 1 to 9"))
        .collect();
    let source = file(
        &format!("  enum long {{ {} }}  // enum\n", long.join(", ")),
        "",
        &format!(
            "  action a({}) {{  // action\n    require {{ true }}\n  }}\n",
            params.join(", ")
        ),
    );
    let text = fmt(&source);
    assert!(
        text.contains("    value_number_8,\n  }  // enum\n"),
        "{text}"
    );
    assert!(
        text.contains("    parameter_5: int 1 to 9,\n  ) {  // action\n"),
        "{text}"
    );
}

// US-103 D-5: expressions are never broken: a long one stays on one line
// beyond 100 columns, and line breaks inside parentheses are removed
// (section 3.10).
#[test]
fn us103_expressions_are_never_broken() {
    let terms: Vec<String> = (1..=12).map(|i| format!("count(zone_{i})")).collect();
    let long = terms.join(" + ");
    let broken = terms.join(" +\n      ");
    let source = file(
        "",
        "",
        &format!(
            "  action a {{\n    require {{\n      ({broken}) > 0\n    }}\n    effect {{\n      let x = max(1,\n        2)\n    }}\n  }}\n"
        ),
    );
    let text = fmt(&source);
    // Too long for a one-line `require` block, so the block has three lines,
    // and the expression stays on one line of more than 100 columns.
    let line = format!("      ({long}) > 0");
    assert!(line.chars().count() > 100);
    assert!(
        text.contains(&format!("\n    require {{\n{line}\n    }}\n")),
        "{text}"
    );
    assert!(text.contains("\n      let x = max(1, 2)\n"), "{text}");
}

// US-103 D-5: an edge row longer than 100 columns breaks after a comma,
// the continuation indented one level (section 3.10).
#[test]
fn us103_long_edge_rows_break_after_a_comma() {
    let a = format!("north_{}", "n".repeat(50));
    let b = format!("south_{}", "s".repeat(50));
    let source = file("", "", "").replace(
        "\nturn {",
        &format!(
            "\nboard {{\n  graph map {{\n    node city {{ {a}, {b} }}\n    edge road {{ short: {a}, {b} }}\n  }}\n}}\n\nturn {{"
        ),
    );
    let text = fmt(&source);
    assert!(
        text.contains(&format!(
            "    edge road {{\n      short: {a},\n        {b}\n    }}\n"
        )),
        "{text}"
    );
    // The node list is broken too.
    assert!(text.contains(&format!(
        "    node city {{\n      {a},\n      {b},\n    }}\n"
    )));
}

// US-103 D-5: integer literals from 1_000 up are grouped by three with `_`
// (section 3.10), in expressions, players and goals.
#[test]
fn us103_integer_literals_are_grouped() {
    let source = "dsl 0\n\nparams {\n  param big: int 1 to 1000000 = 10_00\n  param small: int -999 to 999 = 0\n}\n\nplayers {\n  count: 2 to 1000\n}\n\ngoals {\n  goal g: x(1000) >= 1000%\n  goal h: y in -1500pp to 1_5_0_0pp\n}\n";
    assert_eq!(
        fmt(source),
        "dsl 0\n\nparams {\n  param big: int 1 to 1_000_000 = 1_000\n  param small: int -999 to 999 = 0\n}\n\nplayers {\n  count: 2 to 1_000\n}\n\ngoals {\n  goal g: x(1_000) >= 1_000%\n  goal h: y in -1_500pp to 1_500pp\n}\n"
    );
}

// US-103 D-5: `count: N to N` is `count: N`; `ordered: false` is not
// written, unless a comment is attached to it (section 3.10).
#[test]
fn us103_default_booleans_and_single_counts() {
    let source = file(
        "",
        "  zone a {\n    visibility: public\n    ordered: false\n  }\n  zone b {\n    visibility: public\n    ordered: false  // kept\n  }\n",
        "",
    )
    .replace("count: 2", "count: 3 to 3");
    let text = fmt(&source);
    assert!(text.contains("  count: 3\n"));
    assert_eq!(excerpt(&text, "zone a"), "  zone a { visibility: public }");
    assert_eq!(
        excerpt(&text, "zone b"),
        "  zone b {\n    visibility: public\n    ordered: false  // kept\n  }"
    );
}

// US-103 D-5: empty sections and empty `require` blocks are removed, unless
// a comment is attached; empty `cost`, `effect` and `final` blocks are kept,
// because the AST tells them from absent ones (section 3.10).
#[test]
fn us103_empty_blocks() {
    let source = format!(
        "{}\ninvariants {{\n}}\n\ngoals {{  // none yet\n}}\n",
        file(
            "",
            "",
            "  action a {\n    require {\n    }\n    cost {\n    }\n    effect {\n      // nothing\n    }\n  }\n  action b {\n    // a comment\n    require {\n    }\n  }\n",
        )
    );
    let text = fmt(&source);
    assert!(!text.contains("invariants"), "{text}");
    assert!(text.ends_with("\ngoals {  // none yet\n}\n"), "{text}");
    assert_eq!(
        excerpt(&text, "action a"),
        "  action a {\n    cost {\n    }\n    effect {\n      // nothing\n    }\n  }"
    );
    assert_eq!(
        excerpt(&text, "action b"),
        "  action b {\n    // a comment\n    require {\n    }\n  }"
    );
    let program = parse(&text).unwrap();
    assert_eq!(program.actions[0].cost, Some(Vec::new()));
}

// US-103 D-5: strings keep their text through the escapes of section 3.8.
#[test]
fn us103_strings_are_escaped() {
    let source = "dsl 0\n\n@assume A7 \"Tab\there, \\\"quotes\\\", back\\\\slash, line\\nbreak, ünï 🎲.\"\ngame g {\n  title: \"\\\"G\\\" \\\\ \\n\"\n}\n";
    let text = fmt(source);
    assert_eq!(text, source);
    let program = parse(&text).unwrap();
    assert_eq!(program.game.as_ref().unwrap().title, "\"G\" \\ \n");
    assert_eq!(
        program.game.unwrap().assume[0].text,
        "Tab\there, \"quotes\", back\\slash, line\nbreak, ünï 🎲."
    );
}

// US-103 D-5: comments keep their text and their place where they have
// one; comments without a place of their own go above their item
// (section 13.1); the lines above an item come in the order of 3.10.
#[test]
fn us103_comments_keep_their_place() {
    let source = "// file\ndsl 0 // header\n// above game\n/// Doc line one.\n///\n///   indented\n@assume A1 \"a\"\ngame g { // after brace\n  title: \"G\"   //title\n  // end of game\n}\n\nplayers {\n  count: 2\n}\n\ncomponents {\n  enum e { a, // inside\n    b }\n  card c(x: int 1 to (2 // in parens\n  )) { start: z }\n}\n\nactions {\n  action a {\n    effect {\n      if true { let x = 1 } else if false { // else-if\n        let y = 2\n      } else {\n        let z = 3\n        // end of else\n      } // after if\n    }\n  }\n}\n////four\n";
    let text = fmt(source);
    assert_eq!(
        text,
        "// file\ndsl 0  // header\n\n// above game\n/// Doc line one.\n///\n///   indented\n@assume A1 \"a\"\ngame g {  // after brace\n  title: \"G\"  //title\n  // end of game\n}\n\nplayers {\n  count: 2\n}\n\ncomponents {\n  // inside\n  enum e { a, b }\n  // in parens\n  card c(x: int 1 to (2)) { start: z }\n}\n\nactions {\n  action a {\n    effect {\n      // else-if\n      // after if\n      if true {\n        let x = 1\n      } else if false {\n        let y = 2\n      } else {\n        let z = 3\n        // end of else\n      }\n    }\n  }\n}\n\n////four\n"
    );
}

// US-103 D-5: `not`, unary minus and the binary operators are spaced as in
// section 3.10, and the parentheses of the source are kept.
#[test]
fn us103_operator_spacing_and_parentheses() {
    let source = file(
        "",
        "",
        "  action a {\n    require { not(x==1)and-y<=- 2 and (a)  }\n    effect {\n      s(actor)+=-(1+2)*3 mod 4/ 5\n      let v=top( pile ( p ) ) . rank . x\n      for i in 1  to  3 {\n        let w=all( c>0 for c in 1 to i)\n      }\n    }\n  }\n",
    );
    let text = fmt(&source);
    assert_eq!(
        excerpt(&text, "require"),
        "    require { not (x == 1) and -y <= -2 and (a) }"
    );
    assert!(text.contains("\n      s(actor) += -(1 + 2) * 3 mod 4 / 5\n"));
    assert!(text.contains("\n      let v = top(pile(p)).rank.x\n"));
    assert!(
        text.contains("\n      for i in 1 to 3 {\n        let w = all(c > 0 for c in 1 to i)\n")
    );
}

// ---------------------------------------------------------------------------
// ASTs that the parser did not build.
// ---------------------------------------------------------------------------

fn name(n: &str) -> Expr {
    Expr::Name {
        name: n.to_owned(),
        span: Default::default(),
    }
}

fn bin(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
        span: Default::default(),
    }
}

/// The AST as JSON without spans and without `paren` nodes.
fn without_parens(v: &Value) -> Value {
    match v {
        Value::Object(map) if map.get("node") == Some(&Value::from("paren")) => {
            without_parens(&map["expr"])
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| k.as_str() != "span")
                .map(|(k, x)| (k.clone(), without_parens(x)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_parens).collect()),
        other => other.clone(),
    }
}

fn with_invariant(expr: Expr) -> Program {
    let mut program = tester_common::parse_ok("dsl 0\n\ninvariants {\n  invariant i: true\n}\n");
    program.invariants[0].expr = expr;
    program
}

// US-103 D-5: for an AST without the parentheses that precedence needs
// (built in code or read from JSON), the formatter adds them, so the text
// parses back to the same tree up to `paren` nodes (section 3.10).
#[test]
fn us103_missing_parentheses_are_added() {
    use BinaryOp::*;
    let cases = [
        (
            bin(Mul, bin(Add, name("a"), name("b")), name("c")),
            "(a + b) * c",
        ),
        (
            bin(Sub, name("a"), bin(Sub, name("b"), name("c"))),
            "a - (b - c)",
        ),
        (
            bin(Sub, bin(Sub, name("a"), name("b")), name("c")),
            "a - b - c",
        ),
        (
            bin(Or, name("a"), bin(And, name("b"), name("c"))),
            "a or (b and c)",
        ),
        (
            bin(And, bin(And, name("a"), name("b")), name("c")),
            "a and b and c",
        ),
        (
            bin(And, name("a"), bin(And, name("b"), name("c"))),
            "a and (b and c)",
        ),
        (
            bin(Lt, bin(Lt, name("a"), name("b")), name("c")),
            "(a < b) < c",
        ),
        (
            Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(bin(Add, name("a"), name("b"))),
                span: Default::default(),
            },
            "-(a + b)",
        ),
        (
            Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(bin(Or, name("a"), name("b"))),
                span: Default::default(),
            },
            "not (a or b)",
        ),
        (
            Expr::Attr {
                object: Box::new(bin(Add, name("a"), name("b"))),
                attr: "x".to_owned(),
                span: Default::default(),
            },
            "(a + b).x",
        ),
        (
            Expr::InRange {
                value: Box::new(bin(Eq, name("a"), name("b"))),
                min: Box::new(name("c")),
                max: Box::new(name("d")),
                span: Default::default(),
            },
            "(a == b) in c to d",
        ),
    ];
    for (expr, expected) in cases {
        let program = with_invariant(expr);
        let text = format(&program);
        assert!(
            text.contains(&format!("  invariant i: {expected}\n")),
            "expected {expected}, got\n{text}"
        );
        let back = tester_common::parse_ok(&text);
        assert_eq!(
            without_parens(&tester_common::to_json(&back)),
            without_parens(&tester_common::to_json(&program)),
            "{expected}"
        );
        assert_eq!(format(&back), text);
    }
}

// US-103 D-5 N-8: the formatter does not panic on ASTs that no text can
// produce; it writes its best attempt.
#[test]
fn us103_odd_asts_do_not_panic() {
    let mut program = tester_common::parse_ok(tester_common::EVERYTHING);
    program.invariants[0].expr = Expr::Range {
        min: Box::new(name("a")),
        max: Box::new(name("b")),
        span: Default::default(),
    };
    program.dsl = 7;
    if let rs_dsl::ast::Component::Enum(e) = &mut program.components[0] {
        e.values.clear();
    }
    program.players = Some(rs_dsl::ast::Players {
        min: u64::MAX,
        max: 0,
        property_trivia: Default::default(),
        span: Default::default(),
    });
    program.params[0].default = Expr::Int {
        value: i64::MIN,
        span: Default::default(),
    };
    let text = format(&program);
    assert!(text.starts_with("// header comment\ndsl 7"));
    assert!(text.contains("count: 18_446_744_073_709_551_615 to 0"));
    assert!(text.contains("= -9_223_372_036_854_775_808\n"));
}

// ---------------------------------------------------------------------------
// Fix round: rulings of the lexer and parser that the formatter needs.
// ---------------------------------------------------------------------------

// US-103 D-5 section 3.4: `///` after code is E1031 in every place: such a
// comment could not keep its place (the formatter would write it on a line
// of its own, where it is a doc comment).
#[test]
fn us103_doc_comment_after_code_is_e1031() {
    let places = [
        "dsl 0  /// header\n",
        "dsl 0\n\ncomponents {\n  enum e { a, /// x\n  b }\n}\n",
        "dsl 0\n\nzones {\n  zone z {\n    visibility: public\n  }  /// done\n}\n",
        "dsl 0\n\nzones {\n  zone z { visibility: public }  /// x\n}\n",
        "dsl 0\n\ninvariants {\n  invariant i: (1 ///\n  ) == 1\n}\n",
        "dsl 0\n\nsetup {\n  if true {\n    let x = 1\n  } else {  /// e\n    let y = 1\n  }\n}\n",
        "dsl 0\n\nplayers {\n  count: 2\n}  /// s\n",
        "dsl 0\n\nplayers {\n  count: 2\n}  ///}\n",
        "dsl 0\n\nplayers {\n  count: 2  ///\n}\n",
    ];
    for source in places {
        let d = parse(source).expect_err(source);
        assert_eq!(d.code, rs_dsl::Code::E1031, "{source}: {d}");
        assert_eq!(
            d.help.as_deref(),
            Some("use `//` for a comment after code"),
            "{source}"
        );
    }
    // Four slashes after code are an ordinary comment; a string is not a
    // comment.
    fmt("dsl 0\n\nplayers {\n  count: 2  //// four\n}\n");
    fmt("dsl 0\n\ngame g {\n  title: \"a /// b\"\n}\n");
}

// US-103 D-5 sections 3.1 and 13.1: a final `\r` is not part of the text of
// a comment or doc comment, wherever it stands, so the formatter writes LF
// only and the text round-trips.
#[test]
fn us103_final_carriage_return_is_not_comment_text() {
    let sources = [
        "dsl 0\n\nplayers {  // x\r\r\n  count: 2\n}\n",
        "dsl 0\n\n/// doc\r\r\ngame g {\n  title: \"x\"\n}\n",
        "// h\r\r\ndsl 0  // t\r\r\n\nplayers {\n  count: 2\n  // ec\r\r\n}\n",
        "dsl 0\n\nplayers {\n  count: 2\n}\n// end\r",
        "dsl 0\n\nplayers {\n  count: 2  //\r\r\r\n}\n",
    ];
    for source in sources {
        let text = fmt(source);
        assert!(!text.contains('\r'), "{text:?}");
    }
    let p =
        parse("// h\r\r\ndsl 0  // t\r\r\n\nplayers {\n  count: 2  //\r\r\r\n}\n// end\r").unwrap();
    assert_eq!(p.header_comments, [" h"]);
    assert_eq!(p.header_trailing_comment.as_deref(), Some(" t"));
    assert_eq!(p.end_comments, [" end"]);
    let count = &p.players.unwrap().property_trivia["count"];
    assert_eq!(count.trivia.trailing_comment.as_deref(), Some(""));
    // A `\r` inside the text stays.
    assert_eq!(
        parse("// a\rb\ndsl 0\n").unwrap().header_comments,
        [" a\rb"]
    );
}

// US-103 D-5 section 13.1: an empty `require` without trivia is not in the
// AST, so the block after it is the first item of the action and has no
// blank line before it; with trivia the `require` stays, and so does the
// blank line.
#[test]
fn us103_blank_line_after_an_empty_require() {
    let text = fmt(
        "dsl 0\n\nactions {\n  action a {\n    require {\n    }\n\n    effect {\n    }\n  }\n}\n",
    );
    assert_eq!(
        text,
        "dsl 0\n\nactions {\n  action a {\n    effect {\n    }\n  }\n}\n"
    );
    assert!(parse(&text).unwrap().actions[0].property_trivia.is_empty());
    fmt(
        "dsl 0\n\nactions {\n  action a {\n    require {\n    }\n\n    // c\n    cost {\n    }\n  }\n}\n",
    );
    let kept = "dsl 0\n\nactions {\n  action a {\n    require {  // t\n    }\n\n    effect {\n    }\n  }\n}\n";
    assert_eq!(fmt(kept), kept);
}
