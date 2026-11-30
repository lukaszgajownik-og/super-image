//! US-106 E-1 D-3: units of execution (spec sections 10.3 – 10.5, 10.8):
//! what belongs to which unit, and how errors of one unit surface. Written
//! by the tester from the spec and the public API only.

mod tester_common;

use rs_engine::{Action, ArgValue, ErrorCode, Operation};
use tester_common::*;

// US-106 D-3 (sections 10.5, 10.8): one legality check of one candidate is
// its own unit, so `require` steps of one candidate do not use up the
// budget of another candidate, nor of `apply`, which may check legality
// "directly with the rules of section 10.3" but runs its own unit.
#[test]
fn us106_t_legality_checks_are_separate_units() {
    let game = src(
        "",
        "2",
        r#"components {
  counter c: int 0 to 2_000_000 = 0
}

turn {
  order: seats
  step main { choose: big }
}

actions {
  action big(k: int 1 to 3) {
    require { sum(1 for i in 1 to 600_000) > k }
    effect {
      c = sum(1 for i in 1 to 600_000)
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
    let state = start(&game, 2, 0);
    let legal = rs_engine::legal_actions(&state, 1).expect("three candidates of 600_001 steps");
    assert_eq!(texts(&legal), ["big(k: 1)", "big(k: 2)", "big(k: 3)"]);
    let after = rs_engine::apply(&state, &legal[2]).expect("the effect has its own budget");
    assert_eq!(counter(&after, "c"), 600_000);
}

// US-106 D-3 (sections 10.3, 10.8): the budget error of a trigger fired by
// a cost during the legality check is an error of `legal_actions`, not an
// illegal candidate.
#[test]
fn us106_t_budget_in_a_cost_trigger_fails_legal_actions() {
    let game = src(
        "",
        "2",
        r#"components {
  token coin { start: purse }
  counter c: int 0 to 2_000_000 = 0
}

zones {
  zone purse { visibility: public }
  zone bank { visibility: public }
}

turn {
  order: seats
  step main { choose: buy }
}

actions {
  action buy {
    cost {
      move 1 from purse to bank
    }
  }
}

triggers {
  trigger busy {
    on: emptied(purse)
    effect {
      for i in 1 to 1_000_000 {
        c = i
      }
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
    let state = start(&game, 2, 0);
    let err = expect_code(rs_engine::legal_actions(&state, 1), ErrorCode::E3006);
    assert_eq!(err.action, Some(Action::new(1, "buy")));
}

// US-106 E-1 (section 10.5): a trigger collected for a statement that
// already fired deeper in the same unit (depth-first, inside the effect of
// an earlier instance) is skipped when its turn in the collected list
// comes.
#[test]
fn us106_t_collected_trigger_that_fired_deeper_is_skipped() {
    let game = src(
        "",
        "2",
        r#"components {
  token stone {
    copies: 2
    start: a
  }
  counter log: int 0 to 999_999_999 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
  zone c { visibility: public }
}

setup {
  move 1 from a to c
  move 1 from a to b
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
  trigger one {
    on: emptied(a)
    effect {
      log = log * 10 + 1
      move 1 from b to a
      move 1 from a to c
      log = log * 10 + 3
    }
  }

  trigger two {
    on: emptied(a)
    effect {
      log = log * 10 + 2
    }
  }
}

end {
  condition stop {
    when: log == 7
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    assert_eq!(
        counter(&state, "log"),
        123,
        "`two` fires once, inside `one`"
    );
}

// US-106 E-1 (sections 7.12, 10.4): a rule error in `final` fails `apply`.
#[test]
fn us106_t_rule_error_in_final_fails_apply() {
    let game = src(
        "",
        "2",
        r#"components {
  counter score per player: int 0 to 5 = 4
  counter done: int 0 to 1 = 0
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
  condition stop {
    when: done == 1
    outcome: by_score
  }
}

scoring {
  final {
    for p in players {
      score(p) += seat(p)
    }
  }
  rank_by: score
}"#,
    );
    let state = start(&game, 2, 0);
    let err = expect_code(
        rs_engine::apply(&state, &Action::new(1, "finish")),
        ErrorCode::E3002,
    );
    assert_eq!(err.operation, Operation::Apply);
    assert!(!rs_engine::is_terminal(&state));
}

// US-106 E-1 (section 10.4): `apply` of an action whose legality check
// raises a rule error returns that error, not E3007.
#[test]
fn us106_t_apply_reports_errors_of_the_legality_check() {
    let game = src(
        "",
        "2",
        r#"components {
  counter z: int 0 to 1 = 0
}

turn {
  order: seats
  step main { choose: go }
}

actions {
  action go(k: int 1 to 2) {
    require { 10 / (k - 2) < 0 }
    effect {
      z = 1
    }
  }
}

end {
  condition stop {
    when: z == 1
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    expect_code(rs_engine::legal_actions(&state, 1), ErrorCode::E3004);
    let k2 = Action::new(1, "go").arg("k", ArgValue::Int(2));
    expect_code(rs_engine::apply(&state, &k2), ErrorCode::E3004);
}

// US-106 E-1 (section 7.10): `actor` in the guard of a trigger that fires
// during setup is E3011 too.
#[test]
fn us106_t_actor_in_a_setup_trigger_guard_is_e3011() {
    let game = src(
        "",
        "2",
        r#"components {
  token stone { start: a }
  counter c: int 0 to 9 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
}

setup {
  move 1 from a to b
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      c = 1
    }
  }
}

triggers {
  trigger t {
    on: emptied(a)
    when: seat(actor) == 1
    effect {
      c = 2
    }
  }
}

end {
  condition stop {
    when: c == 9
    outcome: draw
  }
}"#,
    );
    let err = new_game_err(&game, 2, 0);
    assert_eq!(code(&err), "E3011");
}

// US-106 E-1 (section 12.1): the canonical text form of a cell argument.
// Section 12.1 fixes only the JSON form `{"x": 3, "y": 1}`; the engine
// writes `{x: 3, y: 1}` in text, the brief of US-108 proposes `(3, 1)`.
// This test pins the engine's current form so that a change is made in
// one place together with the spec (US-108).
#[test]
fn us106_t_cell_argument_text_form_is_pinned() {
    let a = Action::new(2, "place").arg("spot", ArgValue::Cell { x: 3, y: 1 });
    assert_eq!(a.to_string(), "place(spot: {x: 3, y: 1})");
    assert_eq!(a.log_line(), "seat 2: place(spot: {x: 3, y: 1})");
    assert_eq!(
        serde_json::to_string(&a).expect("json"),
        r#"{"player":2,"action":"place","args":{"spot":{"x":3,"y":1}}}"#
    );
}

// US-106 E-1 (section 12.1): JSON actions with a repeated argument are
// rejected when read; keys may come in any order; observations and legal
// actions of any seat never panic.
#[test]
fn us106_t_json_and_odd_seats() {
    let bad = r#"{"player":1,"action":"take","args":{"which":"left","which":"left","amount":1}}"#;
    assert!(serde_json::from_str::<Action>(bad).is_err());
    let good = r#"{"args":{"amount":1,"which":"left"},"action":"take","player":1}"#;
    let action: Action = serde_json::from_str(good).expect("keys in any order");
    let state = start(nim(), 2, 0);
    rs_engine::apply(&state, &action).expect("legal");
    for seat in [0, 3, u32::MAX] {
        let obs = rs_engine::observation(&state, seat);
        assert_eq!(obs.player, seat);
        assert_eq!(rs_engine::legal_actions(&state, seat).expect("empty"), []);
    }
}
