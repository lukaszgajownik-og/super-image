//! US-106 E-1 E-7: black-box tests of legal actions (spec section 10.3),
//! costs and malformed actions (sections 10.4, 12.1), written by the tester
//! from the spec and the public API only.

mod tester_common;

use rs_engine::{Action, ArgValue, ErrorCode, Operation, ParamValue};
use tester_common::*;

// US-106 E-1: canonical order over many parameter types (section 6.4):
// `choose` list order (not declaration order), first parameter slowest,
// bool false before true, players by seat, ints ascending (also negative),
// enum values in declaration order, cells row-major.
#[test]
fn us106_t_legal_actions_follow_choose_order_and_parameter_combinations() {
    let game = src(
        "",
        "3",
        r#"components {
  enum color { red, green, blue }
  counter dummy: int 0 to 10 = 0
}

board {
  grid field {
    cell sq
    width: 3
    height: 2
  }
}

turn {
  order: seats
  step main { choose: zeta, alpha, place }
}

actions {
  action alpha(flag: bool, p: player, n: int -1 to 1, c: color) {
    effect {
      dummy = 1
    }
  }

  action place(spot: sq) {
    effect {
      dummy = 2
    }
  }

  action zeta {
    effect {
      dummy = 3
    }
  }
}

end {
  condition never {
    when: dummy == 10
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 3, 0);
    let legal = rs_engine::legal_actions(&state, 1).expect("legal actions");
    let mut expected = vec!["zeta".to_owned()];
    for flag in ["false", "true"] {
        for p in 1..=3 {
            for n in -1..=1 {
                for c in ["red", "green", "blue"] {
                    expected.push(format!("alpha(flag: {flag}, p: {p}, n: {n}, c: {c})"));
                }
            }
        }
    }
    let got = texts(&legal);
    assert_eq!(got[..55], expected[..], "zeta, then 54 alpha candidates");
    let cells: Vec<(i64, i64)> = legal[55..]
        .iter()
        .map(|a| {
            assert_eq!(a.action, "place");
            match a.args.as_slice() {
                [(n, ArgValue::Cell { x, y })] if n == "spot" => (*x, *y),
                other => panic!("unexpected args {other:?}"),
            }
        })
        .collect();
    assert_eq!(
        cells,
        [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2)],
        "cells in row-major order (section 6.4)"
    );
    // Every listed action belongs to the asked seat.
    assert!(legal.iter().all(|a| a.player == 1));
    // Section 12.1: a cell argument is `{"x": .., "y": ..}` in JSON, args
    // keep declaration order.
    let json = serde_json::to_string(&legal[1]).expect("json");
    assert_eq!(
        json,
        r#"{"player":1,"action":"alpha","args":{"flag":false,"p":1,"n":-1,"c":"red"}}"#
    );
    let json = serde_json::to_string(&legal[55]).expect("json");
    assert_eq!(
        json,
        r#"{"player":1,"action":"place","args":{"spot":{"x":1,"y":1}}}"#
    );
    // Every one of them applies.
    for a in &legal {
        rs_engine::apply(&state, a).unwrap_or_else(|e| panic!("{a}: {e}"));
    }
}

