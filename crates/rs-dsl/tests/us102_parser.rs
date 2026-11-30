//! US-102 D-5 D-9 N-8: the parser reads the text syntax of US-101 and
//! returns the canonical AST of section 13 with its trivia; the AST examples
//! of the spec hold; no input makes it panic.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads docs/dsl-spec.md and games/ from the repository"
)]

mod common;

use serde_json::{Value, json};

fn parse(src: &str) -> rs_dsl::Program {
    rs_dsl::parse(src).unwrap_or_else(|d| panic!("{d}\n{src}"))
}

fn json_of(src: &str) -> Value {
    common::without_spans(&common::ast_json(&parse(src)))
}

// US-102 D-5 D-9: both examples parse, with the language version.
#[test]
fn both_examples_parse_to_a_json_ast() {
    for path in common::EXAMPLES {
        let program = parse(&common::read(path));
        assert_eq!(program.dsl, rs_dsl::DSL_VERSION, "{path}");
        assert!(program.game.is_some(), "{path}");
        let text = serde_json::to_string(&program).expect("serialises");
        assert!(text.starts_with("{\"dsl\":0,"), "{path}");
    }
}

/// The JSON code block that follows the heading `heading` in the spec.
fn spec_json(heading: &str) -> Value {
    let spec = common::read("docs/dsl-spec.md");
    let (_, _, body) = common::code_blocks(&spec)
        .into_iter()
        .find(|(h, lang, _)| h.starts_with(heading) && lang == "json")
        .unwrap_or_else(|| panic!("no json block under {heading}"));
    serde_json::from_str(&body).expect("the block is JSON")
}

// US-102 D-5: the AST of Nim's `take` is the example of section 13.3
// (which leaves out spans and trivia).
#[test]
fn nim_take_is_the_example_of_section_13_3() {
    let nim = common::ast_json(&parse(&common::read("games/nim/nim.rsm")));
    let take = common::comparable(&nim["actions"][0]);
    // The example also shows the empty fields of section 13.4 (US-207),
    // which rs-dsl has from US-208 on; `comparable` leaves them out.
    assert_eq!(take, common::comparable(&spec_json("### 13.3")));
}

// US-102 D-5: the root of section 13.2: its keys, and the values it shows
// in full.
#[test]
fn nim_root_is_the_example_of_section_13_2() {
    let nim = json_of(&common::read("games/nim/nim.rsm"));
    let spec = spec_json("### 13.2");
    let keys = |v: &Value| {
        let mut k: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
        k.sort();
        k
    };
    // The root of section 13.4 adds `procedures` (US-207, US-208).
    let mut spec_keys = keys(&spec);
    spec_keys.retain(|k| k != "procedures");
    assert_eq!(keys(&nim), spec_keys);
    assert_eq!(spec["procedures"], json!([]));
    for k in [
        "dsl",
        "players",
        "scoring",
        "header_comments",
        "end_comments",
    ] {
        assert_eq!(nim[k], spec[k], "{k}");
    }
    assert_eq!(nim["game"]["name"], spec["game"]["name"]);
    assert_eq!(nim["turn"]["order"], spec["turn"]["order"]);
    // Section 13.1: the `@assume A1` above `choose:` is in the step.
    assert_eq!(
        nim["turn"]["steps"][0]["property_trivia"],
        json!({"choose": {
            "assume": [{"id": "A1", "text": "A player may not pass. The rules never mention passing."}],
            "comments": [],
            "trailing_comment": null,
            "blank_line_before": false
        }})
    );
}

// US-102 D-5: War's `@assume` above a `for` statement is in that statement.
#[test]
fn war_assumption_is_on_its_statement() {
    let war = json_of(&common::read("games/war/war.rsm"));
    let else_body = &war["actions"][0]["effect"][3]["else"]["body"];
    assert_eq!(else_body[0]["node"], "for");
    assert_eq!(else_body[0]["assume"][0]["id"], "A1");
}

const TRIVIA: &str = r#"// h1
// h2

dsl 0  // version

// before game
/// Doc line 1.
///Doc line 2.
@assume A1 "Game."
game g {  // open game
  // above title
  title: "G"  // after title
  // end of game
}  // after game close

