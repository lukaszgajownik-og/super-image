//! US-106 E-1 E-5: black-box tests of observations (spec sections 10.7 and
//! 12.2), new_game checks (10.2) and error context (10.9), written by the
//! tester from the spec and the public API only.

mod tester_common;

use rs_engine::{ArgValue, ErrorCode, Face, ParamValue};
use tester_common::*;

const HIDDEN: &str = r#"components {
  enum color { red, blue }
  card c(v: int 1 to 3, col: color) { start: box }
  counter pts per player: int 0 to 9 = 0
}

zones {
  zone box {
    visibility: hidden
    ordered: true
  }
  zone hand per player { visibility: owner }
  zone stack per player {
    visibility: owner
    ordered: true
  }
  zone secret per player { visibility: hidden }
  zone board_zone { visibility: public }
}

setup {
  shuffle box
  for p in players {
    if seat(p) == 2 {
      move 3 from box to hand(p)
      move 1 from box to secret(p)
      move 2 from box to stack(p)
    }
  }
}

turn {
  order: seats
  step main { choose: noop }
}

actions {
  action noop {
    effect {
      pts(actor) += 1
    }
  }
}

end {
  condition stop {
    when: pts(actor) == 9
    outcome: draw
  }
}"#;

fn face(v: i64, col: &str) -> Face {
    Face {
        kind: "c".into(),
        fields: vec![("v".into(), ArgValue::Int(v)), ("col".into(), name(col))],
    }
}

// US-106 E-5 (sections 10.7, 12.2): hidden and other players' `owner`
// zones show only their count, so seat 1's observation is the same for
// every seed while the hidden state differs; seat 2 sees its own hand in
// face order and its ordered zone from the top.
#[test]
fn us106_t_observation_hides_what_the_player_cannot_see() {
    let game = src("", "2", HIDDEN);
    let rules = rules(&game);
    let mut first = None;
    let mut snapshots = std::collections::BTreeSet::new();
    let mut seat2 = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let state = rs_engine::new_game(&rules, 2, seed, &no_overrides()).expect("game");
        let obs = rs_engine::observation(&state, 1);
        match &first {
            None => first = Some(obs.clone()),
            Some(f) => assert_eq!(&obs, f, "seed {seed}: seat 1 must not see hidden parts"),
        }
        snapshots.insert(format!("{:?}", state.snapshot()));
        let own = rs_engine::observation(&state, 2);
        seat2.insert(serde_json::to_string(&own).expect("json"));
        let hand = own
            .zones
            .iter()
            .find(|z| z.zone == "hand" && z.key == Some(seat(2)))
            .expect("hand(2)");
        let faces = hand.components.clone().expect("owner sees own hand");
        assert_eq!(hand.count, 3);
        // Face order: field values in canonical order, first field slowest.
        let mut sorted = faces.clone();
        sorted.sort_by_key(|f| {
            let v = match f.fields.first() {
                Some((_, ArgValue::Int(v))) => *v,
                _ => panic!("v"),
            };
            let c = match f.fields.get(1) {
                Some((_, ArgValue::Name(n))) if n == "red" => 0,
                Some((_, ArgValue::Name(_))) => 1,
                _ => panic!("col"),
            };
            (v, c)
        });
        assert_eq!(faces, sorted, "seed {seed}: unordered zone in face order");
        // The ordered zone lists from the top: the box top went there last.
        let stack = own
            .zones
            .iter()
            .find(|z| z.zone == "stack" && z.key == Some(seat(2)))
            .expect("stack(2)");
        let ids2 = ids(&state, "stack", Some(seat(2)));
        let expected: Vec<Face> = ids2
            .iter()
            .map(|id| state.component_face(*id).expect("face"))
            .collect();
        assert_eq!(stack.components.as_ref(), Some(&expected));
        // The owner of `secret` does not see it.
        let secret = own
            .zones
            .iter()
            .find(|z| z.zone == "secret" && z.key == Some(seat(2)))
            .expect("secret(2)");
        assert_eq!((secret.count, secret.components.as_ref()), (1, None));
    }
    assert!(
        snapshots.len() > 30,
        "the seeds give different hidden states"
    );
    assert!(seat2.len() > 10, "seat 2 sees its own random hand");
    let obs = first.expect("observed");
    let view = |zone: &str, key: Option<ArgValue>| {
        obs.zones
            .iter()
            .find(|z| z.zone == zone && z.key == key)
            .unwrap_or_else(|| panic!("{zone}"))
            .clone()
    };
    assert_eq!(view("box", None).count, 0);
    assert_eq!(view("box", None).components, None);
    assert_eq!(view("hand", Some(seat(2))).count, 3);
    assert_eq!(view("hand", Some(seat(2))).components, None);
    assert_eq!(view("stack", Some(seat(2))).components, None);
    assert_eq!(view("hand", Some(seat(1))).components, Some(vec![]));
    assert_eq!(view("secret", Some(seat(1))).components, None);
    assert_eq!(view("board_zone", None).components, Some(vec![]));
    // Instance order: zone declaration order, then key order.
    let order: Vec<(String, Option<ArgValue>)> = obs
        .zones
        .iter()
        .map(|z| (z.zone.clone(), z.key.clone()))
        .collect();
    assert_eq!(
        order,
        [
            ("box".to_owned(), None),
            ("hand".to_owned(), Some(seat(1))),
            ("hand".to_owned(), Some(seat(2))),
            ("stack".to_owned(), Some(seat(1))),
            ("stack".to_owned(), Some(seat(2))),
            ("secret".to_owned(), Some(seat(1))),
            ("secret".to_owned(), Some(seat(2))),
            ("board_zone".to_owned(), None),
        ]
    );
    assert_eq!(face(1, "red").kind, "c");
}

