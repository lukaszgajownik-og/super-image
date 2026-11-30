//! US-106 E-1 E-7: black-box tests of the execution model (spec sections
//! 8.2, 9, 10.4 – 10.8, 11): triggers, end conditions, scoring, the step
//! budget, integer arithmetic, `move`, `deal`, `shuffle` and `roll`.
//! Written by the tester from the spec and the public API only.

mod tester_common;

use rs_engine::rng::Rng;
use rs_engine::{Action, ArgValue, ErrorCode, Operation, ParamValue};
use tester_common::*;

// ---------------------------------------------------------------- triggers

const PING_PONG: &str = r#"components {
  token stone { start: a }
  counter t1: int 0 to 10 = 0
  counter t2: int 0 to 10 = 0
  counter log: int 0 to 999_999_999 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go {
    effect {
      move all from b to a
      move 1 from a to b
      log = log * 10 + 9
    }
  }
}

triggers {
  trigger back {
    on: emptied(a)
    effect {
      t1 += 1
      log = log * 10 + 1
      move 1 from b to a
    }
  }

  trigger forth {
    on: emptied(b)
    effect {
      t2 += 1
      log = log * 10 + 2
      move 1 from a to b
    }
  }
}

end {
  condition twice {
    when: t1 >= 2
    outcome: win(actor)
  }
}"#;

// US-106 E-1 (section 10.5): triggers run depth-first right after the
// statement, each instance at most once per unit, and the set of fired
// instances starts empty in every unit; `win(actor)` names the player of
// the last action.
#[test]
fn us106_t_trigger_ping_pong_fires_each_instance_once_per_unit() {
    let state = start(&src("", "2", PING_PONG), 2, 0);
    let s1 = play(&state, "go");
    assert_eq!(counter(&s1, "log"), 129);
    assert_eq!((counter(&s1, "t1"), counter(&s1, "t2")), (1, 1));
    assert_eq!(ids(&s1, "b", None), [0]);
    assert!(!rs_engine::is_terminal(&s1));
    let s2 = play(&s1, "go");
    assert_eq!(counter(&s2, "log"), 129_219);
    assert_eq!((counter(&s2, "t1"), counter(&s2, "t2")), (2, 2));
    assert_eq!(ids(&s2, "b", None), [0]);
    let outcome = rs_engine::outcome(&s2).expect("over");
    assert_eq!(outcome.condition, "twice");
    assert_eq!(outcome.key, None);
    assert_eq!(outcome.ranks, [2, 1], "seat 2 made the last action");
}

// US-106 E-1 (sections 6.4, 10.5): triggers of one event fire in instance
// order (declaration order, then key order), not by name; a trigger whose
// guard is false is not marked and fires later in the same unit; triggers
// fire in setup.
#[test]
fn us106_t_triggers_fire_in_instance_order_and_guards_do_not_mark() {
    let game = src(
        "",
        "3",
        r#"components {
  token stone {
    copies: 2
    start: a
  }
  counter log: int 0 to 999_999_999 = 0
  counter armed: int 0 to 1 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

setup {
  move 1 from a to b
  move 1 from a to b
  move all from b to a
  armed = 1
  move all from a to b
  move all from b to a
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      armed = 1
    }
  }
}

triggers {
  trigger zfirst per player {
    on: emptied(a)
    effect {
      log = log * 10 + seat(player)
    }
  }

  trigger asecond {
    on: emptied(a)
    effect {
      log = log * 10 + 7
    }
  }

  trigger guarded {
    on: emptied(b)
    when: armed == 1
    effect {
      log = log * 10 + 8
    }
  }
}

end {
  condition stop {
    when: armed == 0
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 3, 0);
    assert_eq!(counter(&state, "log"), 12_378);
}

// US-106 E-1 (section 10.5): a trigger's effect runs completely, with the
// triggers it fires, before the statement after the one that fired it.
#[test]
fn us106_t_trigger_cascade_is_depth_first() {
    let game = src(
        "",
        "2",
        r#"components {
  token stone {
    copies: 2
    start: a
  }
  counter log: int 0 to 999_999 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
  zone c { visibility: public }
}

setup {
  move 1 from a to b
  move 1 from a to c
  log = log * 10 + 4
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      log = 0
    }
  }
}

triggers {
  trigger first {
    on: emptied(a)
    effect {
      log = log * 10 + 1
      move 1 from b to c
      log = log * 10 + 3
    }
  }

  trigger second {
    on: emptied(b)
    effect {
      log = log * 10 + 2
    }
  }
}

