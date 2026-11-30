//! Helpers shared by the tester's US-102 and US-103 tests (`us102_t_*.rs`,
//! `us103_t_*.rs`). Written from the public API of rs-dsl, the JSON Schema in
//! `schema/` and `docs/dsl-spec.md` only.

#![allow(dead_code, reason = "each test crate uses a different part")]

pub mod gen103;

use std::sync::OnceLock;

use jsonschema::Validator;
use rs_dsl::{Diagnostic, Program};
use serde_json::Value;

/// Reads an example from `games/` once. At run time, not with
/// `include_str!`: the scratch workspaces of the US-002 and US-005 tests
/// copy only `crates/`, where `include_str!` of `games/` does not compile.
#[allow(
    clippy::disallowed_methods,
    reason = "host-side integration test: reads the examples from games/"
)]
fn example(cell: &'static OnceLock<String>, name: &str) -> &'static str {
    cell.get_or_init(|| {
        let path = format!(
            "{}/../../games/{name}/{name}.rsm",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    })
}

/// `games/nim/nim.rsm`.
pub fn nim() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    example(&CELL, "nim")
}

/// `games/war/war.rsm`.
pub fn war() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    example(&CELL, "war")
}

/// The smallest file that has every required section (section 5.1). The
/// parser does not check required sections (that is E2001), but a full file
/// exercises more of it.
pub const SMALL: &str = "dsl 0

game g {
  title: \"G\"
}

players {
  count: 2
}

turn {
  order: seats

  step main { choose: a }
}

actions {
  action a {
    effect {
      let x = 1
    }
  }
}

end {
  condition c {
    when: true
    outcome: draw
  }
}
";

/// One file with every construct of section 2 that a file can hold, in
/// order, with comments, doc comments and annotations in many places.
pub const EVERYTHING: &str = r#"// header comment
dsl 0  // after the header
// above game
/// The game.
@assume A1 "Assumed. \"Quoted\" \\ and\nnewline."
game every {
  // above title
  title: "Every — ünïcödé 🎲"  // after title
  // end of game
}

params {  // after params brace
  /// A param.
  param max_take: int -5 to 20 = -3

  param open_hands: bool = false
  param big: int 0 to 9_007_199_254_740_991 = 9_007_199_254_740_991
}

players {
  count: 2 to 4
}

components {
  /// Suits.
  enum suit { clubs, diamonds, hearts, spades }
  enum long_list {
    a,
    // inside a list
    b,
  }
  token stone {
    copies: 3 * max_take
    start: supply
  }
  card playing_card(rank: int 2 to 14, suit: suit) { start: box }
  counter score per player: int 0 to 500 = 0
  counter plain: int -1 to 1 = -1
}

board {
  graph map {
    /// Cities.
    node city { north, south }
    edge road {
      /// An edge.
      north_south: north, south  // trailing
    }
  }
  grid field {
    cell square
    width: 8
    height: 2 * 4
  }
}

zones {
  zone supply { visibility: public }
  zone heap per suit { visibility: public }
  zone pile per player {
    visibility: hidden
    ordered: true
  }
}

setup {
  shuffle box
  deal all from box to pile
  move 2 from supply to bottom of heap(clubs)
  // a comment above a let
  let r = roll 1 to 6
}

turn {
  order: seats

  step main { choose: take, pass }
  step other {
    choose: take,
      pass
  }
}

actions {
  action take(which: suit, amount: int 1 to max_take) {
    require { count(heap(which)) >= amount }
    cost {
      score(actor) -= 1
    }
    effect {
      move amount from heap(which) to supply
      if amount == 1 {
        plain = 0
      } else if amount in 2 to 3 {  // else-if comment
        plain += 1
        // end of else if
      } else {
        plain = -(1 + 2) * 3 mod 2 / 1
      }
      for p in players {
        score(p) += top(pile(p)).rank
      }
      for i in 1 to 3 {
        let k = i
      }
    }
  }
  action pass {
    require {
      not (true and false) or false != true
      @assume A2 "Two."
      any(count(heap(s)) > 0 for s in suit)
    }
  }
}

triggers {
  trigger reshuffle per player {
    on: emptied(pile(player))
    when: sum(count(pile(p)) for p in players) > 0
    effect {
      shuffle pile(player)
    }
  }
}

end {
  condition out_of_cards per player {
    when: count(pile(player)) == 0 and turns >= 1
    outcome: lose(player)
  }
  condition tie {
    when: max(1, 2) < min(3, 4)
    outcome: draw
  }
}

scoring {
  final {
    for p in players {
      score(p) += count(pile(p)) / 2
    }
  }
  rank_by: score
}

invariants {
  invariant supply_empty: count(supply) == 0
}

