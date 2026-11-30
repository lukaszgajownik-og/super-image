//! US-106 E-1 E-7 N-8 D-3: edge cases of the state machine (spec sections
//! 6.4, 8.1, 8.5, 10.2, 10.8, 7.13), written by the tester from the spec
//! and the public API only.

mod tester_common;

use rs_engine::{Action, ArgValue, ErrorCode, Operation, ParamValue};
use tester_common::*;

fn trigger_budget_game() -> String {
    src(
        "param n: int 0 to 2_000_000 = 0\n  param extra: bool = false",
        "2",
        r#"components {
  token stone { start: a }
  counter c: int 0 to 2_000_000 = 0
  counter d: int 0 to 1 = 0
  counter e: int 0 to 1 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

turn {
  order: seats
  step main { choose: run }
}

actions {
  action run {
    effect {
      for i in 1 to n {
        c = i
      }
      if extra {
        e = 1
      }
      move 1 from a to b
    }
  }
}

triggers {
  trigger fired {
    on: emptied(a)
    effect {
      d = 1
    }
  }
}

end {
  condition stop {
    when: d == 1 and e == 0 and c == 7
    outcome: draw
  }
}"#,
    )
}

fn run_trigger_budget(n: i64, extra: bool) -> Result<rs_engine::State, rs_engine::RuleError> {
    let state = start_with(
        &trigger_budget_game(),
        2,
        0,
        &[
            ("n", ParamValue::Int(n)),
            ("extra", ParamValue::Bool(extra)),
        ],
    )
    .expect("new_game");
    rs_engine::apply(&state, &Action::new(1, "run"))
}

// US-106 D-3 (section 10.8): a trigger firing counts one step, before its
// effect; the step that would exceed the budget is located at the trigger.
#[test]
fn us106_t_trigger_firing_counts_one_step() {
    let source = trigger_budget_game();
    let line_of = |needle: &str| {
        let i = source
            .lines()
            .position(|l| l.trim() == needle)
            .expect(needle);
        u32::try_from(i + 1).expect("line")
    };
    // 2n + 1 (move) + 1 (firing) + 1 (`d = 1`).
    let ok = run_trigger_budget(499_998, true).expect("2 * 499_998 + 4 = 1_000_000 steps");
    assert_eq!(counter(&ok, "d"), 1);
    let err = expect_code(run_trigger_budget(499_999, false), ErrorCode::E3006);
    let span = err.span.expect("located");
    assert_eq!(
        span.line,
        line_of("d = 1"),
        "at `d = 1` in the trigger (step 1_000_001)"
    );
    // 2n + 1 (`e = 1`) + 1 (move) = 1_000_000, the firing is step 1_000_001.
    let err = expect_code(run_trigger_budget(499_999, true), ErrorCode::E3006);
    let span = err.span.expect("located");
    assert_eq!(
        span.line,
        line_of("trigger fired {"),
        "at the trigger `fired`"
    );
}

fn effect_game(effect: &str) -> String {
    src(
        "",
        "2",
        &format!(
            r#"components {{
  counter c: int -9_007_199_254_740_991 to 9_007_199_254_740_991 = 0
  counter d: int 0 to 1 = 0
}}

turn {{
  order: seats
  step main {{ choose: run }}
}}

actions {{
  action run {{
    effect {{
{effect}
    }}
  }}
}}

end {{
  condition stop {{
    when: d == 1 and c == 3
    outcome: draw
  }}
}}"#
        ),
    )
}

fn run_effect(effect: &str) -> Result<rs_engine::State, rs_engine::RuleError> {
    let state = start(&effect_game(effect), 2, 0);
    rs_engine::apply(&state, &Action::new(1, "run"))
}

const MIN: &str = "(-9_007_199_254_740_991 * 1024 - 1024)";
const MAX: &str = "(9_007_199_254_740_991 * 1024 + 1023)";

// US-106 D-3 (sections 8.1, 10.8): `any` stops at the first `true`, `all`
// at the first `false`, `and`/`or` do not evaluate the right side when the
// left decides: elements that are not visited count no steps.
#[test]
fn us106_t_short_circuit_visits_only_what_it_needs() {
    for effect in [
        "      if any(i == 2 for i in 1 to 9_007_199_254_740_991) {\n        d = 1\n      }",
        "      if not all(i < 3 for i in 1 to 9_007_199_254_740_991) {\n        d = 1\n      }",
        "      if d == 1 and sum(1 for i in 1 to 9_007_199_254_740_991) > 0 {\n        c = 1\n      }\n      d = 1",
        "      if d == 0 or sum(1 for i in 1 to 9_007_199_254_740_991) > 0 {\n        d = 1\n      }",
    ] {
        let state = run_effect(effect).unwrap_or_else(|e| panic!("{effect}: {e}"));
        assert_eq!(counter(&state, "d"), 1, "{effect}");
    }
}

