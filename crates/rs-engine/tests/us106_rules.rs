//! US-106 E-1 E-8 D-3: the semantics of the v0 constructs on small games
//! written for the test: costs, triggers, `move` and `deal`, the turn,
//! `by_score`, boards, the step budget, rule errors with their context
//! (section 10.9, 15.3), the checks of `Rules::compile` and `new_game`, and
//! the observer.

mod common;

use common::{find, legal, legal_text, none, overrides, rules_from, start};
use rs_engine::rng::Rng;
use rs_engine::{Action, ArgValue, ErrorCode, EventLog, Operation, ParamValue, RuleError, State};

/// A game file: the `game` section, then `body`.
fn g(body: &str) -> String {
    format!("dsl 0\n\ngame test_game {{\n  title: \"T\"\n}}\n\n{body}")
}

fn compile_error(source: &str) -> RuleError {
    let program = rs_dsl::parse(source).unwrap_or_else(|d| panic!("parse error: {d:?}\n{source}"));
    rs_engine::Rules::compile(&program).expect_err("compiles")
}

fn apply_err(state: &State, text: &str) -> RuleError {
    rs_engine::apply(state, &find(state, text)).expect_err("applies")
}

const SHOP: &str = r#"
players {
  count: 2
}

components {
  token coin {
    copies: 3
    start: purse
  }
  counter gold per player: int 0 to 5 = 1
}

zones {
  zone purse { visibility: public }
  zone spent { visibility: public }
}

turn {
  order: seats
  step main { choose: buy, spend, pass }
}

actions {
  action buy(n: int 1 to 4) {
    cost {
      move n from purse to spent
    }
  }

  action spend(n: int 1 to 2) {
    cost {
      gold(actor) -= n
    }
  }

  action pass {
    effect {
      gold(actor) += 0
    }
  }
}

end {
  condition never {
    when: turns > 100
    outcome: draw
  }
}
"#;

// US-106 E-1 (sections 7.9, 10.3): a cost that runs out of components
// (E3001) or pushes a counter out of its range (E3002) makes the candidate
// illegal; the cost is paid when the action is applied.
#[test]
fn unpayable_costs_make_actions_illegal() {
    let rules = rules_from(&g(SHOP));
    let s = start(&rules, 2, 0);
    assert_eq!(
        legal_text(&s),
        ["buy(n: 1)", "buy(n: 2)", "buy(n: 3)", "spend(n: 1)", "pass"]
    );
    let s = rs_engine::apply(&s, &find(&s, "buy(n: 3)")).unwrap();
    assert_eq!(s.zone_ids("spent", None).unwrap(), [0, 1, 2]);
    assert_eq!(legal_text(&s), ["spend(n: 1)", "pass"]);
    let s = rs_engine::apply(&s, &find(&s, "spend(n: 1)")).unwrap();
    assert_eq!(s.counter("gold", Some(&ArgValue::Int(2))), Some(0));
    assert_eq!(s.counter("gold", Some(&ArgValue::Int(1))), Some(1));
    // A well-formed but unpayable action is E3007, not a rule error of the
    // cost.
    let e = rs_engine::apply(&s, &Action::new(1, "buy").arg("n", ArgValue::Int(1))).unwrap_err();
    assert_eq!(e.code, ErrorCode::E3007);
}

// US-106 E-8 (section 10.3): E3001 raised inside a trigger that a cost
// fires is not "unpayable": `legal_actions` returns it, naming the
// candidate, the operation, the state and the place in the DSL.
#[test]
fn errors_inside_triggers_of_a_cost_are_returned() {
    let source = g(&SHOP.replace(
        "end {",
        "triggers {\n  trigger broke {\n    on: emptied(purse)\n    effect {\n      move 5 from spent to purse\n    }\n  }\n}\n\nend {",
    ));
    let rules = rules_from(&source);
    let s = start(&rules, 2, 0);
    let e = rs_engine::legal_actions(&s, 1).unwrap_err();
    assert_eq!(e.code, ErrorCode::E3001);
    assert_eq!(e.operation, Operation::LegalActions { player: 1 });
    assert_eq!(
        e.action.as_ref().map(ToString::to_string).as_deref(),
        Some("buy(n: 3)")
    );
    assert_eq!(e.state.as_ref(), Some(&s));
    let line = source
        .lines()
        .position(|l| l.contains("move 5 from spent"))
        .unwrap()
        + 1;
    assert_eq!(e.span.map(|s| s.line), Some(line as u32));
}

const ERRORS: &str = r#"
params {
  param zero: int 0 to 1 = 0
}

players {
  count: 2
}

components {
  token chip { start: pool }
  counter c: int 0 to 10 = 0
  counter big: int 0 to 9_007_199_254_740_991 = 9_007_199_254_740_991
}

board {
  grid field {
    cell square
    width: 2
    height: 2
  }
}

zones {
  zone pool { visibility: public }
  zone deck {
    visibility: public
    ordered: true
  }
}

turn {
  order: seats
  step main { choose: overflow, divide, modulo, top_empty, too_many, bad_roll, negative, out_of_range, off_grid, budget, just_in_budget }
}