end {
  condition stop {
    when: log == 1
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    assert_eq!(counter(&state, "log"), 1234);
}

const ACTOR_TRIGGER: &str = r#"components {
  token stone {
    copies: 2
    start: a
  }
  counter lazy: int 0 to 1 = 0
  counter who: int 0 to 9 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

setup {
  move all from a to b
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go {
    effect {
      lazy = 1
      move all from b to a
      move all from a to b
    }
  }
}

triggers {
  trigger t {
    on: emptied(a)
    effect {
      if lazy == 1 {
        who = seat(actor)
      }
    }
  }
}

end {
  condition stop {
    when: who == 9
    outcome: draw
  }
}"#;

// US-106 E-1 (section 7.10): `actor` evaluated in a trigger during setup is
// E3011 at evaluation, and a trigger that mentions `actor` only in a branch
// that does not run in setup does not fail; during an action it is the
// actor of that action.
#[test]
fn us106_t_actor_in_a_setup_trigger_is_e3011_only_when_evaluated() {
    let ok = src("", "2", ACTOR_TRIGGER);
    let state = start(&ok, 2, 0);
    assert_eq!(counter(&state, "who"), 0);
    let state = play(&state, "go");
    assert_eq!(counter(&state, "who"), 1);
    let state = play(&state, "go");
    assert_eq!(counter(&state, "who"), 2);

    let failing = ok.replace("if lazy == 1 {", "if lazy == 0 {");
    let err = new_game_err(&failing, 2, 0);
    assert_eq!(code(&err), "E3011");
    assert_eq!(
        err.operation,
        Operation::NewGame {
            player_count: 2,
            seed: 0
        }
    );
    assert!(err.span.is_some());
}

// ------------------------------------------------------- end and scoring

const ENDS: &str = r#"components {
  counter score per player: int 0 to 100 = 0
  counter gems per player: int 0 to 100 = 0
  counter done: int 0 to 1 = 0
}

setup {
  for p in players {
    if seat(p) == 1 {
      score(p) = 5
      gems(p) = 1
    } else if seat(p) == 2 {
      score(p) = 7
    } else if seat(p) == 3 {
      score(p) = 5
      gems(p) = 1
    } else {
      score(p) = 5
      gems(p) = 2
    }
  }
  done = 1
}

turn {
  order: seats
  step main { choose: finish }
}

actions {
  action finish {
    effect {
      done = 1
    }
  }
}

end {
  condition zz_first {
    when: done == 1
    outcome: by_score
  }

  condition aa_second {
    when: done == 1
    outcome: draw
  }
}

scoring {
  final {
    for p in players {
      if seat(p) == 2 {
        score(p) -= 2
      }
    }
  }
  rank_by: score, gems
}"#;

// US-106 E-1 (sections 7.11, 7.12, 10.4, 10.6): end conditions are not
// checked after setup; the first condition in declaration order wins;
// `final` runs before ranking; ranks compare `rank_by` lexicographically
// with competition ranking.
#[test]
fn us106_t_by_score_runs_final_then_ranks_with_ties() {
    let state = start(&src("", "4", ENDS), 4, 0);
    assert!(!rs_engine::is_terminal(&state), "no end check after setup");
    assert_eq!(rs_engine::outcome(&state), None);
    let over = play(&state, "finish");
    let outcome = rs_engine::outcome(&over).expect("over");
    assert_eq!(outcome.condition, "zz_first");
    assert_eq!(outcome.key, None);
    // After final: scores 5, 5, 5, 5; gems 1, 0, 1, 2.
    assert_eq!(outcome.ranks, [2, 4, 2, 1]);
    assert_eq!(
        counter_at(&over, "score", seat(2)),
        5,
        "final changed the state"
    );
    // A finished game: no legal actions, apply is E3008 even for a
    // malformed action (section 10.4 step 1).
    for seat in 0..=5 {
        assert_eq!(rs_engine::legal_actions(&over, seat).expect("ok"), []);
    }
    expect_code(
        rs_engine::apply(&over, &Action::new(1, "finish")),
        ErrorCode::E3008,
    );
    expect_code(
        rs_engine::apply(&over, &Action::new(9, "nope")),
        ErrorCode::E3008,
    );
    // Only the first `rank_by` counter: 5, 5, 5, 5 → all share rank 1.
    let one = src(
        "",
        "4",
        &ENDS.replace("rank_by: score, gems", "rank_by: score"),
    );
    let over = play(&start(&one, 4, 0), "finish");
    assert_eq!(rs_engine::outcome(&over).expect("over").ranks, [1, 1, 1, 1]);
}