params {

  param a: int 1 to 3 = 1

  // above b
  param b: bool = false  // b
}

components {
  enum colour {  // open list
    red,  // red
    // between
    blue,
  }
}

zones {
  zone z {
    @assume A2 "Visible."
    visibility: public
  }
}

setup {
  // first
  shuffle deck  // s

  move 1 from deck to pile(
    // inside parens
    1)
}

turn {
  order: seats
  step main {
    choose: act,  // act
      pass
  }
}

actions {
  action act {
    // above require
    require {  // open require
      // above cond
      true  // cond
      // end of require
    }
    effect {
      if true {  // open if
        shuffle deck
        // end of if
      } else if false {  // open else if
        shuffle deck
        // end of else if
      } else {
        shuffle deck
        // end of else
      }  // after if
    }
  }
}

// end of file
"#;

// US-102 D-5: comments, doc comments, `@assume` and blank lines are kept
// where section 13.1 puts them, so the formatter (US-103) loses nothing.
#[test]
fn trivia_are_kept_where_section_13_1_puts_them() {
    let a = json_of(TRIVIA);
    assert_eq!(a["header_comments"], json!([" h1", " h2"]));
    assert_eq!(a["header_trailing_comment"], json!(" version"));
    assert_eq!(
        a["section_trivia"]["game"],
        json!({
            "assume": [],
            "comments": [" before game", " after game close"],
            "trailing_comment": " open game",
            "blank_line_before": false,
            "end_comments": [" end of game"]
        })
    );
    assert_eq!(a["game"]["doc"], json!("Doc line 1.\nDoc line 2."));
    assert_eq!(a["game"]["assume"], json!([{"id": "A1", "text": "Game."}]));
    assert_eq!(
        a["game"]["property_trivia"],
        json!({"title": {
            "assume": [],
            "comments": [" above title"],
            "trailing_comment": " after title",
            "blank_line_before": false
        }})
    );
    // The first item of a block never has a blank line before it.
    assert_eq!(a["params"][0]["blank_line_before"], json!(false));
    assert_eq!(a["params"][1]["blank_line_before"], json!(true));
    assert_eq!(a["params"][1]["comments"], json!([" above b"]));
    assert_eq!(a["params"][1]["trailing_comment"], json!(" b"));
    // Comments inside a list go to the item that holds the list.
    assert_eq!(
        a["components"][0]["comments"],
        json!([" open list", " red", " between"])
    );
    assert_eq!(a["components"][0]["values"], json!(["red", "blue"]));
    assert_eq!(
        a["zones"][0]["property_trivia"]["visibility"]["assume"],
        json!([{"id": "A2", "text": "Visible."}])
    );
    assert_eq!(a["setup"][0]["comments"], json!([" first"]));
    assert_eq!(a["setup"][0]["trailing_comment"], json!(" s"));
    assert_eq!(a["setup"][1]["blank_line_before"], json!(true));
    assert_eq!(a["setup"][1]["comments"], json!([" inside parens"]));
    assert_eq!(
        a["turn"]["steps"][0]["property_trivia"]["choose"]["comments"],
        json!([" act"])
    );
    assert_eq!(a["turn"]["steps"][0]["choose"], json!(["act", "pass"]));
    let act = &a["actions"][0];
    assert_eq!(
        act["property_trivia"]["require"],
        json!({
            "assume": [],
            "comments": [" above require"],
            "trailing_comment": " open require",
            "blank_line_before": false,
            "end_comments": [" end of require"]
        })
    );
    assert_eq!(act["require"][0]["node"], json!("bool"));
    assert_eq!(act["require"][0]["comments"], json!([" above cond"]));
    assert_eq!(act["require"][0]["trailing_comment"], json!(" cond"));
    let if_stmt = &act["effect"][0];
    assert_eq!(if_stmt["trailing_comment"], json!(" open if"));
    assert_eq!(
        if_stmt["branches"][0]["end_comments"],
        json!([" end of if"])
    );
    assert_eq!(
        if_stmt["branches"][1]["end_comments"],
        json!([" end of else if"])
    );
    assert_eq!(if_stmt["else"]["end_comments"], json!([" end of else"]));
    // Comments without a position of their own go to `comments`.
    assert_eq!(if_stmt["comments"], json!([" open else if", " after if"]));
    assert_eq!(a["end_comments"], json!([" end of file"]));
    // No `property_trivia` entry when all its trivia are empty.
    assert_eq!(a["turn"]["property_trivia"], json!({}));
    assert_eq!(a["section_trivia"].get("turn"), None);
}