actions {
  action overflow {
    effect {
      let x = big * big
    }
  }

  action divide {
    effect {
      let x = 1 / zero
    }
  }

  action modulo {
    effect {
      let x = 1 mod zero
    }
  }

  action top_empty {
    effect {
      let x = top(deck)
    }
  }

  action too_many {
    effect {
      move 2 from pool to deck
    }
  }

  action bad_roll {
    effect {
      let x = roll 2 to 1
    }
  }

  action negative {
    effect {
      move -1 from pool to deck
    }
  }

  action out_of_range {
    effect {
      c = 11
    }
  }

  action off_grid {
    effect {
      let s = square(3, 1)
    }
  }

  action budget {
    effect {
      for i in 1 to 500_001 {
        c = 1
      }
    }
  }

  action just_in_budget {
    effect {
      for i in 1 to 500_000 {
        c = 1
      }
    }
  }
}

end {
  condition never {
    when: turns > 100
    outcome: draw
  }
}
"#;

fn line_of(source: &str, needle: &str) -> u32 {
    source.lines().position(|l| l.contains(needle)).unwrap() as u32 + 1
}

// US-106 E-8 D-3 D-4 (sections 8.2, 9, 10.8, 10.9, 15.3): rule errors are
// values with their code, the place of the failing statement or
// expression, the operation, the action and the state before it.
#[test]
fn rule_errors_carry_code_place_action_and_state() {
    let source = g(ERRORS);
    let rules = rules_from(&source);
    let s = start(&rules, 2, 0);
    for (action, code, needle) in [
        ("overflow", ErrorCode::E3003, "big * big"),
        ("divide", ErrorCode::E3004, "1 / zero"),
        ("modulo", ErrorCode::E3004, "1 mod zero"),
        ("top_empty", ErrorCode::E3005, "top(deck)"),
        ("too_many", ErrorCode::E3001, "move 2 from pool"),
        ("bad_roll", ErrorCode::E3009, "roll 2 to 1"),
        ("negative", ErrorCode::E3010, "move -1"),
        ("out_of_range", ErrorCode::E3002, "c = 11"),
        ("off_grid", ErrorCode::E3013, "square(3, 1)"),
        ("budget", ErrorCode::E3006, "for i in 1 to 500_001"),
    ] {
        let e = apply_err(&s, action);
        assert_eq!(e.code, code, "{action}: {e}");
        assert_eq!(
            e.span.map(|s| s.line),
            Some(line_of(&source, needle)),
            "{action}: {e}"
        );
        assert_eq!(e.operation, Operation::Apply);
        assert_eq!(e.action.as_ref().map(|a| a.action.as_str()), Some(action));
        assert_eq!(e.state.as_ref(), Some(&s), "{action}: the state before");
        assert!(e.code.is_rule_error());
        assert!(e.to_string().starts_with(code.as_str()), "{e}");
    }
    // 500_000 iterations of one assignment take exactly the budget of
    // 1_000_000 steps (section 10.8); one more iteration exceeds it.
    let ok = rs_engine::apply(&s, &find(&s, "just_in_budget")).unwrap();
    assert_eq!(ok.counter("c", None), Some(1));
}

// US-106 E-8 (sections 7.10, 10.9): `actor` evaluated in a trigger that
// fires during setup is E3011, and `new_game` returns it. A trigger that
// mentions `actor` only in a branch that does not run is fine.
#[test]
fn actor_in_a_setup_trigger_is_e3011() {
    let body = |effect: &str| {
        g(&format!(
            "players {{\n  count: 2\n}}\n\ncomponents {{\n  token chip {{ start: pool }}\n  counter c per player: int 0 to 5 = 0\n}}\n\n\
             zones {{\n  zone pool {{ visibility: public }}\n  zone bin {{ visibility: public }}\n}}\n\n\
             setup {{\n  move 1 from pool to bin\n}}\n\n\
             turn {{\n  order: seats\n  step main {{ choose: wait }}\n}}\n\n\
             actions {{\n  action wait {{\n    effect {{\n      move all from bin to bin\n    }}\n  }}\n}}\n\n\
             triggers {{\n  trigger t {{\n    on: emptied(pool)\n    effect {{\n{effect}\n    }}\n  }}\n}}\n\n\
             end {{\n  condition never {{\n    when: turns > 9\n    outcome: draw\n  }}\n}}\n"
        ))
    };
    let rules = rules_from(&body("      c(actor) += 1"));
    let e = rs_engine::new_game(&rules, 2, 3, &none()).unwrap_err();
    assert_eq!(e.code, ErrorCode::E3011);
    assert_eq!(
        e.operation,
        Operation::NewGame {
            player_count: 2,
            seed: 3
        }
    );
    let rules = rules_from(&body(
        "      if turns > 0 {\n        c(actor) += 1\n      }",
    ));
    assert!(rs_engine::new_game(&rules, 2, 3, &none()).is_ok());
}

const TRIGGERS: &str = r#"
players {
  count: 1
}

components {
  token chip {
    copies: 2
    start: a
  }
  counter log: int 0 to 999_999 = 0
  counter armed: int 0 to 1 = 0
}

zones {
  zone a { visibility: public }
  zone b { visibility: public }
  zone c { visibility: public }
}

turn {
  order: seats
  step main { choose: drain, arm }
}