// US-106 E-1 (sections 6.4, 10.6): a `per player` condition is checked in
// key order and records its key; `lose(p)` ranks p 2 and everyone else 1.
#[test]
fn us106_t_per_player_condition_uses_key_order() {
    let game = src(
        "",
        "4",
        &ENDS.replace(
            "condition zz_first {\n    when: done == 1\n    outcome: by_score\n  }",
            "condition low per player {\n    when: done == 1 and gems(player) < 2\n    outcome: lose(player)\n  }",
        ),
    );
    let over = play(&start(&game, 4, 0), "finish");
    let outcome = rs_engine::outcome(&over).expect("over");
    assert_eq!(outcome.condition, "low");
    assert_eq!(outcome.key, Some(ArgValue::Int(1)));
    assert_eq!(outcome.ranks, [2, 1, 1, 1]);
    let json = serde_json::to_string(outcome).expect("json");
    assert_eq!(json, r#"{"condition":"low","key":1,"ranks":[2,1,1,1]}"#);
}

// US-106 E-1 (sections 7.8, 10.4, 10.10): steps follow each other, `turns`
// grows at the end of the turn before the end conditions, and the final
// state shows the step and player the next turn would have started with.
#[test]
fn us106_t_turn_limit_counts_turns_before_end_conditions() {
    let game = src(
        "param limit: int 1 to 10 = 3",
        "2",
        r#"components {
  counter c: int 0 to 100 = 0
}

turn {
  order: seats
  step one { choose: a }
  step two { choose: b }
}

actions {
  action a {
    effect {
      c += 1
    }
  }

  action b {
    effect {
      c += 1
    }
  }
}

end {
  condition limit_hit {
    when: turns >= limit
    outcome: draw
  }
}"#,
    );
    let mut state = start(&game, 2, 0);
    let mut seen = vec![(
        state.current_player(),
        state.step_name().to_owned(),
        state.turns(),
    )];
    while !rs_engine::is_terminal(&state) {
        let text = if state.step_name() == "one" { "a" } else { "b" };
        state = play(&state, text);
        seen.push((
            state.current_player(),
            state.step_name().to_owned(),
            state.turns(),
        ));
    }
    let expected: Vec<(u32, String, i64)> = [
        (1, "one", 0),
        (1, "two", 0),
        (2, "one", 1),
        (2, "two", 1),
        (1, "one", 2),
        (1, "two", 2),
        (2, "one", 3),
    ]
    .iter()
    .map(|(p, s, t)| (*p, (*s).to_owned(), *t))
    .collect();
    assert_eq!(seen, expected);
    assert_eq!(counter(&state, "c"), 6);
    let outcome = rs_engine::outcome(&state).expect("over");
    assert_eq!(outcome.condition, "limit_hit");
    assert_eq!(outcome.ranks, [1, 1]);
}