// US-102 D-5: AST equality ignores spans (section 13.1): the same game with
// other indentation and spacing is the same AST, at other positions.
#[test]
fn ast_equality_ignores_spans_but_not_trivia() {
    let a = parse("dsl 0\n\nplayers {\n  count: 2 to 4\n}\n");
    let b = parse("dsl 0\n\n\n\nplayers {\n        count:   2   to 4\n}\n");
    assert_eq!(a, b);
    let (sa, sb) = (
        a.players.as_ref().unwrap().span,
        b.players.as_ref().unwrap().span,
    );
    assert!(!sa.same_place(&sb));
    assert!(sa.same_place(&rs_dsl::Span::new(3, 1, 5, 2)));
    let c = parse("dsl 0\n\nplayers {\n  count: 2 to 4  // c\n}\n");
    assert_ne!(a, c, "a comment is part of the AST");
}

// US-102 D-5: spans of nodes: declarations from the keyword to the last
// token, expressions exactly.
#[test]
fn nodes_carry_their_spans() {
    let nim = common::ast_json(&parse(&common::read("games/nim/nim.rsm")));
    let take = &nim["actions"][0];
    // `action take(...) {` is line 68; its `}` is line 73, column 3.
    assert_eq!(
        take["span"],
        json!({"line": 68, "column": 3, "end_line": 73, "end_column": 4})
    );
    // `count(heap(which)) >= amount` on line 69.
    assert_eq!(
        take["require"][0]["span"],
        json!({"line": 69, "column": 15, "end_line": 69, "end_column": 43})
    );
    assert_eq!(
        take["require"][0]["right"]["span"],
        json!({"line": 69, "column": 37, "end_line": 69, "end_column": 43})
    );
}

/// A small deterministic generator for the robustness test.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

// US-102 N-8: no input makes the parser panic. Deletes, duplicates and
// swaps characters and lines of the examples, and feeds random bytes.
#[test]
fn parser_never_panics_on_damaged_input() {
    let pieces = [
        "{",
        "}",
        "(",
        ")",
        ",",
        ":",
        "=",
        "==",
        " to ",
        " in ",
        "\n",
        "/// d\n",
        "@assume A1 \"x\"\n",
        "// c\n",
        "\"s\"",
        "55%",
        "3pp",
        "-",
        "not ",
        "and ",
        "or ",
        "else ",
        "if ",
        "ą",
        "\t",
        "\r\n",
        "..",
        ";",
        "%",
        "!",
        "1e3",
        "0",
        "9999999999999999999999",
    ];
    let mut rng = Lcg(42);
    let mut runs = 0;
    for path in common::EXAMPLES {
        let base: Vec<char> = common::read(path).chars().collect();
        for _ in 0..1500 {
            let mut text = base.clone();
            for _ in 0..1 + rng.next(3) {
                let i = rng.next(text.len());
                match rng.next(4) {
                    0 => {
                        let len = 1 + rng.next(20);
                        text.drain(i..(i + len).min(text.len()));
                    }
                    1 => {
                        let piece = pieces[rng.next(pieces.len())];
                        for (k, c) in piece.chars().enumerate() {
                            text.insert(i + k, c);
                        }
                    }
                    2 => {
                        let j = rng.next(text.len());
                        text.swap(i, j);
                    }
                    _ => {
                        let j = rng.next(text.len());
                        let (a, b) = (i.min(j), i.max(j));
                        let chunk: Vec<char> = text[a..b.min(a + 40)].to_vec();
                        let at = rng.next(text.len());
                        for (k, c) in chunk.into_iter().enumerate() {
                            text.insert(at + k, c);
                        }
                    }
                }
            }
            let s: String = text.into_iter().collect();
            let _ = rs_dsl::parse(&s);
            runs += 1;
        }
    }
    for _ in 0..2000 {
        let len = rng.next(200);
        let mut bytes = b"dsl 0\n".to_vec();
        bytes.extend((0..len).map(|_| rng.next(256) as u8));
        let _ = rs_dsl::parse_bytes(&bytes);
        runs += 1;
    }
    assert_eq!(runs, 5000);
}