actions {
  action drain {
    effect {
      move 1 from a to b
      move 1 from a to b
      move all from a to b
    }
  }

  action arm {
    effect {
      move 1 from a to c
      move 1 from c to b
      armed = 1
      move 1 from b to c
      move 1 from c to b
    }
  }
}

triggers {
  trigger refill {
    on: emptied(a)
    effect {
      log = log * 10 + 1
      move all from b to a
      log = log * 10 + 3
    }
  }

  trigger noted {
    on: emptied(b)
    effect {
      log = log * 10 + 2
    }
  }

  trigger guarded {
    on: emptied(c)
    when: armed == 1
    effect {
      log = log * 10 + 9
    }
  }
}

end {
  condition never {
    when: turns > 100
    outcome: draw
  }
}
"#;

// US-106 E-1 (section 10.5): a trigger fires right after the primitive
// statement that emptied its zone, depth-first, at most once per unit of
// execution; a trigger whose guard is false is not marked and may fire
// later in the same unit; every `apply` is a new unit.
#[test]
fn triggers_fire_depth_first_once_per_unit() {
    let rules = rules_from(&g(TRIGGERS));
    let s = start(&rules, 1, 0);
    let s = rs_engine::apply(&s, &find(&s, "drain")).unwrap();
    // The second move empties `a`: `refill` logs 1, its `move all` empties
    // `b` and `noted` logs 2 inside it, then `refill` logs 3. The third
    // move empties `a` again, but `refill` already fired in this unit.
    assert_eq!(s.counter("log", None), Some(123));
    assert_eq!(s.zone_ids("a", None).unwrap(), Vec::<u32>::new());
    assert_eq!(s.zone_ids("b", None).unwrap(), [0, 1]);
    // A new unit: the guard of `guarded` is false the first time `c` is
    // emptied, true the second time.
    let s = rs_engine::apply(&s, &find(&s, "arm")).unwrap_err();
    assert_eq!(
        s.code,
        ErrorCode::E3001,
        "`a` is empty: arm cannot move from it"
    );
    let rules = rules_from(&g(&TRIGGERS.replace("copies: 2", "copies: 3")));
    let s = start(&rules, 1, 0);
    let s = rs_engine::apply(&s, &find(&s, "arm")).unwrap();
    // `c` empties twice: the first time the guard is false and nothing is
    // marked; `b` empties in between (`noted`, 2); the second time
    // `guarded` fires (9).
    assert_eq!(s.counter("log", None), Some(29));
}

/// A game with 7 numbered cards and three players, and `setup` as given.
fn cards(setup: &str, hand_ordered: bool) -> String {
    let ordered = if hand_ordered {
        "\n    ordered: true"
    } else {
        ""
    };
    g(&format!(
        "players {{\n  count: 1 to 3\n}}\n\ncomponents {{\n  card number(n: int 1 to 7) {{ start: deck }}\n}}\n\n\
         zones {{\n  zone deck {{\n    visibility: hidden\n    ordered: true\n  }}\n  zone discard {{\n    visibility: public\n    ordered: true\n  }}\n  \
         zone hand per player {{\n    visibility: owner{ordered}\n  }}\n  zone heap {{ visibility: public }}\n}}\n\n\
         setup {{\n{setup}\n}}\n\n\
         turn {{\n  order: seats\n  step main {{ choose: wait }}\n}}\n\n\
         actions {{\n  action wait {{\n    effect {{\n      move all from heap to heap\n    }}\n  }}\n}}\n\n\
         end {{\n  condition never {{\n    when: turns > 9\n    outcome: draw\n  }}\n}}\n"
    ))
}

fn hand(s: &State, p: i64) -> Vec<u32> {
    s.zone_ids("hand", Some(&ArgValue::Int(p))).unwrap()
}

// US-106 E-5 (sections 10.7, 12.2): an `owner` zone shows its faces only to
// its owner, every zone shows its count, a `hidden` zone shows no faces;
// an unordered zone lists faces in face order.
#[test]
fn observations_follow_visibility() {
    let s = start(
        &rules_from(&cards("  shuffle deck\n  deal 2 from deck to hand", false)),
        2,
        4,
    );
    let view = |seat: u32, zone: &str, key: Option<ArgValue>| {
        rs_engine::observation(&s, seat)
            .zones
            .into_iter()
            .find(|z| z.zone == zone && z.key == key)
            .unwrap()
    };
    let own = view(1, "hand", Some(ArgValue::Int(1)));
    let other = view(1, "hand", Some(ArgValue::Int(2)));
    assert_eq!((own.count, other.count), (2, 2));
    assert_eq!(other.components, None);
    let faces: Vec<i64> = own
        .components
        .unwrap()
        .iter()
        .map(|f| match f.fields.as_slice() {
            [(name, ArgValue::Int(n))] if name == "n" => *n,
            other => panic!("{other:?}"),
        })
        .collect();
    let mut want: Vec<i64> = hand(&s, 1).iter().map(|id| i64::from(*id) + 1).collect();
    want.sort_unstable();
    assert_eq!(faces, want, "ids ascending: face order");
    assert!(view(2, "hand", Some(ArgValue::Int(2))).components.is_some());
    assert_eq!(view(1, "deck", None).components, None);
    assert_eq!(view(1, "deck", None).count, 3);
    assert_eq!(
        view(9, "hand", Some(ArgValue::Int(1))).components,
        None,
        "an unknown seat owns nothing"
    );
}

