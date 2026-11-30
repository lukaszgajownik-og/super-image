//! US-102 D-5: the AST in JSON follows the JSON Schema in the repository,
//! `crates/rs-dsl/schema/ast.schema.json` (section 13 of the spec).
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads the examples from games/"
)]

mod common;

use common::Validator;
use serde_json::{Value, json};

fn validator() -> Validator {
    Validator::new(rs_dsl::AST_SCHEMA)
}

const CORPUS: &str = include_str!("data/spec_corpus.json");

/// Every source that parses: the examples, the valid cases of the spec and
/// its fragments.
fn valid_sources() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = common::EXAMPLES
        .iter()
        .map(|p| ((*p).to_owned(), common::read(p)))
        .collect();
    let corpus: Value = serde_json::from_str(CORPUS).expect("corpus");
    for part in ["cases", "fragments"] {
        for e in corpus[part].as_array().expect(part) {
            // Inputs with US-207 syntax parse from US-208 on (spec_corpus.rs).
            let us207 = e["us207"].as_array().is_some_and(|a| !a.is_empty());
            if let (Some(src), true, false) = (e["source"].as_str(), e["code"].is_null(), us207) {
                let label = e.get("name").unwrap_or(&e["line"]);
                out.push((format!("{part} {label}"), src.to_owned()));
            }
        }
    }
    out
}

// US-102 D-5: the schema file is the one the crate exports, and is a JSON
// Schema of draft 2020-12 that uses only keywords these tests check.
#[test]
fn schema_is_in_the_repository_and_exported() {
    let file = common::read("crates/rs-dsl/schema/ast.schema.json");
    assert_eq!(
        file.replace("\r\n", "\n"),
        rs_dsl::AST_SCHEMA.replace("\r\n", "\n")
    );
    let schema: Value = serde_json::from_str(rs_dsl::AST_SCHEMA).expect("JSON");
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let _ = validator();
}

// US-102 D-5: the parser's AST of every valid input follows the schema.
#[test]
fn every_parsed_ast_follows_the_schema() {
    let v = validator();
    let sources = valid_sources();
    assert!(sources.len() > 60);
    let mut failures = Vec::new();
    for (name, src) in sources {
        let program = rs_dsl::parse(&src).unwrap_or_else(|d| panic!("{name}: {d}"));
        let json = common::ast_json(&program);
        if let Err(e) = v.validate(&json) {
            failures.push(format!("{name}: {e}"));
        }
        // Spans are optional in the schema: an AST without them is valid too.
        if let Err(e) = v.validate(&common::without_spans(&json)) {
            failures.push(format!("{name} without spans: {e}"));
        }
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
}

/// A program with at least one of every node kind of section 13.3.
const EVERY_NODE: &str = r#"dsl 0

// header comment
/// The doc.
@assume A1 "Game."
game g {
  title: "G"  // title
}

params {
  param p: int -3 to 3 = -1
  param b: bool = true
}

players {
  count: 2 to 4
}

components {
  enum colour { red, blue }
  token stone {
    copies: 2 * p
    start: supply
  }
  card c(rank: int 1 to 3, colour: colour, flag: bool) { start: deck }
  counter score per player: int 0 to 100 = 0
}

board {
  graph map {
    node city { north, south }
    /// Roads.
    edge road {
      /// The only road.
      north_south: north, south
    }
  }
  grid field {
    cell square
    width: 2
    height: 3
  }
}

zones {
  zone supply { visibility: public }
  zone deck {
    visibility: hidden
    ordered: true
  }
  zone hand per player { visibility: owner }
}

setup {
  shuffle deck
  deal 1 from deck to hand
  move all from supply to bottom of deck
}

turn {
  order: seats
  step main { choose: act }
}

actions {
  action act(n: int 1 to 2) {
    require {
      count(deck) >= n and not false
      n in 1 to 2
    }
    cost {
      score(actor) -= 1
    }
    effect {
      let x = top(deck).rank
      let r = roll 1 to 6
      if x > r {
        score(actor) += (x - r) mod 3
      } else if x == r {
        score(actor) = -x / 2
      } else {
        for q in 1 to 2 {
          score(next(actor)) += sum(seat(p2) for p2 in players)
        }
      }
    }
  }
}

triggers {
  trigger t per player {
    on: emptied(hand(player))
    when: any(adjacent(north, south) for k in city)
    effect {
      shuffle deck
    }
  }
}

end {
  condition c1 {
    when: all(count(hand(p)) == 0 for p in players) or turns >= 9
    outcome: win(actor)
  }
}

scoring {
  final {
    score(1) += 1
  }
  rank_by: score
}

invariants {
  invariant i: square(1, 2).x == 1
}

goals {
  goal g1: win_rate(seat: 1, mode: fast, last, 5) <= 55%
  goal g2: median(turns) in -3 to 12pp
}
// end comment
"#;

// US-102 D-5: one of every node kind, and the JSON round trip.
#[test]
fn every_node_kind_follows_the_schema_and_round_trips() {
    let program = rs_dsl::parse(EVERY_NODE).unwrap_or_else(|d| panic!("{d}"));
    let json = common::ast_json(&program);
    validator()
        .validate(&json)
        .unwrap_or_else(|e| panic!("{e}"));
    let text = serde_json::to_string(&json).expect("JSON");
    for node in [
        "param",
        "int_type",
        "bool_type",
        "named_type",
        "enum",
        "token",
        "card",
        "counter",
        "graph",
        "node_type",
        "edge_type",
        "edge",
        "grid",
        "zone",
        "step",
        "action",
        "trigger",
        "condition",
        "invariant",
        "goal",
        "move",
        "deal",
        "shuffle",
        "let",
        "let_roll",
        "assign",
        "if",
        "for",
        "int",
        "bool",
        "name",
        "call",
        "comprehension",
        "attr",
        "unary",
        "binary",
        "in_range",
        "range",
        "paren",
    ] {
        assert!(
            text.contains(&format!("\"node\":\"{node}\"")),
            "no `{node}` node in the AST"
        );
    }
    // JSON -> AST -> JSON gives the same document, and the same AST.
    let back: rs_dsl::Program = serde_json::from_value(json.clone()).expect("deserialises");
    assert_eq!(back, program);
    assert_eq!(common::ast_json(&back), json);
    // Without spans it is still the same AST (spans are not part of equality).
    let bare: rs_dsl::Program =
        serde_json::from_value(common::without_spans(&json)).expect("deserialises");
    assert_eq!(bare, program);
}

fn at<'a>(v: &'a mut Value, path: &[&str]) -> &'a mut Value {
    let mut cur = v;
    for p in path {
        cur = match p.parse::<usize>() {
            Ok(i) => &mut cur[i],
            Err(_) => &mut cur[*p],
        };
    }
    cur
}