// US-106 E-1 (section 7.8): a player with no legal action is a deadlock,
// not a terminal state and not an error.
#[test]
fn us106_t_no_legal_action_is_a_deadlock_not_an_error() {
    let game = src(
        "",
        "2",
        r#"components {
  token stone { start: a }
  counter c: int 0 to 1 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

turn {
  order: seats
  step main { choose: take }
}

actions {
  action take {
    require { count(a) > 0 }
    effect {
      move 1 from a to b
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
    let state = play(&start(&game, 2, 0), "take");
    assert!(!rs_engine::is_terminal(&state));
    assert_eq!(rs_engine::legal_actions(&state, 2).expect("ok"), []);
    assert_eq!(rs_engine::outcome(&state), None);
}

// ------------------------------------------------------------ step budget

fn budget_game(body: &str) -> String {
    src(
        "param n: int 0 to 2_000_000 = 500_000\n  param extra: bool = false",
        "2",
        &format!(
            r#"components {{
  counter c: int 0 to 2_000_000 = 0
  counter d: int 0 to 1 = 0
}}

turn {{
  order: seats
  step main {{ choose: run }}
}}

actions {{
  action run {{
    effect {{
{body}
    }}
  }}
}}

end {{
  condition stop {{
    when: d == 1 and c == 0
    outcome: draw
  }}
}}"#
        ),
    )
}

fn run_budget(body: &str, n: i64, extra: bool) -> Result<rs_engine::State, rs_engine::RuleError> {
    let state = start_with(
        &budget_game(body),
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

// US-106 E-1 D-3 (section 10.8): every iteration of a `for` body and every
// primitive statement counts one step; `if` counts nothing; exactly
// 1_000_000 steps succeed, step 1_000_001 is E3006.
#[test]
fn us106_t_step_budget_is_exact_for_loops() {
    let body =
        "      for i in 1 to n {\n        c = i\n      }\n      if extra {\n        d = 1\n      }";
    assert_eq!(rs_engine::STEP_BUDGET, 1_000_000);
    let ok = run_budget(body, 500_000, false).expect("exactly 1_000_000 steps");
    assert_eq!(counter(&ok, "c"), 500_000);
    let ok = run_budget(body, 499_999, true).expect("1 + 2 * 499_999 steps");
    assert_eq!(counter(&ok, "d"), 1);
    let err = expect_code(run_budget(body, 500_000, true), ErrorCode::E3006);
    assert_eq!(err.operation, Operation::Apply);
    assert!(err.span.is_some(), "E3006 is located");
}

// US-106 E-1 D-3 (section 10.8): each element of `sum` counts one step,
// plus the assignment.
#[test]
fn us106_t_step_budget_is_exact_for_comprehensions() {
    let body = "      c = sum(1 for i in 1 to n)";
    let ok = run_budget(body, 999_999, false).expect("999_999 elements + 1 statement");
    assert_eq!(counter(&ok, "c"), 999_999);
    expect_code(run_budget(body, 1_000_000, false), ErrorCode::E3006);
}

// US-106 E-1 D-3 (section 10.8): setup is one unit with its own budget;
// exceeding it fails `new_game`.
#[test]
fn us106_t_step_budget_applies_to_setup() {
    let game = |n: u32| {
        src(
            &format!("param n: int 0 to 2_000_000 = {n}"),
            "2",
            r#"components {
  counter c: int 0 to 2_000_000 = 0
}

setup {
  for i in 1 to n {
    c = i
  }
}

turn {
  order: seats
  step main { choose: run }
}

actions {
  action run {
    effect {
      c = 0
    }
  }
}

end {
  condition stop {
    when: c == 1
    outcome: draw
  }
}"#,
        )
    };
    let state = start(&game(500_000), 2, 0);
    assert_eq!(counter(&state, "c"), 500_000);
    let err = new_game_err(&game(500_001), 2, 0);
    assert_eq!(code(&err), "E3006");
}

// ------------------------------------------------------------- arithmetic

fn eval(expr: &str) -> Result<i64, &'static str> {
    let game = src(
        "",
        "2",
        &format!(
            r#"components {{
  counter r: int -9_007_199_254_740_991 to 9_007_199_254_740_991 = 0
}}

setup {{
  r = {expr}
}}

turn {{
  order: seats
  step main {{ choose: noop }}
}}

actions {{
  action noop {{
    effect {{
      r = 0
    }}
  }}
}}

end {{
  condition stop {{
    when: r == 1
    outcome: draw
  }}
}}"#
        ),
    );
    match rs_engine::new_game(&rules(&game), 2, 0, &no_overrides()) {
        Ok(state) => Ok(counter(&state, "r")),
        Err(e) => Err(e.code.as_str()),
    }
}

/// `i64::MAX` and `i64::MIN` written with literals of at most 2^53 − 1.
const MAX: &str = "(9_007_199_254_740_991 * 1024 + 1023)";
const MIN: &str = "(-9_007_199_254_740_991 * 1024 - 1024)";

