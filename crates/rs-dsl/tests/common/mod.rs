//! Helpers shared by the integration tests of rs-dsl (US-102).
//!
//! These tests are host-side crates: they read the spec and the examples from
//! the repository at run time (the scratch workspaces of the US-002 and
//! US-005 tests copy only `crates/`, so `include_str!` of a file outside the
//! crate would not compile there), which needs `std::fs` and `std::path`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    dead_code,
    reason = "host-side test helpers: read docs/ and games/ from the repository; \
              each test crate uses a different part of them"
)]

use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value};

/// The repository root (`crates/rs-dsl` is two levels below it).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-dsl lives two levels below the repository root")
        .to_path_buf()
}

/// A file of the repository, by its path relative to the root.
pub fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The two examples of the spec.
pub const EXAMPLES: [&str; 2] = ["games/nim/nim.rsm", "games/war/war.rsm"];

/// The JSON AST of a parsed program.
pub fn ast_json(program: &rs_dsl::Program) -> Value {
    serde_json::to_value(program).expect("the AST serialises")
}

/// Keys removed by `strip_trivia` of tests/spec/rsm_parser.py, plus the root
/// header comments, which that parser does not track.
const STRIPPED: [&str; 11] = [
    "doc",
    "assume",
    "comments",
    "trailing_comment",
    "blank_line_before",
    "end_comments",
    "property_trivia",
    "section_trivia",
    "span",
    "header_comments",
    "header_trailing_comment",
];

/// The AST without trivia and spans, in the shape of the abridged AST of
/// tests/spec/rsm_parser.py. Three simplifications of that tool are applied
/// to both sides: edges have no `node`, a goal has only the fields of its
/// form (`value`, or `min` and `max`), and `else` is the list of statements.
pub fn comparable(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, x) in map {
                if STRIPPED.contains(&k.as_str()) {
                    continue;
                }
                out.insert(k.clone(), comparable(x));
            }
            let node = out.get("node").and_then(Value::as_str).map(str::to_owned);
            match node.as_deref() {
                Some("edge") => {
                    out.remove("node");
                }
                Some("goal") => {
                    for k in ["value", "min", "max"] {
                        if out.get(k).is_some_and(Value::is_null) {
                            out.remove(k);
                        }
                    }
                }
                Some("if") => {
                    if let Some(Value::Object(e)) = out.get("else")
                        && let Some(body) = e.get("body")
                    {
                        let body = body.clone();
                        out.insert("else".to_owned(), body);
                    }
                }
                _ => {}
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(comparable).collect()),
        other => other.clone(),
    }
}

/// The AST with every `span` removed: what AST equality compares (13.1).
pub fn without_spans(v: &Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| k.as_str() != "span")
                .map(|(k, x)| (k.clone(), without_spans(x)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_spans).collect()),
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------
// A JSON Schema validator for the keywords that ast.schema.json uses.
//
// A full validator crate pulls 30 to 60 crates into Cargo.lock (jsonschema,
// boon). The schema uses a small subset of draft 2020-12, so the subset is
// implemented here, and `Validator::new` rejects any keyword outside it: the
// schema cannot rely on a keyword that these tests do not check.
// ---------------------------------------------------------------------------

/// Keywords the validator implements or ignores as annotations.
const KEYWORDS: [&str; 19] = [
    "$schema",
    "$id",
    "$defs",
    "$ref",
    "$comment",
    "title",
    "description",
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "minItems",
    "enum",
    "const",
    "oneOf",
    "minimum",
    "maximum",
    "maxLength",
];

/// `pattern` is implemented only for these regular expressions.
const PATTERNS: [&str; 2] = ["^[a-z][a-z0-9_]*$", "^A[1-9][0-9]*$"];

fn matches_pattern(pattern: &str, s: &str) -> bool {
    let mut chars = s.chars();
    match pattern {
        "^[a-z][a-z0-9_]*$" => {
            chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        }
        "^A[1-9][0-9]*$" => {
            chars.next() == Some('A')
                && chars.next().is_some_and(|c| ('1'..='9').contains(&c))
                && chars.all(|c| c.is_ascii_digit())
        }
        _ => panic!("pattern {pattern} is not implemented by the test validator"),
    }
}