// US-106 D-3 N-8 (section 10.8): huge loops and comprehensions stop with
// E3006, also over the full 64-bit range, without materialising the set.
#[test]
fn us106_t_huge_ranges_stop_at_the_budget() {
    for effect in [
        "      for i in 1 to 9_007_199_254_740_991 {\n        c = i\n      }".to_owned(),
        format!("      for i in {MIN} to {MAX} {{\n        d = 1\n      }}"),
        format!("      c = sum(1 for i in {MIN} to {MAX})"),
        format!("      if all(i == i for i in {MIN} to {MAX}) {{\n        d = 1\n      }}"),
        "      for i in 1 to 1_000 {\n        for j in 1 to 1_000 {\n          c = j\n        }\n      }"
            .to_owned(),
    ] {
        let err = expect_code(run_effect(&effect), ErrorCode::E3006);
        assert!(err.span.is_some(), "{effect}");
    }
    // Empty ranges run nothing.
    let state = run_effect(&format!(
        "      for i in {MAX} to {MIN} {{\n        d = 1\n      }}\n      c = sum(1 for i in 5 to 4)"
    ))
    .expect("empty");
    assert_eq!((counter(&state, "c"), counter(&state, "d")), (0, 0));
    // A range that ends at i64::MAX must stop there, not overflow.
    let state = run_effect(&format!(
        "      for i in {MAX} - 2 to {MAX} {{\n        c = c + 1\n      }}"
    ))
    .expect("three iterations up to i64::MAX");
    assert_eq!(counter(&state, "c"), 3);
    let state = run_effect(&format!("      c = sum(1 for i in {MIN} to {MIN} + 2)"))
        .expect("three elements from i64::MIN");
    assert_eq!(counter(&state, "c"), 3);
}

// US-106 E-1 (section 8.5): `count(s)` of a set and empty or huge sums.
// (`count(1 to 5)` does not parse: the grammar of call arguments has no
// `A to B`, although section 8.5 lists a range among the sets of `count`.)
#[test]
fn us106_t_count_of_sets() {
    for (expr, expected) in [
        ("count(players)", Ok(2)),
        ("sum(1 for i in -3 to 3)", Ok(7)),
        ("sum(i for i in -3 to 3)", Ok(0)),
        ("sum(i * i for i in -3 to 3)", Ok(28)),
        (
            "sum(i for i in 9_007_199_254_740_990 to 9_007_199_254_740_991) - 9_007_199_254_740_991",
            Ok(9_007_199_254_740_990),
        ),
        (
            "sum(9_007_199_254_740_991 * 1024 for i in 1 to 2)",
            Err(ErrorCode::E3003),
        ),
    ] {
        let state = run_effect(&format!("      c = {expr}"));
        assert_eq!(
            state.map(|s| counter(&s, "c")).map_err(|e| e.code),
            expected,
            "{expr}"
        );
    }
}

// US-106 E-1 (sections 6.4, 12.2): counter and zone instances keyed by an
// enum, a player or a cell, in key order; cell keys are `{"x", "y"}`.
#[test]
fn us106_t_keyed_instances_in_key_order() {
    let game = src(
        "",
        "3",
        r#"components {
  enum side { west, east }
  token stone {
    copies: 4
    start: pool
  }
  counter mark per sq: int 0 to 99 = 0
  counter pts per player: int 0 to 9 = 0
  counter tally per side: int 0 to 9 = 0
}

board {
  grid field {
    cell sq
    width: 2
    height: 2
  }
}

zones {
  zone pool { visibility: public }
  zone spot per sq { visibility: public }
}

setup {
  for s in sq {
    mark(s) = s.x * 10 + s.y
  }
  move 1 from pool to spot(sq(2, 1))
  for p in players {
    pts(p) = seat(p)
  }
  tally(east) = 2
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      tally(west) = 1
    }
  }
}