// US-106 D-4 (section 8.2): floor division, `mod` with the sign of the
// divisor, E3004 for a zero divisor, E3003 for every operation whose exact
// result leaves the 64-bit range (also intermediate ones), and E3002 for a
// value that fits i64 but not the counter.
#[test]
fn us106_t_integer_arithmetic_follows_section_8_2() {
    let cases: Vec<(String, Result<i64, &str>)> = vec![
        ("7 / 2".into(), Ok(3)),
        ("-7 / 2".into(), Ok(-4)),
        ("7 / -2".into(), Ok(-4)),
        ("-7 / -2".into(), Ok(3)),
        ("-6 / 3".into(), Ok(-2)),
        ("0 / -5".into(), Ok(0)),
        ("-1 / 5".into(), Ok(-1)),
        ("7 mod 3".into(), Ok(1)),
        ("-7 mod 3".into(), Ok(2)),
        ("7 mod -3".into(), Ok(-2)),
        ("-7 mod -3".into(), Ok(-1)),
        ("-1 mod 5".into(), Ok(4)),
        ("6 mod -3".into(), Ok(0)),
        ("5 / 0".into(), Err("E3004")),
        ("5 mod 0".into(), Err("E3004")),
        ("0 mod 0".into(), Err("E3004")),
        ("0 / (3 - 3)".into(), Err("E3004")),
        // Exactly i64::MAX and i64::MIN are fine as intermediate values.
        (format!("{MAX} - 9_007_199_254_740_991 * 1024"), Ok(1023)),
        (format!("{MIN} + 9_007_199_254_740_991 * 1024"), Ok(-1024)),
        (format!("{MIN} mod -1"), Ok(0)),
        (format!("{MIN} mod 7"), Ok(6)),
        (format!("{MIN} / 7 / 1_000_000"), Ok(-1_317_624_576_694)),
        (format!("{MAX} mod -10"), Ok(-3)),
        // One beyond is E3003.
        (format!("{MAX} + 1"), Err("E3003")),
        (format!("{MIN} - 1"), Err("E3003")),
        (format!("{MIN} / -1"), Err("E3003")),
        (format!("{MIN} * -1"), Err("E3003")),
        (format!("-{MIN}"), Err("E3003")),
        (format!("{MIN} * 2"), Err("E3003")),
        (
            "9_007_199_254_740_991 * 9_007_199_254_740_991".into(),
            Err("E3003"),
        ),
        // An intermediate overflow is an error even if the result would fit.
        ("(9_007_199_254_740_991 * 2048) / 4096".into(), Err("E3003")),
        (format!("{MAX} + 1 - 2"), Err("E3003")),
        // Fits in i64, not in the counter.
        ("9_007_199_254_740_991 + 1".into(), Err("E3002")),
        (format!("{MIN} / 7"), Err("E3002")),
        // `min` and `max`.
        ("min(-3, 2) * max(-3, 2)".into(), Ok(-6)),
    ];
    let mut failures = Vec::new();
    for (expr, expected) in &cases {
        let got = eval(expr);
        if got != *expected {
            failures.push(format!("{expr}: expected {expected:?}, got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// US-106 D-4 (section 9.5): `+=` and `-=` are checked like `+` and `-`, and
// the key of a counter is evaluated before the right side.
#[test]
fn us106_t_compound_assignment_is_checked() {
    assert_eq!(
        eval("9_007_199_254_740_991").ok(),
        Some(9_007_199_254_740_991)
    );
    let game = src(
        "",
        "2",
        r#"components {
  counter r: int 0 to 10 = 9
}

turn {
  order: seats
  step main { choose: up, down }
}

actions {
  action up(n: int 1 to 2) {
    effect {
      r += n
    }
  }

  action down(n: int 1 to 2) {
    effect {
      r -= n * 10
    }
  }
}

end {
  condition stop {
    when: r == 0
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    let after = play(&state, "up(n: 1)");
    assert_eq!(counter(&after, "r"), 10);
    let two = Action::new(1, "up").arg("n", ArgValue::Int(2));
    expect_code(rs_engine::apply(&state, &two), ErrorCode::E3002);
    let down = Action::new(1, "down").arg("n", ArgValue::Int(1));
    let err = expect_code(rs_engine::apply(&state, &down), ErrorCode::E3002);
    // The error carries the state before the operation.
    let before = err.state.clone().expect("state in the error");
    assert_eq!(before.snapshot(), state.snapshot());
}

// ------------------------------------------------------------- move, deal

const MOVES: &str = r#"components {
  card c(v: int 0 to 4) { start: deck }
}

zones {
  zone deck {
    visibility: hidden
    ordered: true
  }
  zone pile {
    visibility: public
    ordered: true
  }
  zone heap { visibility: public }
}

setup {
  move 3 from deck to pile
  move 1 from deck to bottom of deck
  move 2 from pile to heap
  move all from heap to bottom of pile
  move all from deck to bottom of pile
  move 2 from pile to pile
  move 2 from pile to bottom of pile
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      move 0 from deck to heap
    }
  }
}

end {
  condition stop {
    when: count(deck) == 5
    outcome: draw
  }
}"#;

// US-106 E-1 (sections 7.6, 9.1): one component at a time; position 0 is
// the top; an unordered zone gives and keeps the lowest ids; a move inside
// one zone follows the same rule.
#[test]
fn us106_t_move_semantics_one_component_at_a_time() {
    let state = start(&src("", "2", MOVES), 2, 0);
    assert_eq!(ids(&state, "pile", None), [2, 4, 3, 0, 1]);
    assert_eq!(ids(&state, "deck", None), [] as [u32; 0]);
    assert_eq!(ids(&state, "heap", None), [] as [u32; 0]);
    // Partial checks of the same sequence.
    let prefix = |n: usize| {
        let lines: Vec<&str> = MOVES.lines().collect();
        let start_at = lines.iter().position(|l| *l == "setup {").expect("setup");
        let mut kept: Vec<&str> = lines[..=start_at + n].to_vec();
        let end_at = lines.iter().position(|l| *l == "turn {").expect("turn");
        kept.push("}");
        kept.push("");
        kept.extend_from_slice(&lines[end_at..]);
        start(&src("", "2", &kept.join("\n")), 2, 0)
    };
    let s = prefix(1);
    assert_eq!(
        ids(&s, "pile", None),
        [2, 1, 0],
        "3 moves onto a pile reverse"
    );
    assert_eq!(ids(&s, "deck", None), [3, 4]);
    let s = prefix(2);
    assert_eq!(ids(&s, "deck", None), [4, 3], "top to the bottom of itself");
    let s = prefix(3);
    assert_eq!(ids(&s, "heap", None), [1, 2], "unordered zone sorted by id");
    assert_eq!(ids(&s, "pile", None), [0]);
    let s = prefix(4);
    assert_eq!(ids(&s, "pile", None), [0, 1, 2]);
}

fn single_setup(statement: &str) -> String {
    src(
        "",
        "2 to 3",
        &format!(
            r#"components {{
  card c(v: int 0 to 6) {{ start: deck }}
  counter emptied_deck: int 0 to 9 = 0
}}

zones {{
  zone deck {{
    visibility: hidden
    ordered: true
  }}
  zone hand per player {{
    visibility: owner
    ordered: true
  }}
  zone bag per player {{ visibility: owner }}
}}

setup {{
  {statement}
}}

turn {{
  order: seats
  step main {{ choose: noop }}
}}

actions {{
  action noop {{
    effect {{
      emptied_deck = 0
    }}
  }}
}}

triggers {{
  trigger watch {{
    on: emptied(deck)
    effect {{
      emptied_deck += 1
    }}
  }}
}}

end {{
  condition stop {{
    when: emptied_deck == 9
    outcome: draw
  }}
}}"#
        ),
    )
}

// US-106 E-1 (section 9.2): `deal N` gives rounds of one component per seat
// from seat 1; `deal all` deals one at a time to seats 1, 2, ..., n, 1, ...;
// the whole deal is one primitive statement for triggers.
#[test]
fn us106_t_deal_rounds_and_deal_all() {
    let s = start(&single_setup("deal 2 from deck to hand"), 3, 0);
    assert_eq!(ids(&s, "hand", Some(seat(1))), [3, 0]);
    assert_eq!(ids(&s, "hand", Some(seat(2))), [4, 1]);
    assert_eq!(ids(&s, "hand", Some(seat(3))), [5, 2]);
    assert_eq!(ids(&s, "deck", None), [6]);
    assert_eq!(counter(&s, "emptied_deck"), 0);

    let s = start(&single_setup("deal all from deck to hand"), 3, 0);
    assert_eq!(ids(&s, "hand", Some(seat(1))), [6, 3, 0]);
    assert_eq!(ids(&s, "hand", Some(seat(2))), [4, 1]);
    assert_eq!(ids(&s, "hand", Some(seat(3))), [5, 2]);
    assert_eq!(
        counter(&s, "emptied_deck"),
        1,
        "one event for the whole deal"
    );

    let s = start(&single_setup("deal all from deck to bag"), 3, 0);
    assert_eq!(ids(&s, "bag", Some(seat(1))), [0, 3, 6]);

    let s = start(&single_setup("deal 0 from deck to hand"), 3, 0);
    assert_eq!(ids(&s, "deck", None).len(), 7);

    // Two players: 7 cards, the first seat gets one more.
    let s = start(&single_setup("deal all from deck to hand"), 2, 0);
    assert_eq!(ids(&s, "hand", Some(seat(1))), [6, 4, 2, 0]);
    assert_eq!(ids(&s, "hand", Some(seat(2))), [5, 3, 1]);
}

// US-106 E-1 (sections 9.1, 9.2): not enough components is E3001, a
// negative amount E3010; N × n is compared exactly, so a huge N is E3001,
// not an overflow.
#[test]
fn us106_t_move_and_deal_errors() {
    for (statement, expected) in [
        ("deal 3 from deck to hand", "E3001"),
        ("deal -1 from deck to hand", "E3010"),
    ] {
        let err = new_game_err(&single_setup(statement), 3, 0);
        assert_eq!(code(&err), expected, "{statement}");
    }
    for (statement, expected) in [
        (
            "for p in players {\n    move 8 from deck to hand(p)\n  }",
            "E3001",
        ),
        (
            "for p in players {\n    move -1 from deck to hand(p)\n  }",
            "E3010",
        ),
        (
            "let huge = 9_007_199_254_740_991 * 1024 + 1023\n  deal huge from deck to hand",
            "E3001",
        ),
        (
            "let big = 9_007_199_254_740_991 * 512\n  deal big from deck to hand",
            "E3001",
        ),
    ] {
        let err = new_game_err(&single_setup(statement), 3, 0);
        assert_eq!(code(&err), expected, "{statement}");
    }
}

// ------------------------------------------------------------ randomness

fn random_setup(statements: &str) -> String {
    src(
        "",
        "2",
        &format!(
            r#"components {{
  card c(v: int 0 to 9) {{ start: deck }}
  token one {{ start: single }}
  counter log: int 0 to 99_999_999_999 = 0
}}

zones {{
  zone deck {{
    visibility: hidden
    ordered: true
  }}
  zone single {{
    visibility: hidden
    ordered: true
  }}
  zone empty {{
    visibility: hidden
    ordered: true
  }}
}}

setup {{
{statements}
}}

turn {{
  order: seats
  step main {{ choose: noop }}
}}

actions {{
  action noop {{
    effect {{
      log = 0
    }}
  }}
}}

end {{
  condition stop {{
    when: log == 1
    outcome: draw
  }}
}}"#
        ),
    )
}