// US-102 D-5: the schema rejects what section 13 does not allow, so the
// check above is not vacuous.
#[test]
fn schema_rejects_malformed_asts() {
    let v = validator();
    let program = rs_dsl::parse(EVERY_NODE).unwrap_or_else(|d| panic!("{d}"));
    let good = common::ast_json(&program);
    type Mutation = (&'static str, Box<dyn Fn(&mut Value)>);
    let mutations: Vec<Mutation> = vec![
        (
            "missing root field",
            Box::new(|a| {
                a.as_object_mut().unwrap().remove("goals");
            }),
        ),
        (
            "unknown root field",
            Box::new(|a| {
                a["extra"] = json!(1);
            }),
        ),
        ("version 1", Box::new(|a| a["dsl"] = json!(1))),
        (
            "unknown node",
            Box::new(|a| {
                *at(a, &["invariants", "0", "expr", "node"]) = json!("ternary");
            }),
        ),
        (
            "missing trivia field",
            Box::new(|a| {
                at(a, &["zones", "0"])
                    .as_object_mut()
                    .unwrap()
                    .remove("trailing_comment");
            }),
        ),
        (
            "missing doc",
            Box::new(|a| {
                at(a, &["params", "0"])
                    .as_object_mut()
                    .unwrap()
                    .remove("doc");
            }),
        ),
        (
            "literal above 2^53 - 1",
            Box::new(|a| {
                *at(a, &["params", "0", "default", "operand", "value"]) =
                    json!(9_007_199_254_740_992_u64);
            }),
        ),
        (
            "upper-case name",
            Box::new(|a| {
                *at(a, &["zones", "0", "name"]) = json!("Supply");
            }),
        ),
        (
            "name of 65 characters",
            Box::new(|a| {
                *at(a, &["zones", "0", "name"]) = json!("a".repeat(65));
            }),
        ),
        (
            "bad assume id",
            Box::new(|a| {
                *at(a, &["game", "assume", "0", "id"]) = json!("A0");
            }),
        ),
        (
            "unknown property_trivia key",
            Box::new(|a| {
                *at(a, &["zones", "0", "property_trivia"]) = json!({"colour": {
                    "assume": [], "comments": [], "trailing_comment": null, "blank_line_before": false
                }});
            }),
        ),
        (
            "unknown section_trivia key",
            Box::new(|a| {
                a["section_trivia"]["rules"] = json!({
                    "assume": [], "comments": [], "trailing_comment": null,
                    "blank_line_before": false, "end_comments": []
                });
            }),
        ),
        (
            "amount neither `all` nor an expression",
            Box::new(|a| {
                *at(a, &["setup", "2", "amount"]) = json!("some");
            }),
        ),
        (
            "bad goal unit",
            Box::new(|a| {
                *at(a, &["goals", "0", "value", "unit"]) = json!("permille");
            }),
        ),
        (
            "bad operator",
            Box::new(|a| {
                *at(a, &["invariants", "0", "expr", "op"]) = json!("===");
            }),
        ),
        (
            "require item without trivia",
            Box::new(|a| {
                at(a, &["actions", "0", "require", "0"])
                    .as_object_mut()
                    .unwrap()
                    .remove("comments");
            }),
        ),
        (
            "span with column 0",
            Box::new(|a| {
                *at(a, &["zones", "0", "span", "column"]) = json!(0);
            }),
        ),
        (
            "empty enum",
            Box::new(|a| {
                *at(a, &["components", "0", "values"]) = json!([]);
            }),
        ),
    ];
    assert!(v.validate(&good).is_ok());
    let mut accepted = Vec::new();
    for (name, mutate) in &mutations {
        let mut bad = good.clone();
        mutate(&mut bad);
        if v.validate(&bad).is_ok() {
            accepted.push(*name);
        }
    }
    assert!(accepted.is_empty(), "the schema accepted: {accepted:?}");
}