// US-106 E-1: an action that is not in the current step's `choose` list is
// well-formed but not legal (E3007), even when its require would hold.
#[test]
fn us106_t_action_outside_the_current_step_is_not_legal() {
    let game = src(
        "",
        "2",
        r#"components {
  counter c: int 0 to 10 = 0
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
  condition stop {
    when: c == 10
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    assert_eq!(legal_texts(&state), ["a"]);
    expect_code(
        rs_engine::apply(&state, &Action::new(1, "b")),
        ErrorCode::E3007,
    );
    let after = play(&state, "a");
    assert_eq!(after.step_name(), "two");
    assert_eq!(after.current_player(), 1);
    expect_code(
        rs_engine::apply(&after, &Action::new(1, "a")),
        ErrorCode::E3007,
    );
}

const COSTS: &str = r#"components {
  token coin {
    copies: 3
    start: purse
  }
  counter gold: int 0 to 5 = 2
  counter seen: int 0 to 5 = 0
}

zones {
  zone purse { visibility: public }
  zone bank { visibility: public }
}

turn {
  order: seats
  step main { choose: pay, spend, earn, check }
}

actions {
  action pay(n: int 0 to 4) {
    cost {
      move n from purse to bank
    }
  }

  action spend(n: int 0 to 3) {
    cost {
      gold -= n
    }
  }

  action earn(n: int 0 to 4) {
    cost {
      gold += n
    }
  }

  action check {
    cost {
      gold -= 1
    }
    effect {
      seen = gold
    }
  }
}

end {
  condition stop {
    when: seen == 5
    outcome: draw
  }
}"#;

// US-106 E-1: a cost that runs out of components (E3001) or pushes a
// counter out of its range (E3002) makes the candidate illegal (section
// 10.3); the cost runs before the effect (section 7.9).
#[test]
fn us106_t_unpayable_costs_make_candidates_illegal() {
    let state = start(&src("", "2", COSTS), 2, 0);
    assert_eq!(
        legal_texts(&state),
        [
            "pay(n: 0)",
            "pay(n: 1)",
            "pay(n: 2)",
            "pay(n: 3)",
            "spend(n: 0)",
            "spend(n: 1)",
            "spend(n: 2)",
            "earn(n: 0)",
            "earn(n: 1)",
            "earn(n: 2)",
            "earn(n: 3)",
            "check",
        ]
    );
    // Checking legality does not change the state.
    assert_eq!(
        state.snapshot(),
        start(&src("", "2", COSTS), 2, 0).snapshot()
    );
    // A well-formed action whose cost cannot be paid is E3007, and the input
    // state is unchanged.
    let before = state.snapshot();
    let err = expect_code(
        rs_engine::apply(&state, &Action::new(1, "pay").arg("n", ArgValue::Int(4))),
        ErrorCode::E3007,
    );
    assert_eq!(err.operation, Operation::Apply);
    assert_eq!(state.snapshot(), before);
    // The cost is paid before the effect reads the counter.
    let after = play(&state, "check");
    assert_eq!(counter(&after, "gold"), 1);
    assert_eq!(counter(&after, "seen"), 1);
    let after = play(&after, "pay(n: 3)");
    assert_eq!(ids(&after, "bank", None).len(), 3);
    assert_eq!(
        legal_texts(&after),
        [
            "pay(n: 0)",
            "spend(n: 0)",
            "spend(n: 1)",
            "earn(n: 0)",
            "earn(n: 1)",
            "earn(n: 2)",
            "earn(n: 3)",
            "earn(n: 4)",
            "check",
        ]
    );
}

fn cost_game(cost: &str) -> String {
    src(
        "",
        "2",
        &format!(
            r#"components {{
  token coin {{
    copies: 2
    start: purse
  }}
  counter gold: int 0 to 5 = 2
  counter zero: int 0 to 0 = 0
}}

zones {{
  zone purse {{ visibility: public }}
  zone bank {{ visibility: public }}
}}

turn {{
  order: seats
  step main {{ choose: fine, risky }}
}}

actions {{
  action fine {{
    effect {{
      gold = 1
    }}
  }}

  action risky(n: int -1 to 1) {{
    cost {{
      {cost}
    }}
  }}
}}

end {{
  condition stop {{
    when: gold == 5
    outcome: draw
  }}
}}"#
        ),
    )
}

// US-106 E-1: only E3001 and E3002 of the cost block itself make a
// candidate illegal; every other rule error in a cost is the result of
// `legal_actions`, and names the candidate (sections 10.3, 10.9).
#[test]
fn us106_t_other_rule_errors_in_a_cost_fail_legal_actions() {
    for (cost, code) in [
        ("gold = 10 / zero", ErrorCode::E3004),
        ("gold = 10 mod zero", ErrorCode::E3004),
        (
            "gold = 9_007_199_254_740_991 * 9_007_199_254_740_991",
            ErrorCode::E3003,
        ),
        // A negative amount is not "not enough components".
        ("move n from purse to bank", ErrorCode::E3010),
    ] {
        let state = start(&cost_game(cost), 2, 0);
        let err = expect_code(rs_engine::legal_actions(&state, 1), code);
        assert_eq!(
            err.operation,
            Operation::LegalActions { player: 1 },
            "{cost}"
        );
        let candidate = err.action.clone().expect("the error names the candidate");
        assert_eq!(candidate.action, "risky", "{cost}");
        if code == ErrorCode::E3010 {
            assert_eq!(candidate.to_string(), "risky(n: -1)");
        }
        assert!(err.span.is_some(), "{cost}: error has a DSL location");
    }
}