/// Sources with `n` constructs nested below their section (so `n` + 1
/// levels of section 4.4) in each way the parser recurses or the AST grows:
/// parentheses, call arguments, unary operators, operator chains,
/// comparisons, field access and blocks.
fn nested(n: usize) -> Vec<(&'static str, String)> {
    let inv = |e: String| format!("dsl 0\n\ninvariants {{\n  invariant i: {e}\n}}\n");
    let block = |head: &str| {
        let mut s = String::from("dsl 0\n\nsetup {\n");
        s.push_str(&format!("{head} {{\n").repeat(n));
        s.push_str("shuffle d\n");
        s.push_str(&"}\n".repeat(n));
        s.push_str("}\n");
        s
    };
    let mut elifs = String::from("dsl 0\n\nsetup {\n");
    elifs.push_str(&"if true {\nshuffle d\n} else if false {\n".repeat(n));
    elifs.push_str("shuffle d\n");
    elifs.push_str(&"}\n".repeat(n));
    elifs.push_str("}\n");
    vec![
        (
            "parentheses",
            inv(format!("{}1{}", "(".repeat(n), ")".repeat(n))),
        ),
        (
            "calls",
            inv(format!("{}1{}", "f(".repeat(n), ")".repeat(n))),
        ),
        (
            "comprehensions",
            inv(format!(
                "{}true{}",
                "all(".repeat(n),
                " for x in 1 to 2)".repeat(n)
            )),
        ),
        ("unary minus", inv(format!("{}1", "-".repeat(n)))),
        ("not", inv(format!("{}true", "not ".repeat(n)))),
        ("sum", inv(format!("1{}", " + 1".repeat(n)))),
        ("product", inv(format!("1{}", " * 1".repeat(n)))),
        ("and", inv(format!("true{}", " and true".repeat(n)))),
        (
            "comparisons",
            // A comparison and its parenthesis are two levels; `not` makes
            // an odd count.
            inv(format!(
                "{}{}1{}",
                "not ".repeat(n % 2),
                "1 == (".repeat(n / 2),
                ")".repeat(n / 2)
            )),
        ),
        ("field access", inv(format!("x{}", ".a".repeat(n)))),
        ("ifs", block("if true")),
        ("fors", block("for i in 1 to 2")),
        ("else ifs", elifs),
    ]
}

/// Runs `f` on a thread with a 1 MiB stack: the main thread of Windows.
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the test needs a thread with a known stack size"
)]
fn on_1mib_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(f)
        .expect("spawn")
        .join()
        .expect("no stack overflow or panic")
}

// US-102 N-8 D-5: exactly MAX_DEPTH levels parse, read back from their
// JSON and drop; one level more is E1038 (section 4.4), for every
// construct, on a 1 MiB stack in the build profile of the tests (debug).
#[test]
fn depth_limit_is_the_same_for_every_construct_and_fits_1mib() {
    let failures = on_1mib_stack(|| {
        let max = rs_dsl::MAX_DEPTH as usize;
        let mut failures = Vec::new();
        for (name, src) in nested(max - 1) {
            match rs_dsl::parse(&src) {
                Ok(program) => {
                    let text = serde_json::to_string(&program).expect("serialises");
                    let back: Result<rs_dsl::Program, _> = serde_json::from_str(&text);
                    if back.as_ref().ok() != Some(&program) {
                        failures.push(format!("{name}: does not read back: {back:?}"));
                    }
                }
                Err(d) => failures.push(format!("{name} at {max} levels: {d}")),
            }
        }
        for n in [max, 100_000] {
            for (name, src) in nested(n) {
                match rs_dsl::parse(&src) {
                    Err(d) if d.code == rs_dsl::Code::E1038 => {}
                    other => failures.push(format!("{name} at {} levels: {other:?}", n + 1)),
                }
            }
        }
        failures
    });
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}