goals {
  goal fair_start: win_rate(seat: 1) <= 55%
  goal spread: skill_share in -3pp to 3pp
  goal plain_goal: games(x, kind: fast, 5) != -2
}
// end of file
"#;

/// The AST schema, compiled once.
pub fn validator() -> &'static Validator {
    static V: OnceLock<Validator> = OnceLock::new();
    V.get_or_init(|| {
        let schema: Value = serde_json::from_str(rs_dsl::AST_SCHEMA).expect("schema is JSON");
        jsonschema::draft202012::new(&schema).expect("schema compiles")
    })
}

/// Errors of `instance` against the AST schema, as text.
pub fn schema_errors(instance: &Value) -> Vec<String> {
    validator()
        .iter_errors(instance)
        .take(10)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect()
}

pub fn to_json(program: &Program) -> Value {
    serde_json::to_value(program).expect("the AST serialises")
}

pub fn parse_ok(source: &str) -> Program {
    match rs_dsl::parse(source) {
        Ok(p) => p,
        Err(d) => panic!("expected the file to parse, got {d:?}\n--- source ---\n{source}"),
    }
}

pub fn parse_err(source: &str) -> Diagnostic {
    match rs_dsl::parse(source) {
        Ok(p) => panic!("expected an error, got {p:?}\n--- source ---\n{source}"),
        Err(d) => d,
    }
}

/// Removes every `span` key, recursively (section 13.1 equality).
pub fn strip_spans(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("span");
            for (_, x) in map.iter_mut() {
                strip_spans(x);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_spans),
        _ => {}
    }
}

