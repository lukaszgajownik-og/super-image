//! US-106 E-1 N-8: the engine never panics, whatever AST it gets. The
//! validator is US-104, so `Rules::compile` may receive any AST that
//! rs-dsl can represent: the tester mutates the canonical AST of real games
//! in JSON (section 13) and builds ASTs deeper than the parser allows.
//! Every operation must return a value or an error, never panic.

mod tester_common;

use proptest::prelude::*;
use rs_dsl::Program;
use rs_dsl::ast::{Expr, Stmt};
use rs_engine::{ErrorCode, Rules};
use serde_json::Value;
use std::collections::BTreeMap;
use tester_common::*;

/// Paths to every leaf and array of a JSON value.
fn paths(v: &Value, here: &mut Vec<PathStep>, out: &mut Vec<Vec<PathStep>>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                here.push(PathStep::Key(k.clone()));
                paths(child, here, out);
                here.pop();
            }
        }
        Value::Array(items) => {
            out.push(here.clone());
            for (i, child) in items.iter().enumerate() {
                here.push(PathStep::Index(i));
                paths(child, here, out);
                here.pop();
            }
        }
        _ => out.push(here.clone()),
    }
}

#[derive(Clone, Debug)]
enum PathStep {
    Key(String),
    Index(usize),
}

fn at_ref<'a>(v: &'a Value, path: &[PathStep]) -> Option<&'a Value> {
    let mut cur = v;
    for step in path {
        cur = match step {
            PathStep::Key(k) => cur.get(k.as_str())?,
            PathStep::Index(i) => cur.get(*i)?,
        };
    }
    Some(cur)
}

fn at<'a>(v: &'a mut Value, path: &[PathStep]) -> Option<&'a mut Value> {
    let mut cur = v;
    for step in path {
        cur = match step {
            PathStep::Key(k) => cur.get_mut(k.as_str())?,
            PathStep::Index(i) => cur.get_mut(*i)?,
        };
    }
    Some(cur)
}

#[derive(Clone, Debug)]
enum Mutation {
    Str(usize, String),
    Num(usize, i64),
    Flip(usize),
    Remove(usize, usize),
    Duplicate(usize, usize),
}

/// Names from the corpus games and the language, so that a mutation often
/// produces an AST that still compiles but means something else.
const NAMES: &[&str] = &[
    "left",
    "middle",
    "right",
    "heap",
    "heap_name",
    "taken",
    "supply",
    "stone",
    "take",
    "which",
    "amount",
    "max_take",
    "main",
    "pile",
    "battle",
    "box",
    "flip",
    "playing_card",
    "rank",
    "suit",
    "clubs",
    "player",
    "actor",
    "players",
    "turns",
    "count",
    "top",
    "next",
    "seat",
    "min",
    "max",
    "all",
    "any",
    "sum",
    "neighbors",
    "adjacent",
    "public",
    "owner",
    "hidden",
    "win",
    "lose",
    "draw",
    "by_score",
    "emptied",
    "seats",
    "deck",
    "hand",
    "discard",
    "score",
    "bonus",
    "color",
    "red",
    "blue",
    "limit",
    "restock",
    "c",
    "v",
    "col",
    "k",
    "n",
    "m",
    "whom",
    "p",
    "x",
    "y",
    "",
    "-",
    "not",
    "+",
    "*",
    "/",
    "mod",
    "==",
    "<",
    "and",
    "or",
    "=",
    "+=",
    "-=",
    "int",
    "bool",
    "named_type",
    "int_type",
    "call",
    "name",
    "paren",
    "unary",
    "binary",
    "range",
    "in_range",
    "comprehension",
];

fn any_mutation() -> impl Strategy<Value = Mutation> {
    prop_oneof![
        (any::<usize>(), prop::sample::select(NAMES))
            .prop_map(|(i, s)| Mutation::Str(i, s.to_owned())),
        (
            any::<usize>(),
            prop_oneof![
                -3i64..30,
                Just(i64::MAX),
                Just(i64::MIN),
                Just(9_007_199_254_740_991),
                Just(-9_007_199_254_740_991),
                Just(1_048_577),
                Just(65_537),
                any::<i64>(),
            ]
        )
            .prop_map(|(i, n)| Mutation::Num(i, n)),
        any::<usize>().prop_map(Mutation::Flip),
        (any::<usize>(), any::<usize>()).prop_map(|(i, j)| Mutation::Remove(i, j)),
        (any::<usize>(), any::<usize>()).prop_map(|(i, j)| Mutation::Duplicate(i, j)),
    ]
}

fn mutate(base: &Value, mutations: &[Mutation]) -> Value {
    let mut v = base.clone();
    for m in mutations {
        let mut all = Vec::new();
        paths(&v, &mut Vec::new(), &mut all);
        let pick = |i: usize, want: &dyn Fn(&Value) -> bool, v: &Value| {
            let candidates: Vec<&Vec<PathStep>> = all
                .iter()
                .filter(|p| at_ref(v, p).is_some_and(want))
                .collect();
            if candidates.is_empty() {
                None
            } else {
                Some(candidates[i % candidates.len()].clone())
            }
        };
        match m {
            Mutation::Str(i, s) => {
                if let Some(p) = pick(*i, &|x| x.is_string(), &v) {
                    *at(&mut v, &p).expect("path") = Value::String(s.clone());
                }
            }
            Mutation::Num(i, n) => {
                if let Some(p) = pick(*i, &|x| x.is_number(), &v) {
                    *at(&mut v, &p).expect("path") = Value::from(*n);
                }
            }
            Mutation::Flip(i) => {
                if let Some(p) = pick(*i, &|x| x.is_boolean(), &v) {
                    let slot = at(&mut v, &p).expect("path");
                    *slot = Value::Bool(!slot.as_bool().unwrap_or(false));
                }
            }
            Mutation::Remove(i, j) => {
                if let Some(p) = pick(*i, &|x| x.as_array().is_some_and(|a| !a.is_empty()), &v) {
                    let arr = at(&mut v, &p).expect("path").as_array_mut().expect("array");
                    let k = j % arr.len();
                    arr.remove(k);
                }
            }
            Mutation::Duplicate(i, j) => {
                if let Some(p) = pick(*i, &|x| x.as_array().is_some_and(|a| !a.is_empty()), &v) {
                    let arr = at(&mut v, &p).expect("path").as_array_mut().expect("array");
                    let k = j % arr.len();
                    let item = arr[k].clone();
                    arr.insert(k, item);
                }
            }
        }
    }
    v
}

