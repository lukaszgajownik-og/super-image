//! US-102 D-5 (tester): the AST of the examples and of hand-written files
//! satisfies `schema/ast.schema.json`, checked with an independent JSON
//! Schema validator (the `jsonschema` crate, draft 2020-12), and
//! AST -> JSON -> AST is lossless.

mod tester_common;

use rs_dsl::Program;
use serde_json::{Value, json};
use tester_common::*;

fn assert_valid(source: &str) -> Value {
    let program = parse_ok(source);
    let v = to_json(&program);
    let errors = schema_errors(&v);
    assert!(
        errors.is_empty(),
        "schema errors: {errors:#?}\n--- source ---\n{source}"
    );
    v
}

fn assert_roundtrip(source: &str) {
    let program = parse_ok(source);
    let text = serde_json::to_string(&program).unwrap();
    let back: Program = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("AST JSON does not read back: {e}\n--- source ---\n{source}"));
    assert_eq!(back, program, "AST -> JSON -> AST changed the AST");
    let again = serde_json::to_string(&back).unwrap();
    assert_eq!(
        again, text,
        "AST -> JSON -> AST -> JSON changed the JSON (spans included)"
    );
}

// US-102 D-5: the schema itself is a valid draft 2020-12 schema.
#[test]
fn us102_schema_is_a_valid_draft_2020_12_schema() {
    let schema: Value = serde_json::from_str(rs_dsl::AST_SCHEMA).unwrap();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let meta = jsonschema::meta::validate(&schema);
    assert!(meta.is_ok(), "{meta:?}");
}

// US-102 D-5: the schema file in the repo is the one the crate exports.
#[test]
fn us102_exported_schema_is_the_file_in_the_repo() {
    assert_eq!(
        rs_dsl::AST_SCHEMA,
        include_str!("../schema/ast.schema.json")
    );
}

// US-102 D-5: Nim and War, the full examples, satisfy the schema.
#[test]
fn us102_examples_satisfy_the_schema() {
    for src in [nim(), war(), SMALL] {
        assert_valid(src);
    }
}

// US-102 D-5: lossless AST -> JSON -> AST for the examples.
#[test]
fn us102_examples_roundtrip_through_json() {
    for src in [nim(), war(), SMALL] {
        assert_roundtrip(src);
    }
}

// US-102 D-5: section 13.2 root fields, all present, nothing else.
#[test]
fn us102_root_has_exactly_the_fields_of_section_13_2() {
    let v = to_json(&parse_ok("dsl 0\n"));
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut expected = vec![
        "dsl",
        "header_comments",
        "header_trailing_comment",
        "section_trivia",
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
        "end_comments",
    ];
    expected.sort_unstable();
    assert_eq!(keys, expected);
    // Absent sections: [] or null (section 13.2), and no span on the root.
    assert_eq!(v["game"], Value::Null);
    assert_eq!(v["players"], Value::Null);
    assert_eq!(v["turn"], Value::Null);
    assert_eq!(v["scoring"], Value::Null);
    assert_eq!(v["params"], json!([]));
    assert_eq!(v["dsl"], json!(0));
    assert!(schema_errors(&v).is_empty());
}

// US-102 D-5: an AST without any span is accepted by the schema and read
// back as an equal AST (section 13.1: "a reader must accept an AST
// without spans").
#[test]
fn us102_ast_without_spans_is_valid_and_equal() {
    for src in [nim(), war()] {
        let program = parse_ok(src);
        let mut v = to_json(&program);
        strip_spans(&mut v);
        assert!(schema_errors(&v).is_empty());
        let back: Program = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(back, program);
        // Serialising an AST with unknown spans writes no span at all.
        let again = to_json(&back);
        assert_eq!(again, v);
    }
}

type Mutation = Box<dyn Fn(&mut Value)>;

// US-102 D-5: the schema is strict enough to reject a wrong AST, so the
// tests above mean something.
#[test]
fn us102_schema_rejects_broken_asts() {
    let good = to_json(&parse_ok(nim()));
    let mutations: Vec<(&str, Mutation)> = vec![
        (
            "missing field",
            Box::new(|v| drop(v.as_object_mut().unwrap().remove("goals"))),
        ),
        (
            "unknown field",
            Box::new(|v| drop(v.as_object_mut().unwrap().insert("extra".into(), json!(1)))),
        ),
        ("dsl 1", Box::new(|v| v["dsl"] = json!(1))),
        (
            "bad node tag",
            Box::new(|v| v["actions"][0]["node"] = json!("actoin")),
        ),
        (
            "string as int",
            Box::new(|v| v["players"]["min"] = json!("2")),
        ),
        (
            "bad name",
            Box::new(|v| v["zones"][0]["name"] = json!("Supply")),
        ),
        (
            "bad span",
            Box::new(|v| v["zones"][0]["span"] = json!({"line": 0})),
        ),
    ];
    for (what, m) in mutations {
        let mut v = good.clone();
        m(&mut v);
        assert!(
            !schema_errors(&v).is_empty(),
            "schema accepted an AST with {what}"
        );
    }
}

// US-102 D-5: every construct of the language, with trivia everywhere,
// satisfies the schema and survives the JSON round trip.
#[test]
fn us102_every_construct_satisfies_the_schema_and_roundtrips() {
    let v = assert_valid(EVERYTHING);
    assert_roundtrip(EVERYTHING);
    // Spot checks of section 13 shapes.
    assert_eq!(v["header_comments"], json!([" header comment"]));
    assert_eq!(v["header_trailing_comment"], json!(" after the header"));
    assert_eq!(v["end_comments"], json!([" end of file"]));
    assert_eq!(v["game"]["title"], json!("Every — ünïcödé 🎲"));
    assert_eq!(
        v["game"]["assume"][0]["text"],
        json!("Assumed. \"Quoted\" \\ and\nnewline.")
    );
    assert_eq!(v["players"]["min"], json!(2));
    assert_eq!(v["players"]["max"], json!(4));
    assert_eq!(
        v["params"][2]["default"]["value"],
        json!(9_007_199_254_740_991_u64)
    );
    let neg = &v["params"][0]["default"];
    assert_eq!(
        neg["node"], "unary",
        "a negative default is unary minus: {neg}"
    );
    assert_eq!(neg["operand"]["value"], json!(3));
}