// US-106 E-1 (section 9.2): `deal N` gives N rounds, seats 1 to n, one
// component at a time; it fails with E3001 before moving anything when N × n
// is more than the source holds. `deal all` deals every component, the
// first seats getting one more.
#[test]
fn deal_follows_section_9_2() {
    let s = start(
        &rules_from(&cards("  deal 2 from deck to hand", true)),
        3,
        0,
    );
    assert_eq!(
        (hand(&s, 1), hand(&s, 2), hand(&s, 3)),
        (vec![3, 0], vec![4, 1], vec![5, 2])
    );
    assert_eq!(s.zone_ids("deck", None).unwrap(), [6]);
    let e = rs_engine::new_game(
        &rules_from(&cards("  deal 3 from deck to hand", true)),
        3,
        0,
        &none(),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::E3001);
    let s = start(
        &rules_from(&cards("  deal all from deck to hand", false)),
        3,
        0,
    );
    assert_eq!(
        (hand(&s, 1), hand(&s, 2), hand(&s, 3)),
        (vec![0, 3, 6], vec![1, 4], vec![2, 5])
    );
    let s = start(
        &rules_from(&cards("  deal all from deck to hand", false)),
        1,
        0,
    );
    assert_eq!(hand(&s, 1), [0, 1, 2, 3, 4, 5, 6]);
    let e = rs_engine::new_game(
        &rules_from(&cards("  deal -1 from deck to hand", false)),
        2,
        0,
        &none(),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::E3010);
}

// US-106 E-1 (sections 7.6, 9.1): one component at a time from the top or
// the lowest id; onto the top, to the bottom, or into id order.
#[test]
fn move_follows_section_9_1() {
    let s = start(
        &rules_from(&cards("  move 3 from deck to discard", true)),
        1,
        0,
    );
    assert_eq!(
        s.zone_ids("discard", None).unwrap(),
        [2, 1, 0],
        "reversed, as dealt one by one"
    );
    let s = start(
        &rules_from(&cards("  move 3 from deck to bottom of discard", true)),
        1,
        0,
    );
    assert_eq!(s.zone_ids("discard", None).unwrap(), [0, 1, 2]);
    let s = start(
        &rules_from(&cards("  move 1 from deck to bottom of deck", true)),
        1,
        0,
    );
    assert_eq!(s.zone_ids("deck", None).unwrap(), [1, 2, 3, 4, 5, 6, 0]);
    let s = start(
        &rules_from(&cards(
            "  shuffle deck\n  move 4 from deck to heap\n  move all from heap to bottom of discard",
            true,
        )),
        1,
        5,
    );
    let mut deck: Vec<u32> = (0..7).collect();
    Rng::rules(5).shuffle(&mut deck);
    let mut taken = deck[..4].to_vec();
    taken.sort_unstable();
    assert_eq!(
        s.zone_ids("discard", None).unwrap(),
        taken,
        "an unordered zone keeps ids ascending"
    );
    assert_eq!(s.zone_ids("deck", None).unwrap(), deck[4..]);
}

const TURNS: &str = r#"
players {
  count: 3
}

components {
  counter moves per player: int 0 to 99 = 0
}

turn {
  order: seats
  step first { choose: one }
  step second { choose: two }
}

actions {
  action one {
    effect {
      moves(actor) += 1
    }
  }

  action two {
    effect {
      moves(actor) += 10
    }
  }
}

end {
  condition two_turns {
    when: turns == 2
    outcome: win(actor)
  }
}
"#;

// US-106 E-1 (sections 7.8, 10.4, 10.10): a turn takes the steps in order;
// after the last one `turns` grows and the next seat starts at the first
// step; end conditions see `turns` after the advance and `actor` as the
// player of the last action.
#[test]
fn turns_take_the_steps_in_order() {
    let s = start(&rules_from(&g(TURNS)), 3, 0);
    let mut seen = Vec::new();
    let mut s = s;
    while !rs_engine::is_terminal(&s) {
        seen.push(format!(
            "{}:{}:{}",
            s.current_player(),
            s.step_name(),
            s.turns()
        ));
        let a = legal(&s).remove(0);
        s = rs_engine::apply(&s, &a).unwrap();
    }
    assert_eq!(seen, ["1:first:0", "1:second:0", "2:first:1", "2:second:1"]);
    assert_eq!(
        (s.current_player(), s.step_name(), s.turns()),
        (3, "first", 2)
    );
    assert_eq!(rs_engine::outcome(&s).unwrap().ranks, [2, 1, 2]);
    assert_eq!(s.counter("moves", Some(&ArgValue::Int(1))), Some(11));
    assert_eq!(
        rs_engine::legal_actions(&s, 3).unwrap(),
        Vec::<Action>::new()
    );
}