/// Runs everything the API offers on rules, a few games and a few moves.
fn exercise(rules: &Rules, seed: u64, picks: &[u16]) {
    let (lo, hi) = rules.player_counts();
    for players in [lo, hi.min(lo.saturating_add(2)), 0, 65] {
        let Ok(mut state) = rs_engine::new_game(rules, players, seed, &BTreeMap::new()) else {
            continue;
        };
        let _ = rs_engine::check_invariants(&state);
        for pick in picks {
            for seat in 0..=players.saturating_add(1) {
                let _ = rs_engine::observation(&state, seat);
            }
            let _ = state.snapshot();
            if rs_engine::is_terminal(&state) {
                let _ = rs_engine::outcome(&state);
                break;
            }
            let Ok(legal) = rs_engine::legal_actions(&state, state.current_player()) else {
                break;
            };
            if legal.is_empty() {
                break;
            }
            match rs_engine::apply(&state, &legal[usize::from(*pick) % legal.len()]) {
                Ok(next) => state = next,
                Err(_) => break,
            }
            let _ = rs_engine::check_invariants(&state);
        }
    }
}

fn base_json(src: &str) -> Value {
    let program = rs_dsl::parse(src).expect("parse");
    serde_json::to_value(&program).expect("json")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    // US-106 N-8: mutated ASTs of Nim, War and the mixed game never make
    // compile, new_game, legal_actions, apply, observation or
    // check_invariants panic.
    #[test]
    fn us106_t_mutated_asts_never_panic(
        which in 0usize..3,
        mutations in prop::collection::vec(any_mutation(), 1..4),
        seed in any::<u64>(),
        picks in prop::collection::vec(any::<u16>(), 0..30),
    ) {
        let base = base_json([nim(), war(), SINK][which]);
        let mutated = mutate(&base, &mutations);
        let Ok(program) = serde_json::from_value::<Program>(mutated) else {
            return Ok(());
        };
        if let Ok(rules) = Rules::compile(&program) {
            exercise(&rules, seed, &picks);
        }
    }
}

fn deep_paren(depth: usize) -> Expr {
    let mut e = Expr::Int {
        value: 1,
        span: Default::default(),
    };
    for _ in 0..depth {
        e = Expr::Paren {
            expr: Box::new(e),
            span: Default::default(),
        };
    }
    e
}

const DEEP_BASE: &str = r#"components {
  counter r: int 0 to 10 = 0
}

setup {
  r = 1
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go {
    effect {
      r = 2
    }
  }
}

end {
  condition stop {
    when: r == 9
    outcome: draw
  }
}"#;

// US-106 N-8: an AST nested far deeper than the parser allows (section
// 4.4, 20 levels; the engine's own guard is deeper) is rejected with
// E1038, not a stack overflow.
#[test]
fn us106_t_deep_expression_is_rejected() {
    let mut program = rs_dsl::parse(&src("", "2", DEEP_BASE)).expect("parse");
    match program.setup.first_mut() {
        Some(Stmt::Assign(a)) => a.value = deep_paren(2_000),
        other => panic!("unexpected {other:?}"),
    }
    let err = Rules::compile(&program).expect_err("too deep");
    assert_eq!(err.code, ErrorCode::E1038, "{err}");
    // Exactly at the parser's limit still compiles.
    let mut program = rs_dsl::parse(&src("", "2", DEEP_BASE)).expect("parse");
    match program.setup.first_mut() {
        Some(Stmt::Assign(a)) => a.value = deep_paren(10),
        other => panic!("unexpected {other:?}"),
    }
    Rules::compile(&program).expect("10 parentheses are fine");
}

// US-106 N-8: deeply nested statements are rejected the same way.
#[test]
fn us106_t_deep_statements_are_rejected() {
    let mut program = rs_dsl::parse(&src(
        "",
        "2",
        &DEEP_BASE.replace(
            "setup {\n  r = 1\n}",
            "setup {\n  if true {\n    r = 1\n  }\n}",
        ),
    ))
    .expect("parse");
    let Some(Stmt::If(template)) = program.setup.first().cloned() else {
        panic!("if expected");
    };
    let mut stmt = Stmt::If(template.clone());
    // 1_000 levels: far beyond any limit, small enough for the test's own
    // recursive drop of the AST on the default test stack.
    for _ in 0..1_000 {
        let mut wrapper = template.clone();
        if let Some(branch) = wrapper.branches.first_mut() {
            branch.body = vec![stmt];
        }
        stmt = Stmt::If(wrapper);
    }
    program.setup = vec![stmt];
    let err = Rules::compile(&program).expect_err("too deep");
    assert_eq!(err.code, ErrorCode::E1038, "{err}");
}