// US-106 E-1 E-2 (section 11.5): the test vectors of shuffle and roll.
#[test]
fn us106_t_shuffle_and_roll_reproduce_the_spec_vectors() {
    let s = start(&random_setup("  shuffle deck"), 2, 42);
    assert_eq!(ids(&s, "deck", None), [7, 3, 8, 9, 5, 6, 4, 1, 0, 2]);
    let s = start(
        &random_setup("  for i in 1 to 10 {\n    let r = roll 1 to 6\n    log = log * 10 + r\n  }"),
        2,
        7,
    );
    assert_eq!(counter(&s, "log"), 1_315_365_552);
}

// US-106 E-2 (sections 9.3, 9.4, 11.3): shuffling 0 or 1 components draws
// nothing; `roll A to A` still draws one number; A > B and the full 64-bit
// range are E3009.
#[test]
fn us106_t_rng_draws_exactly_as_specified() {
    let untouched = Rng::rules(5).state();
    let s = start(&random_setup("  shuffle empty\n  shuffle single"), 2, 5);
    assert_eq!(s.rng_state(), untouched);
    let s = start(&random_setup("  let r = roll 3 to 3\n  log = r"), 2, 5);
    let mut rng = Rng::rules(5);
    rng.next_u64();
    assert_eq!(s.rng_state(), rng.state());
    assert_eq!(counter(&s, "log"), 3);
    // Roll then shuffle use one stream in statement order.
    let s = start(
        &random_setup("  let r = roll 1 to 100\n  log = r\n  shuffle deck"),
        2,
        11,
    );
    let mut rng = Rng::rules(11);
    let r = rng.roll(1, 100).expect("roll");
    let mut deck: Vec<u32> = (0..10).collect();
    rng.shuffle(&mut deck);
    assert_eq!(counter(&s, "log"), r);
    assert_eq!(ids(&s, "deck", None), deck);
    assert_eq!(s.rng_state(), rng.state());
    for statement in [
        "  let r = roll 2 to 1",
        "  let r = roll -9_007_199_254_740_991 * 1024 - 1024 to 9_007_199_254_740_991 * 1024 + 1023",
    ] {
        let err = new_game_err(&random_setup(statement), 2, 0);
        assert_eq!(code(&err), "E3009", "{statement}");
    }
    // Almost the full range is fine.
    start(
        &random_setup(
            "  let r = roll -9_007_199_254_740_991 * 1024 - 1023 to 9_007_199_254_740_991 * 1024 + 1023",
        ),
        2,
        0,
    );
}