end {
  condition stop {
    when: tally(west) == 9
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 3, 0);
    let obs = rs_engine::observation(&state, 1);
    let counters: Vec<String> = obs
        .counters
        .iter()
        .map(|c| serde_json::to_string(c).expect("json"))
        .collect();
    assert_eq!(
        counters,
        [
            r#"{"counter":"mark","key":{"x":1,"y":1},"value":11}"#,
            r#"{"counter":"mark","key":{"x":2,"y":1},"value":21}"#,
            r#"{"counter":"mark","key":{"x":1,"y":2},"value":12}"#,
            r#"{"counter":"mark","key":{"x":2,"y":2},"value":22}"#,
            r#"{"counter":"pts","key":1,"value":1}"#,
            r#"{"counter":"pts","key":2,"value":2}"#,
            r#"{"counter":"pts","key":3,"value":3}"#,
            r#"{"counter":"tally","key":"west","value":0}"#,
            r#"{"counter":"tally","key":"east","value":2}"#,
        ]
    );
    let spots: Vec<(String, u64)> = obs
        .zones
        .iter()
        .filter(|z| z.zone == "spot")
        .map(|z| (serde_json::to_string(&z.key).expect("json"), z.count))
        .collect();
    assert_eq!(
        spots,
        [
            (r#"{"x":1,"y":1}"#.to_owned(), 0),
            (r#"{"x":2,"y":1}"#.to_owned(), 1),
            (r#"{"x":1,"y":2}"#.to_owned(), 0),
            (r#"{"x":2,"y":2}"#.to_owned(), 0),
        ]
    );
    assert_eq!(
        state.counter("mark", Some(&ArgValue::Cell { x: 2, y: 1 })),
        Some(21)
    );
}

// US-106 E-1 (section 10.5): a `per player` trigger watching `hand(player)`
// fires only for the hand that was emptied.
#[test]
fn us106_t_per_key_trigger_fires_for_its_own_zone() {
    let game = src(
        "",
        "3",
        r#"components {
  token stone {
    copies: 3
    start: pool
  }
  counter hits per player: int 0 to 9 = 0
}

zones {
  zone pool { visibility: public }
  zone hand per player { visibility: owner }
}

setup {
  deal all from pool to hand
}

turn {
  order: seats
  step main { choose: drop }
}

actions {
  action drop {
    effect {
      move 1 from hand(actor) to pool
    }
  }
}

triggers {
  trigger empty per player {
    on: emptied(hand(player))
    effect {
      hits(player) += 1
    }
  }
}

end {
  condition stop {
    when: count(pool) == 3
    outcome: win(actor)
  }
}"#,
    );
    let s = start(&game, 3, 0);
    let s = play(&s, "drop");
    assert_eq!(
        [1, 2, 3].map(|p| counter_at(&s, "hits", seat(p))),
        [1, 0, 0]
    );
    let s = play(&play(&s, "drop"), "drop");
    assert_eq!(
        [1, 2, 3].map(|p| counter_at(&s, "hits", seat(p))),
        [1, 1, 1]
    );
    assert_eq!(rs_engine::outcome(&s).expect("over").ranks, [2, 2, 1]);
}

// US-106 E-1 (sections 7.3, 8.5): one player; `next(p)` is the same seat.
#[test]
fn us106_t_single_player_game() {
    let game = src(
        "",
        "1",
        r#"components {
  counter c: int 0 to 9 = 0
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go {
    effect {
      c += seat(next(actor))
    }
  }
}

end {
  condition stop {
    when: c == 3
    outcome: win(actor)
  }
}"#,
    );
    let mut s = start(&game, 1, 0);
    for _ in 0..3 {
        assert_eq!(s.current_player(), 1);
        s = play(&s, "go");
    }
    assert_eq!(s.turns(), 3);
    assert_eq!(rs_engine::outcome(&s).expect("over").ranks, [1]);
}

// US-106 E-1 (sections 10.4, 10.9): a rule error in an end condition fails
// `apply` and leaves the input unchanged; one in a `require` fails
// `legal_actions`.
#[test]
fn us106_t_errors_in_conditions_and_requires() {
    let game = src(
        "",
        "2",
        r#"components {
  card c(v: int 1 to 2) { start: deck }
  counter z: int 0 to 1 = 0
}

zones {
  zone deck {
    visibility: public
    ordered: true
  }
  zone pile {
    visibility: public
    ordered: true
  }
}

turn {
  order: seats
  step main { choose: draw }
}

actions {
  action draw {
    require { 1 / (2 - count(pile)) >= 0 }
    effect {
      move 1 from deck to pile
    }
  }
}

end {
  condition peek {
    when: top(deck).v == 9
    outcome: draw
  }
}"#,
    );
    let s = start(&game, 2, 0);
    let s = play(&s, "draw");
    let before = s.snapshot();
    let err = expect_code(
        rs_engine::apply(&s, &Action::new(2, "draw")),
        ErrorCode::E3005,
    );
    assert_eq!(err.operation, Operation::Apply);
    assert_eq!(err.action, Some(Action::new(2, "draw")));
    assert_eq!(s.snapshot(), before);
    // Two cards in the pile: the require divides by zero.
    let game2 = game.replace("top(deck).v == 9", "count(deck) == 9");
    let s = play(&play(&start(&game2, 2, 0), "draw"), "draw");
    let err = expect_code(rs_engine::legal_actions(&s, 1), ErrorCode::E3004);
    assert_eq!(err.operation, Operation::LegalActions { player: 1 });
    // Asking for another seat checks nothing (section 10.3 step 1).
    assert_eq!(rs_engine::legal_actions(&s, 2).expect("empty"), []);
}

// US-106 E-1 (section 7.13): invariants are not evaluated by `apply`;
// `check_invariants` lists the violated ones in declaration order and
// reports a rule error with the invariant's name.
#[test]
fn us106_t_invariants() {
    let game = src(
        "",
        "2",
        r#"components {
  card c(v: int 1 to 2) { start: deck }
  counter n: int 0 to 9 = 0
}

zones {
  zone deck {
    visibility: public
    ordered: true
  }
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go {
    effect {
      n += 1
    }
  }
}

end {
  condition stop {
    when: n == 9
    outcome: draw
  }
}

invariants {
  invariant zz_small: n < 1
  invariant top_is_one: top(deck).v == 1 or n >= 0
  invariant aa_tiny: n < 2
  invariant ten_over_two_minus_n: 10 / (2 - n) > 0
}"#,
    );
    let s = start(&game, 2, 0);
    assert_eq!(
        rs_engine::check_invariants(&s).expect("ok"),
        Vec::<String>::new()
    );
    let s = play(&s, "go");
    assert_eq!(rs_engine::check_invariants(&s).expect("ok"), ["zz_small"]);
    let s = play(&s, "go");
    let err = expect_code(rs_engine::check_invariants(&s), ErrorCode::E3004);
    assert_eq!(
        err.operation,
        Operation::Invariant {
            name: "ten_over_two_minus_n".into()
        }
    );
    let s = play(&s, "go");
    assert_eq!(
        rs_engine::check_invariants(&s).expect("ok"),
        ["zz_small", "aa_tiny", "ten_over_two_minus_n"]
    );
}

