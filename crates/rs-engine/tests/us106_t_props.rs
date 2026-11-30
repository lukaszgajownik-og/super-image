//! US-106 E-1 E-7 N-8: property tests of the state machine, written by the
//! tester from the spec and the public API only. Random walks over Nim,
//! War and a game that mixes costs, triggers, shuffles, rolls, owner zones
//! and `by_score`:
//!
//! - `legal_actions` never fails for these games and is deterministic;
//! - `apply` of a legal action never fails, never changes its input and
//!   gives equal results on a clone of the state;
//! - `apply` of anything else is an error (`E3007`, `E3008`, `E3012`),
//!   never a panic, and leaves the state unchanged;
//! - replaying the same actions from the same seed gives the same state.

mod tester_common;

use proptest::prelude::*;
use rs_engine::{Action, ArgValue, ErrorCode, ParamValue, Rules, State};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use tester_common::*;

fn compiled(which: usize) -> &'static Rules {
    static CELLS: [OnceLock<Rules>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let src = [nim(), war(), SINK][which];
    CELLS[which].get_or_init(|| rules(src))
}

/// A random argument value of any encoding.
fn any_arg() -> impl Strategy<Value = ArgValue> {
    prop_oneof![
        (-3i64..8).prop_map(ArgValue::Int),
        any::<i64>().prop_map(ArgValue::Int),
        any::<bool>().prop_map(ArgValue::Bool),
        prop::sample::select(vec!["left", "red", "blue", "right", "x", "", "deck"])
            .prop_map(|s| ArgValue::Name(s.to_owned())),
        (-1i64..3, -1i64..3).prop_map(|(x, y)| ArgValue::Cell { x, y }),
    ]
}

/// A way to spoil a legal action.
#[derive(Clone, Debug)]
enum Spoil {
    Seat(u32),
    Name(String),
    DropArg(usize),
    AddArg(String, ArgValue),
    SetArg(usize, ArgValue),
}

fn any_spoil() -> impl Strategy<Value = Spoil> {
    prop_oneof![
        prop::sample::select(vec![0u32, 1, 2, 3, 4, 5, 99, u32::MAX]).prop_map(Spoil::Seat),
        prop::sample::select(vec![
            "take", "flip", "draw", "skip", "play", "roll_it", "gift", "pass", "nope", "", "TAKE",
        ])
        .prop_map(|s| Spoil::Name(s.to_owned())),
        (0usize..3).prop_map(Spoil::DropArg),
        (
            prop::sample::select(vec!["n", "k", "col", "whom", "which", "amount", "zz"]),
            any_arg()
        )
            .prop_map(|(n, v)| Spoil::AddArg(n.to_owned(), v)),
        (0usize..3, any_arg()).prop_map(|(i, v)| Spoil::SetArg(i, v)),
    ]
}

fn spoil(action: &Action, how: &Spoil) -> Action {
    let mut a = action.clone();
    match how {
        Spoil::Seat(s) => a.player = *s,
        Spoil::Name(n) => a.action.clone_from(n),
        Spoil::DropArg(i) => {
            if *i < a.args.len() {
                a.args.remove(*i);
            }
        }
        Spoil::AddArg(n, v) => a.args.push((n.clone(), v.clone())),
        Spoil::SetArg(i, v) => {
            if let Some(slot) = a.args.get_mut(*i) {
                slot.1 = v.clone();
            }
        }
    }
    a
}