// US-106 E-1 (section 8.5): `top` of an empty zone is E3005.
#[test]
fn us106_t_top_of_an_empty_zone_is_e3005() {
    let err = new_game_err(&random_setup("  log = top(empty).v"), 2, 0);
    assert_eq!(code(&err), "E3005");
}

// ------------------------------------------------------------------ boards

// US-106 E-1 (sections 6.4, 7.5): `neighbors` of a node lists nodes in
// declaration order, whatever the order of the edges.
#[test]
fn us106_t_graph_neighbors_follow_node_declaration_order() {
    let game = src(
        "",
        "2",
        r#"components {
  counter log: int 0 to 999_999 = 0
}

board {
  graph g {
    node town { a1, b2, c3, d4, e5 }
    edge road {
      r1: c3, d4
      r2: d4, a1
      r3: b2, d4
      r4: d4, c3
      r5: a1, b2
    }
  }
}

setup {
  for t in neighbors(d4) {
    if t == a1 {
      log = log * 10 + 1
    } else if t == b2 {
      log = log * 10 + 2
    } else if t == c3 {
      log = log * 10 + 3
    } else {
      log = log * 10 + 9
    }
  }
  if adjacent(a1, b2) and not adjacent(a1, c3) and not adjacent(e5, a1) {
    log = log * 10 + 7
  }
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      log = 0
    }
  }
}