fn scored(tiebreak: &str) -> String {
    g(&format!(
        "players {{\n  count: 4\n}}\n\ncomponents {{\n  counter score per player: int 0 to 99 = 0\n  counter tie per player: int 0 to 9 = 0\n}}\n\n\
         setup {{\n  for p in players {{\n    if seat(p) == 1 {{\n      score(p) = 9\n    }} else if seat(p) == 4 {{\n      score(p) = 1\n    }} else {{\n      score(p) = 5\n    }}\n  }}\n{tiebreak}\n}}\n\n\
         turn {{\n  order: seats\n  step main {{ choose: stop }}\n}}\n\n\
         actions {{\n  action stop {{\n    effect {{\n      score(actor) += 0\n    }}\n  }}\n}}\n\n\
         end {{\n  condition over {{\n    when: true\n    outcome: by_score\n  }}\n}}\n\n\
         scoring {{\n  final {{\n    for p in players {{\n      score(p) += 1\n    }}\n  }}\n  rank_by: score, tie\n}}\n"
    ))
}

// US-106 E-1 (sections 7.12, 10.6): `by_score` runs `final`, then ranks by
// the `rank_by` counters lexicographically, competition ranking.
#[test]
fn by_score_uses_competition_ranking() {
    let s = start(&rules_from(&scored("")), 4, 0);
    let s = rs_engine::apply(&s, &find(&s, "stop")).unwrap();
    let o = rs_engine::outcome(&s).unwrap();
    assert_eq!(
        (o.condition.as_str(), o.key.clone(), o.ranks.clone()),
        ("over", None, vec![1, 2, 2, 4])
    );
    assert_eq!(
        s.counter("score", Some(&ArgValue::Int(1))),
        Some(10),
        "`final` ran"
    );
    let s = start(
        &rules_from(&scored(
            "  for p in players {\n    if seat(p) == 3 {\n      tie(p) = 1\n    }\n  }",
        )),
        4,
        0,
    );
    let s = rs_engine::apply(&s, &find(&s, "stop")).unwrap();
    assert_eq!(rs_engine::outcome(&s).unwrap().ranks, [1, 3, 2, 4]);
}

const BOARD: &str = r#"
players {
  count: 1
}

components {
  token mark {
    copies: 6
    start: supply
  }
  counter seen per square: int 0 to 99 = 0
  counter hits: int 0 to 999 = 0
  counter order per town: int 0 to 999 = 0
  counter used per road: int 0 to 9 = 0
}

board {
  graph map {
    node town { ash, birch, cedar, dell }
    edge road {
      ash_birch: ash, birch
      cedar_ash: cedar, ash
      birch_cedar: birch, cedar
    }
  }

  grid field {
    cell square
    width: 3
    height: 2
  }
}

zones {
  zone supply { visibility: public }
  zone spot per square { visibility: public }
}

setup {
  for c in square {
    move 1 from supply to spot(c)
  }
  for t in town {
    for n in neighbors(t) {
      if n == ash {
        order(t) = order(t) * 10 + 1
      } else if n == birch {
        order(t) = order(t) * 10 + 2
      } else if n == cedar {
        order(t) = order(t) * 10 + 3
      } else {
        order(t) = order(t) * 10 + 4
      }
    }
  }
}

turn {
  order: seats
  step main { choose: probe, walk }
}

actions {
  action probe(place: square) {
    require { count(spot(place)) > 0 }
    effect {
      move 1 from spot(place) to supply
      for n in neighbors(place) {
        seen(n) += place.x * 10 + place.y
      }
      hits = count(neighbors(place)) * 100 + sum(n.x for n in neighbors(place))
    }
  }

  action walk(r: road) {
    require {
      used(r) == 0
      adjacent(r.b, r.a)
      not adjacent(r.a, dell)
    }
    effect {
      used(r) = 1
    }
  }
}

end {
  condition done {
    when: count(supply) == 6
    outcome: draw
  }
}
"#;