/// One random walk; returns the actions taken and the final state.
fn walk(
    rules: &Rules,
    players: u32,
    seed: u64,
    overrides: &BTreeMap<String, ParamValue>,
    choices: &[(u16, Spoil)],
) -> Result<(Vec<Action>, State), TestCaseError> {
    let mut state = rs_engine::new_game(rules, players, seed, overrides)
        .map_err(|e| TestCaseError::fail(format!("new_game: {e}")))?;
    let mut taken = Vec::new();
    for (pick, how) in choices {
        let before = state.snapshot();
        if rs_engine::is_terminal(&state) {
            let outcome = rs_engine::outcome(&state).expect("terminal has an outcome");
            prop_assert_eq!(outcome.ranks.len(), players as usize);
            prop_assert!(outcome.ranks.iter().all(|r| (1..=players).contains(r)));
            prop_assert!(outcome.ranks.contains(&1));
            for seat in 0..=players + 1 {
                prop_assert_eq!(rs_engine::legal_actions(&state, seat).ok(), Some(vec![]));
            }
            let err = rs_engine::apply(&state, &spoil(&Action::new(1, "x"), how));
            prop_assert_eq!(err.err().map(|e| e.code), Some(ErrorCode::E3008));
            break;
        }
        prop_assert!(rs_engine::outcome(&state).is_none());
        let seat = state.current_player();
        prop_assert!((1..=players).contains(&seat));
        let legal = rs_engine::legal_actions(&state, seat)
            .map_err(|e| TestCaseError::fail(format!("legal_actions: {e}")))?;
        let again = rs_engine::legal_actions(&state, seat).expect("second call");
        prop_assert_eq!(&legal, &again, "legal_actions is deterministic");
        prop_assert!(!legal.is_empty(), "these games never deadlock");
        for other in (0..=players + 1).filter(|s| *s != seat) {
            prop_assert_eq!(rs_engine::legal_actions(&state, other).ok(), Some(vec![]));
        }
        prop_assert!(legal.iter().all(|a| a.player == seat));
        for (i, a) in legal.iter().enumerate() {
            prop_assert!(!legal[..i].contains(a), "{} listed twice", a);
        }
        // Observations: counts agree with the state for every seat.
        for observer in 1..=players {
            let obs = rs_engine::observation(&state, observer);
            let snap = state.snapshot();
            prop_assert_eq!(obs.zones.len(), snap.zones.len());
            for (view, zone) in obs.zones.iter().zip(&snap.zones) {
                prop_assert_eq!(&view.zone, &zone.zone);
                prop_assert_eq!(view.count, zone.ids.len() as u64);
                if let Some(faces) = &view.components {
                    prop_assert_eq!(faces.len(), zone.ids.len());
                }
            }
        }
        // A spoiled action is an error, never a panic, and changes nothing.
        let bad = spoil(&legal[usize::from(*pick) % legal.len()], how);
        if !legal.contains(&bad) && !legal.iter().any(|a| a.same_as(&bad)) {
            match rs_engine::apply(&state, &bad) {
                Ok(_) => prop_assert!(false, "illegal action `{}` applied", bad.log_line()),
                Err(e) => prop_assert!(
                    matches!(e.code, ErrorCode::E3007 | ErrorCode::E3012),
                    "`{}`: {}",
                    bad.log_line(),
                    e
                ),
            }
        }
        prop_assert_eq!(&state.snapshot(), &before);
        // Apply the chosen legal action, on the state and on a clone.
        let action = &legal[usize::from(*pick) % legal.len()];
        let clone = state.clone();
        let next = rs_engine::apply(&state, action)
            .map_err(|e| TestCaseError::fail(format!("apply `{}`: {e}", action.log_line())))?;
        let next2 = rs_engine::apply(&clone, action).expect("clone applies");
        prop_assert!(next == next2, "clone behaves the same");
        prop_assert_eq!(next.snapshot(), next2.snapshot());
        prop_assert_eq!(&state.snapshot(), &before, "apply never changes its input");
        // The action read back from its JSON is the same action.
        let json = serde_json::to_string(action).expect("json");
        let back: Action = serde_json::from_str(&json).expect("read back");
        prop_assert_eq!(&back, action);
        taken.push(action.clone());
        state = next;
    }
    Ok((taken, state))
}