pub struct Validator {
    root: Value,
}

impl Validator {
    /// Reads a schema and checks that it uses only supported keywords.
    pub fn new(text: &str) -> Self {
        let root: Value = serde_json::from_str(text).expect("the schema is JSON");
        let v = Self { root };
        v.check_keywords(&v.root, "#");
        v
    }

    fn check_keywords(&self, schema: &Value, path: &str) {
        let Value::Object(map) = schema else {
            assert!(schema.is_boolean(), "{path}: a schema is an object");
            return;
        };
        for (k, sub) in map {
            assert!(
                KEYWORDS.contains(&k.as_str()) || k == "pattern",
                "{path}: keyword `{k}` is not supported by the test validator"
            );
            match k.as_str() {
                "$defs" | "properties" => {
                    for (name, s) in sub.as_object().expect("a map of schemas") {
                        self.check_keywords(s, &format!("{path}/{k}/{name}"));
                    }
                }
                "items" | "additionalProperties" => {
                    self.check_keywords(sub, &format!("{path}/{k}"));
                }
                "oneOf" => {
                    for (i, s) in sub
                        .as_array()
                        .expect("a list of schemas")
                        .iter()
                        .enumerate()
                    {
                        self.check_keywords(s, &format!("{path}/oneOf/{i}"));
                    }
                }
                "pattern" => {
                    let p = sub.as_str().expect("a pattern string");
                    assert!(
                        PATTERNS.contains(&p),
                        "{path}: pattern {p} is not supported"
                    );
                }
                "$ref" => {
                    let r = sub.as_str().expect("a $ref string");
                    self.resolve(r);
                }
                _ => {}
            }
        }
    }

    fn resolve(&self, reference: &str) -> &Value {
        let name = reference
            .strip_prefix("#/$defs/")
            .unwrap_or_else(|| panic!("only local `#/$defs/` references: {reference}"));
        self.root
            .get("$defs")
            .and_then(|d| d.get(name))
            .unwrap_or_else(|| panic!("undefined {reference}"))
    }

    /// The first violation, with the JSON pointer of the value.
    pub fn validate(&self, value: &Value) -> Result<(), String> {
        self.check(&self.root, value, "")
    }