// US-106 E-1 (sections 6.4, 7.5, 8.5): graphs and grids: `neighbors` in
// canonical order, `adjacent`, `e.a`, `e.b`, `c.x`, `c.y`, cells as keys
// (row-major) and as action arguments.
#[test]
fn boards_follow_section_7_5() {
    let rules = rules_from(&g(BOARD));
    let s = start(&rules, 1, 0);
    let order = |t: &str| s.counter("order", Some(&ArgValue::Name(t.into()))).unwrap();
    assert_eq!(
        (order("ash"), order("birch"), order("cedar"), order("dell")),
        (23, 13, 12, 0)
    );
    let probes: Vec<String> = legal_text(&s)
        .into_iter()
        .filter(|a| a.starts_with("probe"))
        .collect();
    assert_eq!(
        probes,
        [
            "probe(place: (1, 1))",
            "probe(place: (2, 1))",
            "probe(place: (3, 1))",
            "probe(place: (1, 2))",
            "probe(place: (2, 2))",
            "probe(place: (3, 2))"
        ]
    );
    let walks: Vec<String> = legal_text(&s)
        .into_iter()
        .filter(|a| a.starts_with("walk"))
        .collect();
    assert_eq!(
        walks,
        [
            "walk(r: ash_birch)",
            "walk(r: cedar_ash)",
            "walk(r: birch_cedar)"
        ]
    );
    let probe = Action::new(1, "probe").arg("place", ArgValue::Cell { x: 2, y: 1 });
    let s = rs_engine::apply(&s, &probe).unwrap();
    // Neighbors of (2, 1) in row-major order: (1, 1), (3, 1), (2, 2).
    assert_eq!(s.counter("hits", None), Some(300 + 1 + 3 + 2));
    let seen = |x, y| s.counter("seen", Some(&ArgValue::Cell { x, y })).unwrap();
    assert_eq!(
        (seen(1, 1), seen(3, 1), seen(2, 2), seen(1, 2), seen(2, 1)),
        (21, 21, 21, 0, 0)
    );
    let o = rs_engine::observation(&s, 1);
    let keys: Vec<String> = o
        .zones
        .iter()
        .filter(|z| z.zone == "spot")
        .map(|z| serde_json::to_string(&z.key).unwrap())
        .collect();
    assert_eq!(keys[0], r#"{"x":1,"y":1}"#);
    assert_eq!(keys[3], r#"{"x":1,"y":2}"#);
    let e = rs_engine::apply(
        &s,
        &Action::new(1, "probe").arg("place", ArgValue::Cell { x: 4, y: 1 }),
    )
    .unwrap_err();
    assert_eq!(e.code, ErrorCode::E3012);
}

const RANDOM: &str = r#"
players {
  count: 1
}

components {
  enum slot { s1, s2, s3, s4, s5, s6, s7, s8, s9, s10 }
  card number(n: int 1 to 3) { start: deck }
  counter rolled per slot: int 0 to 6 = 0
  counter shuffles: int 0 to 99 = 0
}

zones {
  zone deck {
    visibility: hidden
    ordered: true
  }
  zone discard {
    visibility: public
    ordered: true
  }
  zone hand { visibility: public }
}

setup {
  for s in slot {
    let r = roll 1 to 6
    rolled(s) = r
  }
}

turn {
  order: seats
  step main { choose: draw }
}

actions {
  action draw(n: int 1 to 2) {
    cost {
      move n from deck to discard
    }
  }
}

triggers {
  trigger restock {
    on: emptied(deck)
    effect {
      move all from discard to deck
      shuffle deck
      shuffles += 1
    }
  }
}

end {
  condition never {
    when: turns > 50
    outcome: draw
  }
}
"#;

// US-106 D-2 N-1 (sections 9.4, 11.3, 11.5): `roll` draws from the rules
// stream: ten times `roll 1 to 6` with seed 7 gives the vector of the spec.
#[test]
fn roll_follows_the_vector_of_section_11_5() {
    let s = start(&rules_from(&g(RANDOM)), 1, 7);
    let rolls: Vec<i64> = (1..=10)
        .map(|i| {
            s.counter("rolled", Some(&ArgValue::Name(format!("s{i}"))))
                .unwrap()
        })
        .collect();
    assert_eq!(rolls, [1, 3, 1, 5, 3, 6, 5, 5, 5, 2]);
}

// US-106 N-1 (section 10.3): checking legality runs costs and their
// triggers on a copy: randomness they use does not reach the state.
#[test]
fn legality_checks_leave_the_state_and_its_generator_alone() {
    let s = start(&rules_from(&g(RANDOM)), 1, 7);
    let s = rs_engine::apply(&s, &find(&s, "draw(n: 2)")).unwrap();
    let before = s.clone();
    assert_eq!(
        legal_text(&s),
        ["draw(n: 1)"],
        "two cards cannot be paid from one"
    );
    assert_eq!(s, before);
    assert_eq!(s.rng_state(), before.rng_state());
    let next = rs_engine::apply(&s, &find(&s, "draw(n: 1)")).unwrap();
    assert_eq!(
        next.counter("shuffles", None),
        Some(1),
        "the deck ran out and was rebuilt"
    );
    assert_ne!(next.rng_state(), s.rng_state());
    assert_eq!(next.zone_ids("deck", None).unwrap().len(), 3);
}

// US-106 (sections 6.5, 10.2): the instance checks of `new_game` that
// depend on params: ranges, copies, number of components and of parameter
// combinations, grid sizes, arithmetic in constants.
#[test]
fn new_game_checks_the_instance() {
    let base = |decl: &str, extra: &str| {
        g(&format!(
            "params {{\n  param k: int -1 to 5 = 2\n}}\n\nplayers {{\n  count: 2\n}}\n\ncomponents {{\n{decl}\n}}\n\n{extra}\
             zones {{\n  zone pool {{ visibility: public }}\n}}\n\n\
             turn {{\n  order: seats\n  step main {{ choose: act }}\n}}\n\n\
             actions {{\n  action act(n: int 1 to k) {{\n    effect {{\n      move all from pool to pool\n    }}\n  }}\n}}\n\n\
             end {{\n  condition never {{\n    when: turns > 9\n    outcome: draw\n  }}\n}}\n"
        ))
    };
    let code = |source: &str, k: i64| {
        rs_engine::new_game(
            &rules_from(source),
            2,
            0,
            &overrides(&[("k", ParamValue::Int(k))]),
        )
        .err()
        .map(|e| e.code)
    };
    let chips = base(
        "  token chip {\n    copies: k + 1\n    start: pool\n  }",
        "",
    );
    assert_eq!(code(&chips, 2), None);
    assert_eq!(
        code(&chips, 0),
        Some(ErrorCode::E2014),
        "`int 1 to 0` is empty"
    );
    assert_eq!(code(&chips, -1), Some(ErrorCode::E2014));
    let chips = base(
        "  token chip {\n    copies: 4 / (k - 2)\n    start: pool\n  }",
        "",
    );
    assert_eq!(code(&chips, 2), Some(ErrorCode::E3004));
    let chips = base(
        "  token chip {\n    copies: k - 2\n    start: pool\n  }",
        "",
    );
    assert_eq!(code(&chips, 1), Some(ErrorCode::E2034));
    let counter = base("  counter c: int 0 to 3 = k", "");
    assert_eq!(code(&counter, 3), None);
    assert_eq!(code(&counter, 4), Some(ErrorCode::E2014));
    let many = base(
        "  card c(a: int 1 to 2_000, b: int 1 to 1_000) { start: pool }",
        "",
    );
    assert_eq!(code(&many, 1), Some(ErrorCode::E2033));
    let wide = base(
        "  counter c: int 0 to 1 = 0",
        "board {\n  grid field {\n    cell square\n    width: k\n    height: 2\n  }\n}\n\n",
    );
    assert_eq!(code(&wide, 1), None);
    let wide = base(
        "  counter c: int 0 to 1 = 0",
        "board {\n  grid field {\n    cell square\n    width: k - 1\n    height: 2\n  }\n}\n\n",
    );
    assert_eq!(code(&wide, 1), Some(ErrorCode::E2032));
    // Section 10.2: at most 1_048_576 cells per grid (E2048) and at most
    // 1_048_576 zone instances and counter instances (E2049).
    let grid = |w: &str, h: &str| {
        format!(
            "board {{\n  grid field {{\n    cell square\n    width: {w}\n    height: {h}\n  }}\n}}\n\n"
        )
    };
    let cells = base(
        "  counter c per square: int 0 to 1 = 0",
        &grid("1_024", "1_024"),
    );
    assert_eq!(code(&cells, 1), None, "exactly the limits");
    let cells = base(
        "  counter c per square: int 0 to 1 = 0",
        &grid("1_025", "1_024"),
    );
    assert_eq!(code(&cells, 1), Some(ErrorCode::E2048));
    let cells = base(
        "  counter c per square: int 0 to 1 = 0\n  counter d per square: int 0 to 1 = 0",
        &grid("1_024", "1_024"),
    );
    assert_eq!(
        code(&cells, 1),
        Some(ErrorCode::E2049),
        "2 × 1_048_576 counters"
    );
    let zones = base("  counter c: int 0 to 1 = 0", &grid("1_024", "1_024")).replace(
        "  zone pool { visibility: public }",
        "  zone pool { visibility: public }\n  zone spot per square { visibility: public }",
    );
    assert_eq!(
        code(&zones, 1),
        Some(ErrorCode::E2049),
        "1 + 1_048_576 zones"
    );
    let combos = g(
        "players {\n  count: 1\n}\n\nturn {\n  order: seats\n  step main { choose: act }\n}\n\n\
                    actions {\n  action act(a: int 1 to 300, b: int 1 to 300) {\n    require { a == b }\n  }\n}\n\n\
                    end {\n  condition never {\n    when: false\n    outcome: draw\n  }\n}\n",
    );
    let e = rs_engine::new_game(&rules_from(&combos), 1, 0, &none()).unwrap_err();
    assert_eq!(e.code, ErrorCode::E2028);
}

const BASE: &str = r#"
params {
  param k: int 1 to 5 = 2
}

players {
  count: 2
}

components {
  token chip {
    copies: 4
    start: pool
  }
  counter c per player: int 0 to 9 = 0
}

zones {
  zone pool { visibility: public }
  zone heap { visibility: public }
  zone deck {
    visibility: public
    ordered: true
  }
  zone hand per player { visibility: owner }
}

setup {
  move 2 from pool to deck
}

turn {
  order: seats
  step main { choose: act }
}

actions {
  action act {
    effect {
      move 1 from pool to heap
    }
  }
}

end {
  condition done {
    when: count(pool) == 0
    outcome: draw
  }
}
"#;

// US-106 E-8: `Rules::compile` rejects rules it cannot run with the codes
// of section 15.2, before any game starts.
#[test]
fn compile_rejects_rules_it_cannot_run() {
    let base = g(BASE);
    let rules = rules_from(&base);
    let s = start(&rules, 2, 0);
    assert_eq!(legal_text(&s), ["act"]);
    let cases = [
        (
            "when: count(pool) == 0",
            "when: count(pools) == 0",
            ErrorCode::E2003,
        ),
        (
            "when: count(pool) == 0",
            "when: chips == 0",
            ErrorCode::E2002,
        ),
        (
            "when: count(pool) == 0",
            "when: count(hand) == 0",
            ErrorCode::E2009,
        ),
        ("when: count(pool) == 0", "when: c == 0", ErrorCode::E2009),
        (
            "when: count(pool) == 0",
            "when: turns > top(heap)",
            ErrorCode::E2016,
        ),
        (
            "step main { choose: act }",
            "step main { choose: act, play }",
            ErrorCode::E2004,
        ),
        (
            "step main { choose: act }",
            "step main { choose: act, act }",
            ErrorCode::E2024,
        ),
        ("move 2 from pool to deck", "c(actor) = 1", ErrorCode::E2012),
        ("move 2 from pool to deck", "k = 1", ErrorCode::E2020),
        (
            "move 2 from pool to deck",
            "deal 1 from pool to heap",
            ErrorCode::E2022,
        ),
        (
            "move 2 from pool to deck",
            "deal 1 from hand(1) to hand",
            ErrorCode::E2039,
        ),
        (
            "move 2 from pool to deck",
            "move 1 from pool to bottom of heap",
            ErrorCode::E2016,
        ),
        ("move 2 from pool to deck", "shuffle heap", ErrorCode::E2016),
        ("copies: 4", "copies: turns", ErrorCode::E2013),
        ("copies: 4", "copies: count(pool)", ErrorCode::E2013),
        ("start: pool", "start: hand(1)", ErrorCode::E2023),
        ("outcome: draw", "outcome: by_score", ErrorCode::E2026),
        ("outcome: draw", "outcome: win(1)", ErrorCode::E2008),
        (
            "zone heap { visibility: public }",
            "zone heap { visibility: owner }",
            ErrorCode::E2011,
        ),
        (
            "zone heap { visibility: public }",
            "zone chip { visibility: public }",
            ErrorCode::E2006,
        ),
        (
            "counter c per player",
            "counter c per chip",
            ErrorCode::E2027,
        ),
        (
            "counter c per player",
            "counter c per colour",
            ErrorCode::E2005,
        ),
        (
            "    effect {\n      move 1 from pool to heap",
            "    cost {\n      shuffle deck\n    }\n    effect {\n      move 1 from pool to heap",
            ErrorCode::E2021,
        ),
    ];
    let mut failures = Vec::new();
    for (from, to, code) in cases {
        assert!(base.contains(from), "{from}");
        let source = base.replacen(from, to, 1);
        match rs_dsl::parse(&source) {
            Err(d) => failures.push(format!("{to}: parse error {d:?}")),
            Ok(p) => match (rs_engine::Rules::compile(&p), code) {
                // `win(1)`: an int is not a player; the engine sees it only
                // when the condition holds, as a type error.
                (Ok(rules), ErrorCode::E2008) => {
                    let s = start(&rules, 2, 0);
                    let mut st = s;
                    let mut err = None;
                    while err.is_none() && !rs_engine::is_terminal(&st) {
                        match rs_engine::apply(&st, &legal(&st)[0]) {
                            Ok(n) => st = n,
                            Err(e) => err = Some(e.code),
                        }
                    }
                    if err != Some(code) {
                        failures.push(format!("{to}: {err:?}"));
                    }
                }
                (Ok(_), _) => failures.push(format!("{to}: compiles")),
                (Err(e), _) if e.code != code => {
                    failures.push(format!("{to}: {e}, expected {code}"))
                }
                (Err(e), _) => assert_eq!(e.operation, Operation::Compile),
            },
        }
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
    let e = compile_error(&g(
        "players {\n  count: 2\n}\n\nturn {\n  order: seats\n  step main { choose: a }\n}\n\n\
                              actions {\n  action a {\n    effect {\n      let x = 1\n    }\n  }\n}\n\n",
    ));
    assert_eq!(e.code, ErrorCode::E2019);
}

// US-106 (US-108, US-301 hook): the observer sees the `require` checks,
// the statements, the triggers and the end conditions of an operation.
#[test]
fn the_observer_sees_what_runs() {
    let rules = rules_from(&g(TRIGGERS));
    let s = start(&rules, 1, 0);
    let mut log = EventLog::default();
    let next = rs_engine::apply_with(&s, &find(&s, "drain"), &mut log).unwrap();
    let text = log.lines.join("\n");
    assert!(text.contains("Apply trigger refill\n"), "{text}");
    assert!(text.contains("Apply trigger noted\n"), "{text}");
    assert!(text.ends_with("condition never false"), "{text}");
    assert_eq!(
        log.lines
            .iter()
            .filter(|l| l.starts_with("Apply statement"))
            .count(),
        3 + 3 + 1
    );
    // Observing does not change the result.
    assert_eq!(next, rs_engine::apply(&s, &find(&s, "drain")).unwrap());
    let nim = common::nim();
    let s = start(&nim, 2, 0);
    let mut log = EventLog::default();
    let all = rs_engine::legal_actions_with(&s, 1, &mut log).unwrap();
    assert_eq!(all.len(), 9);
    assert_eq!(log.lines.len(), 9);
    assert_eq!(log.lines[0], "require take #0 true");
    // A cost runs twice, on a copy while legality is checked and for real
    // in `apply`; the phase tells the two apart (`replay -v`, US-108).
    let shop = rules_from(&g(SHOP));
    let s = start(&shop, 2, 0);
    let mut log = EventLog::default();
    rs_engine::apply_with(&s, &find(&s, "buy(n: 1)"), &mut log).unwrap();
    let statements: Vec<&str> = log
        .lines
        .iter()
        .filter(|l| l.contains("statement"))
        .map(|l| l.split(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(statements, ["LegalityCheck", "Apply"]);
}