fn replay(
    rules: &Rules,
    players: u32,
    seed: u64,
    overrides: &BTreeMap<String, ParamValue>,
    actions: &[Action],
) -> State {
    let mut state = rs_engine::new_game(rules, players, seed, overrides).expect("new_game");
    for a in actions {
        state = rs_engine::apply(&state, a).expect("replay");
    }
    state
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, failure_persistence: None, ..ProptestConfig::default() })]

    // US-106 E-1 N-8: random walks in Nim with random params.
    #[test]
    fn us106_t_nim_random_walks(
        seed in any::<u64>(),
        sizes in (1i64..=20, 1i64..=20, 1i64..=20, 1i64..=20),
        choices in prop::collection::vec((any::<u16>(), any_spoil()), 1..80),
    ) {
        let rules = compiled(0);
        let overrides: BTreeMap<String, ParamValue> = [
            ("left_size", sizes.0),
            ("middle_size", sizes.1),
            ("right_size", sizes.2),
            ("max_take", sizes.3),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), ParamValue::Int(v)))
        .collect();
        let (taken, end) = walk(rules, 2, seed, &overrides, &choices)?;
        prop_assert_eq!(replay(rules, 2, seed, &overrides, &taken).snapshot(), end.snapshot());
    }

    // US-106 E-1 N-8: random walks in War.
    #[test]
    fn us106_t_war_random_walks(
        seed in any::<u64>(),
        choices in prop::collection::vec((any::<u16>(), any_spoil()), 1..120),
    ) {
        let rules = compiled(1);
        let (taken, end) = walk(rules, 2, seed, &BTreeMap::new(), &choices)?;
        prop_assert_eq!(replay(rules, 2, seed, &BTreeMap::new(), &taken).snapshot(), end.snapshot());
    }

    // US-106 E-1 N-8: random walks in a game with costs, triggers, rolls,
    // shuffles, owner zones and `by_score`, for 2 to 4 players.
    #[test]
    fn us106_t_sink_random_walks(
        seed in any::<u64>(),
        players in 2u32..=4,
        limit in 1i64..=15,
        choices in prop::collection::vec((any::<u16>(), any_spoil()), 1..200),
    ) {
        let rules = compiled(2);
        let overrides: BTreeMap<String, ParamValue> =
            [("limit".to_owned(), ParamValue::Int(limit))].into_iter().collect();
        let (taken, end) = walk(rules, players, seed, &overrides, &choices)?;
        prop_assert_eq!(replay(rules, players, seed, &overrides, &taken).snapshot(), end.snapshot());
        // The 16 cards never appear or disappear (F-1).
        let total: usize = end.snapshot().zones.iter().map(|z| z.ids.len()).sum();
        prop_assert_eq!(total, 16);
    }

    // US-106 E-1 (section 10.3): Nim's legal actions are, in this order,
    // every heap in enum order and every amount from 1 to
    // min(count, max_take), whatever the params and the moves so far.
    #[test]
    fn us106_t_nim_legal_order_oracle(
        sizes in (1i64..=20, 1i64..=20, 1i64..=20, 1i64..=20),
        picks in prop::collection::vec(any::<u16>(), 0..10),
    ) {
        let overrides: BTreeMap<String, ParamValue> = [
            ("left_size", sizes.0),
            ("middle_size", sizes.1),
            ("right_size", sizes.2),
            ("max_take", sizes.3),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), ParamValue::Int(v)))
        .collect();
        let mut state = rs_engine::new_game(compiled(0), 2, 0, &overrides).expect("game");
        for pick in picks {
            if rs_engine::is_terminal(&state) {
                break;
            }
            let mut expected = Vec::new();
            for heap in ["left", "middle", "right"] {
                let left = ids(&state, "heap", Some(name(heap))).len() as i64;
                for amount in 1..=left.min(sizes.3) {
                    expected.push(format!("take(which: {heap}, amount: {amount})"));
                }
            }
            let legal = rs_engine::legal_actions(&state, state.current_player()).expect("legal");
            prop_assert_eq!(texts(&legal), expected);
            state = rs_engine::apply(&state, &legal[usize::from(pick) % legal.len()]).expect("apply");
        }
    }
}

/// Floor division and modulo of section 8.2 on i128, for the oracle.
fn floor_div(a: i128, b: i128) -> i128 {
    let q = a / b;
    if a % b != 0 && ((a % b < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

fn floor_mod(a: i128, b: i128) -> i128 {
    a - b * floor_div(a, b)
}

const LIMIT: i64 = 9_007_199_254_740_991;

fn literal(v: i64) -> String {
    if v < 0 {
        format!("(-{})", v.unsigned_abs())
    } else {
        v.to_string()
    }
}

fn arith_game(expr: &str) -> String {
    src(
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
    )
}

/// `a op b` in i128, or the rule error code.
fn oracle(a: i128, op: &str, b: i128) -> Result<i128, &'static str> {
    let v = match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" | "mod" if b == 0 => return Err("E3004"),
        "/" => floor_div(a, b),
        _ => floor_mod(a, b),
    };
    if v < i128::from(i64::MIN) || v > i128::from(i64::MAX) {
        Err("E3003")
    } else {
        Ok(v)
    }
}

fn operand() -> impl Strategy<Value = i64> {
    prop_oneof![
        -20i64..=20,
        -LIMIT..=LIMIT,
        prop::sample::select(vec![
            LIMIT,
            -LIMIT,
            1 << 31,
            -(1 << 31),
            3_037_000_499,
            3_037_000_500
        ]),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    // US-106 D-4 (section 8.2): `(a op1 b) op2 c` against an i128 oracle with
    // floor division; every intermediate result is checked.
    #[test]
    fn us106_t_arithmetic_matches_the_oracle(
        a in operand(),
        b in operand(),
        c in operand(),
        op1 in prop::sample::select(vec!["+", "-", "*", "/", "mod"]),
        op2 in prop::sample::select(vec!["+", "-", "*", "/", "mod"]),
    ) {
        let expr = format!("({} {op1} {}) {op2} {}", literal(a), literal(b), literal(c));
        let expected = oracle(i128::from(a), op1, i128::from(b))
            .and_then(|ab| oracle(ab, op2, i128::from(c)))
            .and_then(|v| {
                if v.abs() > i128::from(LIMIT) { Err("E3002") } else { Ok(v) }
            });
        let got = match rs_engine::new_game(&rules(&arith_game(&expr)), 2, 0, &BTreeMap::new()) {
            Ok(state) => Ok(i128::from(counter(&state, "r"))),
            Err(e) => Err(e.code.as_str()),
        };
        prop_assert_eq!(got, expected, "{}", expr);
    }
}