    fn check(&self, schema: &Value, v: &Value, path: &str) -> Result<(), String> {
        let map = match schema {
            Value::Bool(true) => return Ok(()),
            Value::Bool(false) => return Err(format!("{path}: no value is allowed here")),
            Value::Object(map) => map,
            _ => return Err(format!("{path}: invalid schema")),
        };
        for (k, s) in map {
            match k.as_str() {
                "$ref" => self.check(self.resolve(s.as_str().unwrap_or_default()), v, path)?,
                "type" => {
                    let ok = match s {
                        Value::String(t) => type_matches(t, v),
                        Value::Array(ts) => {
                            ts.iter().any(|t| type_matches(t.as_str().unwrap_or(""), v))
                        }
                        _ => false,
                    };
                    if !ok {
                        return Err(format!("{path}: expected type {s}, found {v}"));
                    }
                }
                "properties" => {
                    if let Value::Object(obj) = v {
                        for (name, sub) in s.as_object().into_iter().flatten() {
                            if let Some(x) = obj.get(name) {
                                self.check(sub, x, &format!("{path}/{name}"))?;
                            }
                        }
                    }
                }
                "required" => {
                    if let Value::Object(obj) = v {
                        for name in s.as_array().into_iter().flatten() {
                            let name = name.as_str().unwrap_or_default();
                            if !obj.contains_key(name) {
                                return Err(format!("{path}: missing required `{name}`"));
                            }
                        }
                    }
                }
                "additionalProperties" => {
                    if let Value::Object(obj) = v {
                        let known = map.get("properties").and_then(Value::as_object);
                        for (name, x) in obj {
                            if known.is_some_and(|p| p.contains_key(name)) {
                                continue;
                            }
                            self.check(s, x, &format!("{path}/{name}"))
                                .map_err(|_| format!("{path}: property `{name}` is not allowed"))?;
                        }
                    }
                }
                "items" => {
                    if let Value::Array(items) = v {
                        for (i, x) in items.iter().enumerate() {
                            self.check(s, x, &format!("{path}/{i}"))?;
                        }
                    }
                }
                "minItems" => {
                    if let Value::Array(items) = v
                        && (items.len() as u64) < s.as_u64().unwrap_or(0)
                    {
                        return Err(format!("{path}: fewer than {s} items"));
                    }
                }
                "enum" => {
                    if !s.as_array().into_iter().flatten().any(|e| e == v) {
                        return Err(format!("{path}: {v} is not one of {s}"));
                    }
                }
                "const" => {
                    if s != v {
                        return Err(format!("{path}: expected {s}, found {v}"));
                    }
                }
                "oneOf" => {
                    let branches = s.as_array().cloned().unwrap_or_default();
                    let results: Vec<Result<(), String>> =
                        branches.iter().map(|b| self.check(b, v, path)).collect();
                    let passed = results.iter().filter(|r| r.is_ok()).count();
                    if passed != 1 {
                        // Report the branch whose `node` matches, if any.
                        let node = v.get("node");
                        let hint = branches
                            .iter()
                            .zip(&results)
                            .find(|(b, _)| node.is_some() && self.node_const(b) == node)
                            .and_then(|(_, r)| r.clone().err());
                        return Err(hint.unwrap_or_else(|| {
                            format!("{path}: {passed} branches of oneOf match {v}")
                        }));
                    }
                }
                "minimum" => {
                    if let Some(n) = v.as_number()
                        && cmp_number(n, s) == Some(std::cmp::Ordering::Less)
                    {
                        return Err(format!("{path}: {v} is below {s}"));
                    }
                }
                "maximum" => {
                    if let Some(n) = v.as_number()
                        && cmp_number(n, s) == Some(std::cmp::Ordering::Greater)
                    {
                        return Err(format!("{path}: {v} is above {s}"));
                    }
                }
                "maxLength" => {
                    if let Value::String(text) = v
                        && (text.chars().count() as u64) > s.as_u64().unwrap_or(0)
                    {
                        return Err(format!("{path}: longer than {s} characters"));
                    }
                }
                "pattern" => {
                    if let Value::String(text) = v
                        && !matches_pattern(s.as_str().unwrap_or_default(), text)
                    {
                        return Err(format!("{path}: {v} does not match {s}"));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn node_const<'a>(&'a self, schema: &'a Value) -> Option<&'a Value> {
        let schema = match schema.get("$ref").and_then(Value::as_str) {
            Some(r) => self.resolve(r),
            None => schema,
        };
        schema.get("properties")?.get("node")?.get("const")
    }
}

fn type_matches(t: &str, v: &Value) -> bool {
    match t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        _ => panic!("unknown type {t}"),
    }
}

fn cmp_number(n: &serde_json::Number, bound: &Value) -> Option<std::cmp::Ordering> {
    let as_i128 = |x: &serde_json::Number| {
        x.as_i64()
            .map(i128::from)
            .or_else(|| x.as_u64().map(i128::from))
    };
    Some(as_i128(n)?.cmp(&as_i128(bound.as_number()?)?))
}

/// Code blocks of a Markdown text: (heading, language, body).
pub fn code_blocks(text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut heading = String::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.starts_with('#') {
            heading = line.to_owned();
        }
        let trimmed = line.trim_start();
        if let Some(lang) = trimmed.strip_prefix("```") {
            let indent = line.len() - trimmed.len();
            let mut body = String::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                body.push_str(l.get(indent..).unwrap_or(""));
                body.push('\n');
            }
            out.push((heading.clone(), lang.trim().to_owned(), body));
        }
    }
    out
}