// US-106 E-1 (sections 7.4, 7.9, 10.2): instance limits that depend on
// params are checked by `new_game`.
#[test]
fn us106_t_instance_limits_follow_overrides() {
    let game = src(
        "param copies_n: int -1 to 2_000_000 = 1\n  param width_n: int 0 to 2_000_000 = 2\n  param combos: int 1 to 70_000 = 2",
        "2",
        r#"components {
  token stone {
    copies: copies_n
    start: pool
  }
  counter c: int 0 to 1 = 0
}

board {
  grid field {
    cell sq
    width: width_n
    height: 1
  }
}

zones {
  zone pool { visibility: public }
}

turn {
  order: seats
  step main { choose: pick }
}

actions {
  action pick(k: int 1 to combos) {
    effect {
      c = 1
    }
  }
}

end {
  condition stop {
    when: c == 1
    outcome: draw
  }
}"#,
    );
    let with = |k: &str, v: i64| start_with(&game, 2, 0, &[(k, ParamValue::Int(v))]);
    with("copies_n", 0).expect("no stones");
    let s = with("copies_n", 1_048_576).expect("exactly the limit");
    assert_eq!(s.component_count(), 1_048_576);
    expect_code(with("copies_n", 1_048_577), ErrorCode::E2033);
    expect_code(with("copies_n", -1), ErrorCode::E2034);
    expect_code(with("width_n", 0), ErrorCode::E2032);
    let s = with("combos", 65_536).expect("exactly the limit");
    assert_eq!(
        rs_engine::legal_actions(&s, 1).expect("legal").len(),
        65_536
    );
    expect_code(with("combos", 65_537), ErrorCode::E2028);
}