end {
  condition stop {
    when: log == 1
    outcome: draw
  }
}"#,
    );
    let s = start(&game, 2, 0);
    assert_eq!(
        counter(&s, "log"),
        1237,
        "neighbors once each, in node order"
    );
}

fn grid_game(statements: &str) -> String {
    src(
        "",
        "2",
        &format!(
            r#"components {{
  counter log: int 0 to 99_999_999_999 = 0
}}

board {{
  grid field {{
    cell sq
    width: 3
    height: 3
  }}
}}

setup {{
{statements}
}}

turn {{
  order: seats
  step main {{ choose: noop }}
}}

actions {{
  action noop {{
    effect {{
      log = 0
    }}
  }}
}}

end {{
  condition stop {{
    when: log == 1
    outcome: draw
  }}
}}"#
        ),
    )
}

// US-106 E-1 (sections 6.4, 7.5): `neighbors` of a cell. Section 6.4 says
// "the canonical order of its type, filtered" and section 7.5 says
// "canonical cell order", which is row-major; the list in section 7.5
// (up, right, down, left) is a different order for an inner cell. This
// test follows the normative canonical order of section 6.4.
#[test]
fn us106_t_grid_neighbors_in_canonical_row_major_order() {
    let s = start(
        &grid_game("  for n in neighbors(sq(2, 2)) {\n    log = log * 100 + n.x * 10 + n.y\n  }"),
        2,
        0,
    );
    assert_eq!(counter(&s, "log"), 21_123_223, "(2,1) (1,2) (3,2) (2,3)");
    let s = start(
        &grid_game("  for n in neighbors(sq(3, 3)) {\n    log = log * 100 + n.x * 10 + n.y\n  }"),
        2,
        0,
    );
    assert_eq!(counter(&s, "log"), 3_223, "(3,2) (2,3)");
}

// US-106 E-1 (section 7.5): a cell outside the grid is E3013 at run time.
#[test]
fn us106_t_cell_out_of_bounds_is_e3013() {
    for cell in [
        "sq(4, 1)",
        "sq(0, 1)",
        "sq(1, 0)",
        "sq(1, -9_007_199_254_740_991)",
    ] {
        let err = new_game_err(&grid_game(&format!("  log = {cell}.x")), 2, 0);
        assert_eq!(code(&err), "E3013", "{cell}");
    }
    let s = start(
        &grid_game(
            "  if adjacent(sq(1, 1), sq(1, 2)) and not adjacent(sq(1, 1), sq(2, 2)) {\n    log = 1\n  }",
        ),
        2,
        0,
    );
    assert_eq!(counter(&s, "log"), 1);
}

// --------------------------------------------------------- the War vectors

// US-106 E-1 E-7 (section 11.5): War with the spec's seeds.
#[test]
fn us106_t_war_reproduces_the_spec_vectors() {
    let s = start(war(), 2, 42);
    assert_eq!(ids(&s, "pile", Some(seat(1))).len(), 26);
    assert_eq!(ids(&s, "pile", Some(seat(1)))[0], 48);
    assert_eq!(ids(&s, "pile", Some(seat(2)))[0], 2);
    for (seed, turns, condition, ranks) in [
        (1, 234, "out_of_cards", [2, 1]),
        (0, 2000, "turn_limit", [1, 1]),
        (42, 2000, "turn_limit", [1, 1]),
    ] {
        let mut state = start(war(), 2, seed);
        while !rs_engine::is_terminal(&state) {
            let legal = rs_engine::legal_actions(&state, state.current_player()).expect("legal");
            assert_eq!(legal.len(), 1);
            state = rs_engine::apply(&state, &legal[0]).expect("apply");
        }
        assert_eq!(state.turns(), turns, "seed {seed}");
        let outcome = rs_engine::outcome(&state).expect("over");
        assert_eq!(outcome.condition, condition, "seed {seed}");
        assert_eq!(outcome.ranks, ranks, "seed {seed}");
    }
}