/// Every span object in the JSON, with the JSON pointer to its owner.
pub fn spans(v: &Value) -> Vec<(String, [u64; 4])> {
    fn walk(v: &Value, path: &str, out: &mut Vec<(String, [u64; 4])>) {
        match v {
            Value::Object(map) => {
                for (k, x) in map {
                    if k == "span" {
                        let get = |f: &str| x.get(f).and_then(Value::as_u64).unwrap_or(0);
                        out.push((
                            path.to_owned(),
                            [
                                get("line"),
                                get("column"),
                                get("end_line"),
                                get("end_column"),
                            ],
                        ));
                    } else {
                        walk(x, &format!("{path}/{k}"), out);
                    }
                }
            }
            Value::Array(items) => {
                for (i, x) in items.iter().enumerate() {
                    walk(x, &format!("{path}/{i}"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, "", &mut out);
    out
}

/// Lines of `source` as the spec counts them: BOM ignored, CRLF read as LF.
pub fn lines_of(source: &str) -> Vec<String> {
    let s = source.strip_prefix('\u{feff}').unwrap_or(source);
    // Only `\r\n` is a line end; a lone `\r` is a character of its line.
    s.replace("\r\n", "\n")
        .split('\n')
        .map(str::to_owned)
        .collect()
}

/// The text a span covers, columns in Unicode scalar values (1-based,
/// end exclusive). `None` when the span does not fit in the source.
pub fn span_text(source: &str, line: u64, col: u64, end_line: u64, end_col: u64) -> Option<String> {
    let lines = lines_of(source);
    if line == 0 || col == 0 || end_line < line {
        return None;
    }
    let mut out = String::new();
    for l in line..=end_line {
        let text: Vec<char> = lines.get(usize::try_from(l - 1).ok()?)?.chars().collect();
        let from = if l == line {
            usize::try_from(col - 1).ok()?
        } else {
            0
        };
        let to = if l == end_line {
            usize::try_from(end_col - 1).ok()?
        } else {
            text.len()
        };
        // A span may end just after the last character of the line (or
        // point at the line end itself).
        if from > text.len() || to > text.len() + 1 || from > to {
            return None;
        }
        let to = to.min(text.len());
        out.extend(text.get(from..to)?);
        if l != end_line {
            out.push('\n');
        }
    }
    Some(out)
}

/// Canonical JSON: sorted keys, no spaces; matches Python's
/// `json.dumps(sort_keys=True, separators=(",", ":"), ensure_ascii=False)`.
pub fn canonical_json(v: &Value) -> String {
    fn write(v: &Value, out: &mut String) {
        match v {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                out.push('{');
                for (i, k) in keys.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).expect("string"));
                    out.push(':');
                    write(&map[*k], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write(x, out);
                }
                out.push(']');
            }
            other => out.push_str(&serde_json::to_string(other).expect("scalar")),
        }
    }
    let mut out = String::new();
    write(v, &mut out);
    out
}

pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Checks that a diagnostic follows section 15: a parser code, a message
/// that starts lowercase and has no final period, and a span inside the
/// source (lines from 1 to the number of lines, columns from 1 to one past
/// the end of the line).
pub fn check_diagnostic_shape(source: &str, d: &Diagnostic) -> Result<(), String> {
    if !rs_dsl::Code::ALL.contains(&d.code) {
        return Err(format!("code {:?} is not a parser code", d.code));
    }
    let first = d.message.chars().next();
    if first.is_none_or(|c| c.is_uppercase()) {
        return Err(format!("message {:?} must start lowercase", d.message));
    }
    if d.message.ends_with('.') {
        return Err(format!("message {:?} ends with a period", d.message));
    }
    // E1003 for invalid UTF-8 has no text to measure against.
    let lines = lines_of(source);
    let s = d.span;
    let line_len = |l: u32| -> Option<usize> {
        let idx = usize::try_from(l).ok()?.checked_sub(1)?;
        lines.get(idx).map(|t| t.chars().count())
    };
    let Some(len) = line_len(s.line) else {
        return Err(format!(
            "span {s:?} starts on a line the file does not have ({} lines)",
            lines.len()
        ));
    };
    if s.column == 0 || usize::try_from(s.column).unwrap_or(usize::MAX) > len + 1 {
        return Err(format!(
            "span {s:?} starts beyond line {} of {len} characters",
            s.line
        ));
    }
    let Some(end_len) = line_len(s.end_line) else {
        return Err(format!("span {s:?} ends on a line the file does not have"));
    };
    if (s.end_line, s.end_column) < (s.line, s.column) {
        return Err(format!("span {s:?} ends before it starts"));
    }
    if usize::try_from(s.end_column).unwrap_or(usize::MAX) > end_len + 1 {
        return Err(format!(
            "span {s:?} ends beyond line {} of {end_len} characters",
            s.end_line
        ));
    }
    Ok(())
}

/// `invariants { invariant x: <expr> }`: the section block is one level.
pub fn invariant(expr: &str) -> String {
    format!("dsl 0\n\ninvariants {{\n  invariant x: {expr}\n}}\n")
}

pub fn nested(open: &str, inner: &str, close: &str, n: usize) -> String {
    format!("{}{inner}{}", open.repeat(n), close.repeat(n))
}

/// `setup` is level 1, each `head` block one more.
pub fn nested_blocks(head: &str, n: usize) -> String {
    let mut s = String::from("dsl 0\n\nsetup {\n");
    for i in 0..n {
        s.push_str(&"  ".repeat(i + 1));
        s.push_str(head);
        s.push_str(" {\n");
    }
    s.push_str(&"  ".repeat(n + 1));
    s.push_str("let x = 1\n");
    for i in (0..n).rev() {
        s.push_str(&"  ".repeat(i + 1));
        s.push_str("}\n");
    }
    s.push_str("}\n");
    s
}

pub fn nested_ifs(n: usize) -> String {
    nested_blocks("if true", n)
}

/// Files nested `n` levels below their section, by the rules of section
/// 4.4 (every block, parenthesised expression, call argument, unary
/// operator and chain operator is one level). The section is level 1, so
/// `n` = MAX_DEPTH - 1 is the deepest file allowed and `n` = MAX_DEPTH is too
/// deep.
pub fn deep_expressions(n: usize) -> Vec<(&'static str, String)> {
    vec![
        ("parens", invariant(&nested("(", "true", ")", n))),
        ("calls", invariant(&nested("f(", "1", ")", n))),
        (
            "comprehensions",
            invariant(&nested("all(", "true", " for x in 1 to 2)", n)),
        ),
        ("not", invariant(&format!("{}true", "not ".repeat(n)))),
        ("unary minus", invariant(&format!("{}1", "- ".repeat(n)))),
        ("plus chain", invariant(&format!("1{}", " + 1".repeat(n)))),
        (
            "and chain",
            invariant(&format!("true{}", " and true".repeat(n))),
        ),
        ("dots", invariant(&format!("a{}", ".b".repeat(n)))),
        ("ifs", nested_ifs(n)),
        ("fors", nested_blocks("for i in 1 to 2", n)),
        ("else ifs", {
            let mut s = String::from("dsl 0\n\nsetup {\n");
            for _ in 0..n {
                s.push_str("if true {\nlet y = 1\n} else if false {\n");
            }
            s.push_str("let x = 1\n");
            for _ in 0..n {
                s.push_str("}\n");
            }
            s.push_str("}\n");
            s
        }),
    ]
}

/// The stack of the main thread on Windows (and the default stack of
/// `wasm32-unknown-unknown` executables built by rustc).
pub const WINDOWS_MAIN_STACK: usize = 1024 * 1024;

/// Runs `f` on a thread with `stack` bytes of stack.
#[allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test needs a thread with a small stack"
)]
pub fn on_stack<F: FnOnce() + Send + 'static>(stack: usize, f: F) {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(f)
        .unwrap()
        .join()
        .expect("the thread finished");
}