// US-106 E-5 (sections 10.7, 12.2): the JSON of an observation has the
// keys of section 12.2 in order and never ids or the generator; a seat
// outside the game sees no `owner` zone.
#[test]
fn us106_t_observation_json_shape_and_outsiders() {
    let state = start(&src("", "2", HIDDEN), 2, 3);
    let json = serde_json::to_value(rs_engine::observation(&state, 1)).expect("json");
    let keys: Vec<&str> = json
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    let mut expected = [
        "player",
        "player_count",
        "current_player",
        "step",
        "turns",
        "params",
        "zones",
        "counters",
        "outcome",
    ];
    // serde_json without `preserve_order` sorts keys; compare as sets and
    // check the order on the string form.
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    expected.sort_unstable();
    assert_eq!(sorted, expected);
    let text = serde_json::to_string(&rs_engine::observation(&state, 1)).expect("json");
    let positions: Vec<usize> = [
        "\"player\":",
        "\"player_count\":",
        "\"current_player\":",
        "\"step\":",
        "\"turns\":",
        "\"params\":",
        "\"zones\":",
        "\"counters\":",
        "\"outcome\":",
    ]
    .iter()
    .map(|k| text.find(k).unwrap_or_else(|| panic!("{k} in {text}")))
    .collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{text}");
    for leak in ["\"id\"", "\"ids\"", "rng"] {
        assert!(!text.contains(leak), "{leak} in {text}");
    }
    assert!(
        text.contains(r#"{"counter":"pts","key":1,"value":0}"#),
        "{text}"
    );
    for outsider in [0, 3, 99] {
        let obs = rs_engine::observation(&state, outsider);
        assert!(
            obs.zones
                .iter()
                .filter(|z| z.zone != "board_zone")
                .all(|z| z.components.is_none()),
            "seat {outsider}: {obs:?}"
        );
        let hand2 = obs
            .zones
            .iter()
            .find(|z| z.zone == "hand" && z.key == Some(seat(2)))
            .expect("hand(2)");
        assert_eq!(hand2.components, None, "seat {outsider}");
    }
}

// US-106 E-5 (section 12.2): War's `pile(2)` seen by seat 1 is exactly the
// spec example; Nim's observation shows params and heaps.
#[test]
fn us106_t_observation_matches_spec_examples() {
    let war = start(war(), 2, 42);
    let obs = rs_engine::observation(&war, 1);
    let pile2 = obs
        .zones
        .iter()
        .find(|z| z.zone == "pile" && z.key == Some(seat(2)))
        .expect("pile(2)");
    assert_eq!(
        serde_json::to_string(pile2).expect("json"),
        r#"{"zone":"pile","key":2,"count":26,"components":null}"#
    );
    let nim = start(nim(), 2, 0);
    let obs = rs_engine::observation(&nim, 1);
    assert_eq!(
        (
            obs.player,
            obs.player_count,
            obs.current_player,
            obs.step.as_str(),
            obs.turns
        ),
        (1, 2, 1, "main", 0)
    );
    assert_eq!(
        obs.params,
        [
            ("left_size".to_owned(), ParamValue::Int(3)),
            ("middle_size".to_owned(), ParamValue::Int(4)),
            ("right_size".to_owned(), ParamValue::Int(5)),
            ("max_take".to_owned(), ParamValue::Int(3)),
        ]
    );
    let heap = obs
        .zones
        .iter()
        .find(|z| z.zone == "heap" && z.key == Some(name("left")))
        .expect("heap(left)");
    assert_eq!(
        serde_json::to_string(heap).expect("json"),
        r#"{"zone":"heap","key":"left","count":3,"components":[{"kind":"stone","fields":{}},{"kind":"stone","fields":{}},{"kind":"stone","fields":{}}]}"#
    );
    assert_eq!(obs.outcome, None);
}

// US-106 E-1 (sections 7.2, 7.3, 10.2): player count and overrides are
// checked by new_game; constant expressions fail with the arithmetic
// codes of section 8.2.
#[test]
fn us106_t_new_game_checks() {
    expect_code(start_with(nim(), 1, 0, &[]), ErrorCode::E2037);
    expect_code(start_with(nim(), 3, 0, &[]), ErrorCode::E2037);
    expect_code(start_with(nim(), 0, 0, &[]), ErrorCode::E2037);
    expect_code(start_with(nim(), u32::MAX, 0, &[]), ErrorCode::E2037);
    expect_code(
        start_with(nim(), 2, 0, &[("nope", ParamValue::Int(1))]),
        ErrorCode::E2035,
    );
    expect_code(
        start_with(nim(), 2, 0, &[("max_take", ParamValue::Bool(true))]),
        ErrorCode::E2036,
    );
    expect_code(
        start_with(nim(), 2, 0, &[("max_take", ParamValue::Int(21))]),
        ErrorCode::E2036,
    );
    expect_code(
        start_with(nim(), 2, 0, &[("max_take", ParamValue::Int(0))]),
        ErrorCode::E2036,
    );
    let game = src(
        "param groups: int 0 to 5 = 2",
        "2",
        r#"components {
  token stone {
    copies: 10 / groups
    start: pool
  }
  counter c: int 0 to 1 = 0
}

zones {
  zone pool { visibility: public }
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

end {
  condition stop {
    when: c == 1
    outcome: draw
  }
}"#,
    );
    let ok = start_with(&game, 2, 0, &[]).expect("default");
    assert_eq!(ids(&ok, "pool", None).len(), 5);
    let err = expect_code(
        start_with(&game, 2, 0, &[("groups", ParamValue::Int(0))]),
        ErrorCode::E3004,
    );
    assert!(err.span.is_some(), "the error points at `copies`");
}

// US-106 E-1 E-7: a game compiled once can be played many times with
// different player counts, and states of one game never affect another.
#[test]
fn us106_t_rules_are_shared_between_games() {
    let game = src("", "2 to 4", HIDDEN);
    let rules = rules(&game);
    let a = rs_engine::new_game(&rules, 2, 1, &no_overrides()).expect("2");
    let b = rs_engine::new_game(&rules, 4, 1, &no_overrides()).expect("4");
    assert_eq!(a.player_count(), 2);
    assert_eq!(b.player_count(), 4);
    let a2 = rs_engine::apply(&a, &rs_engine::Action::new(1, "noop")).expect("apply");
    assert_eq!(counter_at(&a2, "pts", seat(1)), 1);
    assert_eq!(counter_at(&a, "pts", seat(1)), 0, "input state unchanged");
    assert_eq!(counter_at(&b, "pts", seat(1)), 0);
    assert_eq!(b.counter("pts", Some(&seat(5))), None);
    assert_eq!(rules.player_counts(), (2, 4));
}