// US-106 E-1: E3001 raised inside a trigger that the cost fires is not "the
// cost cannot be paid": it is a rule error of `legal_actions` (section 10.3,
// "raised by a statement of the cost block itself").
#[test]
fn us106_t_e3001_inside_a_trigger_fired_by_a_cost_is_an_error() {
    let game = src(
        "",
        "2",
        r#"components {
  token coin { start: purse }
  counter c: int 0 to 1 = 0
}

zones {
  zone purse { visibility: public }
  zone bank { visibility: public }
  zone vault { visibility: public }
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
  trigger refill {
    on: emptied(purse)
    effect {
      move 5 from vault to purse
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
    expect_code(rs_engine::legal_actions(&state, 1), ErrorCode::E3001);
    // The same with E3002 inside the trigger.
    let game = game
        .replace("move 5 from vault to purse", "c += 2")
        .replace("zone vault { visibility: public }\n", "");
    let state = start(&game, 2, 0);
    expect_code(rs_engine::legal_actions(&state, 1), ErrorCode::E3002);
}

// US-106 E-1: the cost check runs on a copy: a trigger that shuffles and
// rolls during the check changes neither the zones nor the rules generator
// of the state (section 10.3).
#[test]
fn us106_t_cost_check_with_random_trigger_leaves_state_unchanged() {
    let game = src(
        "",
        "2",
        r#"components {
  token coin { start: purse }
  card c(v: int 1 to 8) { start: deck }
  counter rolled: int 0 to 6 = 0
}

zones {
  zone purse { visibility: public }
  zone bank { visibility: public }
  zone deck {
    visibility: hidden
    ordered: true
  }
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
  trigger stir {
    on: emptied(purse)
    effect {
      shuffle deck
      let r = roll 1 to 6
      rolled = r
    }
  }
}

end {
  condition stop {
    when: rolled > 0
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 9);
    let before = state.snapshot();
    let rng = state.rng_state();
    assert_eq!(
        texts(&rs_engine::legal_actions(&state, 1).expect("legal")),
        ["buy"]
    );
    assert_eq!(
        texts(&rs_engine::legal_actions(&state, 1).expect("legal")),
        ["buy"]
    );
    assert_eq!(state.snapshot(), before);
    assert_eq!(state.rng_state(), rng);
    let after = play(&state, "buy");
    assert_ne!(after.rng_state(), rng, "apply draws from the generator");
    assert!(rs_engine::is_terminal(&after));
}

// US-106 E-1 (sections 10.4, 12.1): malformed actions are E3012, and a
// well-formed action of the wrong or an unknown seat is E3007; arguments are matched by
// name, so another order is the same action.
#[test]
fn us106_t_malformed_actions_are_e3012() {
    let state = start(nim(), 2, 0);
    let take = |which: ArgValue, amount: ArgValue| {
        Action::new(1, "take")
            .arg("which", which)
            .arg("amount", amount)
    };
    let malformed = [
        Action::new(1, "nope"),
        Action::new(1, ""),
        Action::new(1, "take"),
        Action::new(1, "take").arg("which", name("left")),
        Action::new(1, "take").arg("amount", ArgValue::Int(1)),
        take(name("left"), ArgValue::Int(1)).arg("extra", ArgValue::Int(1)),
        take(name("left"), ArgValue::Int(1)).arg("amount", ArgValue::Int(1)),
        take(name("left"), ArgValue::Bool(true)),
        take(name("left"), ArgValue::Name("one".into())),
        take(name("left"), ArgValue::Cell { x: 1, y: 1 }),
        take(ArgValue::Int(0), ArgValue::Int(1)),
        take(name("nowhere"), ArgValue::Int(1)),
        take(name("supply"), ArgValue::Int(1)),
        take(name("left"), ArgValue::Int(0)),
        take(name("left"), ArgValue::Int(4)),
        take(name("left"), ArgValue::Int(i64::MAX)),
        take(name("left"), ArgValue::Int(i64::MIN)),
    ];
    let before = state.snapshot();
    for a in &malformed {
        let err = expect_code(rs_engine::apply(&state, a), ErrorCode::E3012);
        assert_eq!(err.action.as_ref(), Some(a), "the error carries the action");
    }
    // Unknown seats: a well-formed action of a seat outside the game is
    // illegal, E3007 (sections 10.4 and 12.1, ruling of the US-106 fix round;
    // this test expected E3012 before it).
    for seat in [0, 3, u32::MAX] {
        let mut a = take(name("left"), ArgValue::Int(1));
        a.player = seat;
        expect_code(rs_engine::apply(&state, &a), ErrorCode::E3007);
    }
    assert_eq!(state.snapshot(), before);
    // Seat 2 is not the current player: well-formed but illegal.
    let mut a = take(name("left"), ArgValue::Int(1));
    a.player = 2;
    expect_code(rs_engine::apply(&state, &a), ErrorCode::E3007);
    // Arguments in another order.
    let reordered = Action::new(1, "take")
        .arg("amount", ArgValue::Int(2))
        .arg("which", name("left"));
    let after = rs_engine::apply(&state, &reordered).expect("reordered args apply");
    assert_eq!(ids(&after, "heap", Some(name("left"))).len(), 1);
    // Taking 3 from a heap of 1 is well-formed but illegal.
    let b = Action::new(2, "take")
        .arg("which", name("left"))
        .arg("amount", ArgValue::Int(3));
    expect_code(rs_engine::apply(&after, &b), ErrorCode::E3007);
    // The `int` range of a parameter follows the param override
    // (section 12.1: `amount: 7` with `max_take = 3` is malformed).
    let state = start_with(nim(), 2, 0, &[("max_take", ParamValue::Int(5))]).expect("override");
    let five = take(name("right"), ArgValue::Int(5));
    rs_engine::apply(&state, &five).expect("amount 5 is legal with max_take 5");
    let six = take(name("right"), ArgValue::Int(6));
    expect_code(rs_engine::apply(&state, &six), ErrorCode::E3012);
}

// US-106 E-1: a player argument must be a seat of this game; a cell must
// lie in its grid (section 12.1).
#[test]
fn us106_t_player_and_cell_arguments_are_checked() {
    let game = src(
        "",
        "2",
        r#"components {
  counter c: int 0 to 100 = 0
}

board {
  grid field {
    cell sq
    width: 2
    height: 3
  }
}

turn {
  order: seats
  step main { choose: give, put }
}

actions {
  action give(whom: player) {
    effect {
      c = seat(whom)
    }
  }

  action put(spot: sq) {
    effect {
      c = spot.x * 10 + spot.y
    }
  }
}

end {
  condition stop {
    when: c == 99
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    for bad in [
        ArgValue::Int(0),
        ArgValue::Int(3),
        ArgValue::Int(-1),
        ArgValue::Bool(true),
        name("one"),
    ] {
        expect_code(
            rs_engine::apply(&state, &Action::new(1, "give").arg("whom", bad)),
            ErrorCode::E3012,
        );
    }
    for bad in [
        ArgValue::Cell { x: 0, y: 1 },
        ArgValue::Cell { x: 3, y: 1 },
        ArgValue::Cell { x: 1, y: 4 },
        ArgValue::Cell { x: -1, y: -1 },
        ArgValue::Int(1),
    ] {
        expect_code(
            rs_engine::apply(&state, &Action::new(1, "put").arg("spot", bad)),
            ErrorCode::E3012,
        );
    }
    let after = rs_engine::apply(
        &state,
        &Action::new(1, "put").arg("spot", ArgValue::Cell { x: 2, y: 3 }),
    )
    .expect("cell in the grid");
    assert_eq!(counter(&after, "c"), 23);
    let after = rs_engine::apply(
        &after,
        &Action::new(2, "give").arg("whom", ArgValue::Int(1)),
    )
    .expect("player 1");
    assert_eq!(counter(&after, "c"), 1);
}

// US-106 E-1: `require` conditions short-circuit (section 7.9, 8.1): a
// later condition that would fail on an empty zone is not evaluated after
// a false one.
#[test]
fn us106_t_require_stops_at_the_first_false_condition() {
    let game = src(
        "",
        "2",
        r#"components {
  card c(v: int 1 to 3) { start: deck }
  counter n: int 0 to 10 = 0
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
  step main { choose: peek, draw }
}

actions {
  action peek {
    require {
      count(pile) > 0
      top(pile).v > 0
    }
    effect {
      n += 1
    }
  }

  action draw {
    require { (count(pile) > 0 and top(pile).v > 1) or count(deck) > 0 }
    effect {
      move 1 from deck to pile
    }
  }
}

end {
  condition stop {
    when: n == 10
    outcome: draw
  }
}"#,
    );
    let state = start(&game, 2, 0);
    assert_eq!(legal_texts(&state), ["draw"]);
    let state = play(&state, "draw");
    assert_eq!(legal_texts(&state), ["peek", "draw"]);
}
