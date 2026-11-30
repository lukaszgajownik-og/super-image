//! US-106 E-1 E-7: the state machine API on the corpus games, against the
//! oracles of the spec: the Nim example of section 10.3, the component ids
//! of sections 7.4 and 17, the War vectors of section 11.5, the data shapes
//! of section 12, and the goal "3-4-5 is a first-player win" of nim.rsm.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads the engine sources for the E-7 check"
)]

mod common;

use std::collections::BTreeMap;

use common::{find, legal, legal_text, nim, none, overrides, play, start, war};
use rs_engine::rng::Rng;
use rs_engine::{Action, ArgValue, ErrorCode, Face, Operation, ParamValue, State};
use serde_json::json;

fn take(which: &str, amount: i64) -> String {
    format!("take(which: {which}, amount: {amount})")
}

// US-106 E-1 (section 10.3 example, section 17): Nim with default params
// offers nine actions in its first turn, `which` slowest, in declaration
// order of the enum, `amount` ascending.
#[test]
fn nim_first_turn_offers_nine_actions_in_canonical_order() {
    let s = start(&nim(), 2, 0);
    let want: Vec<String> = ["left", "middle", "right"]
        .iter()
        .flat_map(|h| (1..=3).map(move |n| take(h, n)))
        .collect();
    assert_eq!(legal_text(&s), want);
    let first = &legal(&s)[0];
    assert_eq!(
        serde_json::to_string(first).unwrap(),
        r#"{"player":1,"action":"take","args":{"which":"left","amount":1}}"#
    );
    // The order does not depend on the seed.
    assert_eq!(legal_text(&start(&nim(), 2, 12_345)), want);
}

// US-106 E-1 (section 10.3, step 1): only the current player has actions,
// and nobody once the game is over.
#[test]
fn legal_actions_are_empty_for_other_seats_and_after_the_end() {
    let s = start(&nim(), 2, 0);
    assert!(rs_engine::legal_actions(&s, 2).unwrap().is_empty());
    assert!(rs_engine::legal_actions(&s, 0).unwrap().is_empty());
    assert!(rs_engine::legal_actions(&s, 7).unwrap().is_empty());
    let end = play(s, |_| 0, 100);
    assert!(rs_engine::is_terminal(&end));
    for p in 0..=3 {
        assert!(rs_engine::legal_actions(&end, p).unwrap().is_empty());
    }
}

// US-106 E-1 (section 10.4): an action changes the turn as section 10.10
// says: one step per turn, so the next seat moves and `turns` grows.
#[test]
fn apply_advances_the_turn() {
    let s = start(&nim(), 2, 0);
    assert_eq!(
        (s.current_player(), s.step_name(), s.turns()),
        (1, "main", 0)
    );
    let s = rs_engine::apply(&s, &find(&s, &take("right", 3))).unwrap();
    assert_eq!((s.current_player(), s.turns()), (2, 1));
    assert_eq!(
        s.zone_ids("heap", Some(&ArgValue::Name("right".into())))
            .unwrap(),
        [10, 11]
    );
    assert_eq!(s.zone_ids("taken", None).unwrap(), [7, 8, 9]);
    let s = rs_engine::apply(&s, &find(&s, &take("left", 1))).unwrap();
    assert_eq!((s.current_player(), s.turns()), (1, 2));
    assert!(!rs_engine::is_terminal(&s));
    assert_eq!(rs_engine::outcome(&s), None);
}

// US-106 E-1 N-1: states compare by content: two `new_game` calls with the
// same rules, player count, seed and overrides give equal states, and so do
// the same actions applied to them; other params or seeds give other states.
#[test]
fn states_compare_by_content() {
    let rules = nim();
    let a = start(&rules, 2, 4);
    let b = start(&rules, 2, 4);
    assert_eq!(a, b);
    let a1 = rs_engine::apply(&a, &find(&a, &take("left", 2))).unwrap();
    let b1 = rs_engine::apply(&b, &find(&b, &take("left", 2))).unwrap();
    assert_eq!(a1, b1);
    assert_ne!(a1, a);
    let other = rs_engine::new_game(
        &rules,
        2,
        4,
        &overrides(&[("max_take", ParamValue::Int(4))]),
    )
    .unwrap();
    assert_ne!(a, other, "other params");
    let w1 = start(&war(), 2, 1);
    let w2 = start(&war(), 2, 2);
    assert_ne!(w1, w2, "other seeds");
}

// US-106 E-1 (section 12.1): two actions are equal, and hash and order
// alike, whatever the order of their arguments.
#[test]
fn action_equality_ignores_argument_order() {
    use std::collections::{BTreeSet, HashSet};
    let a = Action::new(1, "take")
        .arg("which", ArgValue::Name("left".into()))
        .arg("amount", ArgValue::Int(2));
    let b = Action::new(1, "take")
        .arg("amount", ArgValue::Int(2))
        .arg("which", ArgValue::Name("left".into()));
    assert_eq!(a, b);
    assert_eq!(a.cmp(&b), std::cmp::Ordering::Equal);
    let hashed: HashSet<Action> = [a.clone(), b.clone()].into_iter().collect();
    assert_eq!(hashed.len(), 1);
    let sorted: BTreeSet<Action> = [a.clone(), b.clone()].into_iter().collect();
    assert_eq!(sorted.len(), 1);
    // The text and JSON keep the order of `args`.
    assert_eq!(a.to_string(), "take(which: left, amount: 2)");
    assert_eq!(b.to_string(), "take(amount: 2, which: left)");
    let c = Action::new(1, "take")
        .arg("which", ArgValue::Name("left".into()))
        .arg("amount", ArgValue::Int(3));
    assert_ne!(a, c);
    let mut d = a.clone();
    d.player = 2;
    assert_ne!(a, d);
    let s = start(&nim(), 2, 0);
    assert!(legal(&s).contains(&b));
}

// US-106 E-1: `apply` returns a new state and never changes its input, also
// when it fails; `legal_actions` never changes the state.
#[test]
fn states_are_values() {
    let s = start(&war(), 2, 5);
    let copy = s.clone();
    let _ = legal(&s);
    let next = rs_engine::apply(&s, &Action::new(1, "flip")).unwrap();
    assert_eq!(s, copy);
    assert_ne!(next, s);
    let _ = rs_engine::apply(&s, &Action::new(2, "flip")).unwrap_err();
    assert_eq!(s, copy);
    assert_eq!(s.snapshot(), copy.snapshot());
}

// US-106 E-1 (sections 7.4, 7.6, 17): Nim's 12 stones start in `supply` with
// ids 0 to 11 and setup moves the lowest ids first.
#[test]
fn nim_component_ids_follow_section_17() {
    let s = start(&nim(), 2, 0);
    let heap = |h: &str| s.zone_ids("heap", Some(&ArgValue::Name(h.into()))).unwrap();
    assert_eq!(heap("left"), [0, 1, 2]);
    assert_eq!(heap("middle"), [3, 4, 5, 6]);
    assert_eq!(heap("right"), [7, 8, 9, 10, 11]);
    assert_eq!(s.zone_ids("supply", None).unwrap(), Vec::<u32>::new());
    assert_eq!(s.component_count(), 12);
    assert_eq!(
        s.component_face(11),
        Some(Face {
            kind: "stone".into(),
            fields: vec![]
        })
    );
    assert_eq!(s.component_face(12), None);
}

fn card(rank: i64, suit: &str) -> Face {
    Face {
        kind: "playing_card".into(),
        fields: vec![
            ("rank".into(), ArgValue::Int(rank)),
            ("suit".into(), ArgValue::Name(suit.into())),
        ],
    }
}

// US-106 E-1 (section 7.4): ids by field combination, first field slowest:
// 0 = (2, clubs), 1 = (2, diamonds), 2 = (2, hearts), 3 = (2, spades),
// 4 = (3, clubs), ..., 51 = (14, spades).
#[test]
fn war_component_ids_follow_section_7_4() {
    let s = start(&war(), 2, 0);
    assert_eq!(s.component_count(), 52);
    assert_eq!(s.component_face(0), Some(card(2, "clubs")));
    assert_eq!(s.component_face(1), Some(card(2, "diamonds")));
    assert_eq!(s.component_face(2), Some(card(2, "hearts")));
    assert_eq!(s.component_face(3), Some(card(2, "spades")));
    assert_eq!(s.component_face(4), Some(card(3, "clubs")));
    assert_eq!(s.component_face(48), Some(card(14, "clubs")));
    assert_eq!(s.component_face(51), Some(card(14, "spades")));
}

fn pile(s: &State, seat: i64) -> Vec<u32> {
    s.zone_ids("pile", Some(&ArgValue::Int(seat))).unwrap()
}

// US-106 D-2 N-1 (section 11.5): War, seed 42, after setup: 26 cards in
// each pile; the top of pile(1) is rank 14 clubs (id 48), the top of
// pile(2) rank 2 hearts (id 2).
#[test]
fn war_seed_42_setup_vector() {
    let s = start(&war(), 2, 42);
    let (p1, p2) = (pile(&s, 1), pile(&s, 2));
    assert_eq!((p1.len(), p2.len()), (26, 26));
    assert_eq!(p1[0], 48);
    assert_eq!(p2[0], 2);
    assert_eq!(s.component_face(p1[0]), Some(card(14, "clubs")));
    assert_eq!(s.component_face(p2[0]), Some(card(2, "hearts")));
    assert_eq!(s.zone_ids("box", None).unwrap().len(), 0);
}

// US-106 D-2 N-1 (section 17 note): the box is shuffled with the rules
// stream of the seed, then dealt one card at a time onto the piles, so
// seat 1's pile ends with the 51st card of the shuffled box on top.
#[test]
fn war_deal_follows_the_shuffled_box() {
    for seed in [0, 1, 42, 99] {
        let mut deck: Vec<u32> = (0..52).collect();
        Rng::rules(seed).shuffle(&mut deck);
        let s = start(&war(), 2, seed);
        let mut want1: Vec<u32> = deck.iter().step_by(2).copied().collect();
        let mut want2: Vec<u32> = deck.iter().skip(1).step_by(2).copied().collect();
        want1.reverse();
        want2.reverse();
        assert_eq!(pile(&s, 1), want1, "seed {seed}");
        assert_eq!(pile(&s, 2), want2, "seed {seed}");
        assert_eq!(pile(&s, 1)[0], deck[50]);
    }
}

// US-106 D-2 N-1 (section 11.5): War, seed 1, playing the only legal action
// until the end: 234 turns, `out_of_cards` with key 1, ranks [2, 1]. Seeds
// 0 and 42: 2000 turns, `turn_limit`, ranks [1, 1].
#[test]
fn war_game_vectors() {
    let s = play(
        start(&war(), 2, 1),
        |n| {
            assert_eq!(n, 1, "War has one legal action");
            0
        },
        10_000,
    );
    assert_eq!(s.turns(), 234);
    let o = rs_engine::outcome(&s).unwrap();
    assert_eq!(
        serde_json::to_value(o).unwrap(),
        json!({"condition": "out_of_cards", "key": 1, "ranks": [2, 1]})
    );
    for seed in [0, 42] {
        let s = play(start(&war(), 2, seed), |_| 0, 10_000);
        assert_eq!(s.turns(), 2000, "seed {seed}");
        let o = rs_engine::outcome(&s).unwrap();
        assert_eq!(
            serde_json::to_value(o).unwrap(),
            json!({"condition": "turn_limit", "key": null, "ranks": [1, 1]})
        );
    }
}

/// Whether the player to move wins Nim from this state, by search over the
/// engine's own legal actions and outcomes.
fn wins(s: &State, memo: &mut BTreeMap<(Vec<usize>, u32), bool>) -> bool {
    let key = (
        ["left", "middle", "right"]
            .iter()
            .map(|h| {
                s.zone_ids("heap", Some(&ArgValue::Name((*h).into())))
                    .unwrap()
                    .len()
            })
            .collect(),
        s.current_player(),
    );
    if let Some(v) = memo.get(&key) {
        return *v;
    }
    let me = s.current_player();
    let mut result = false;
    for a in legal(s) {
        let next = rs_engine::apply(s, &a).unwrap();
        let good = match rs_engine::outcome(&next) {
            Some(o) => o.ranks[(me - 1) as usize] == 1,
            None => !wins(&next, memo),
        };
        if good {
            result = true;
            break;
        }
    }
    memo.insert(key, result);
    result
}

// US-106 E-1 (games/nim/nim.rsm, goal `first_player_wins`): 3-4-5 with at
// most 3 per turn is a first-player win; 1-2-3 is a second-player win
// (Grundy values n mod 4: 1 xor 2 xor 3 == 0).
#[test]
fn nim_3_4_5_is_a_first_player_win() {
    let mut memo = BTreeMap::new();
    assert!(wins(&start(&nim(), 2, 0), &mut memo));
    let small = overrides(&[
        ("left_size", ParamValue::Int(1)),
        ("middle_size", ParamValue::Int(2)),
        ("right_size", ParamValue::Int(3)),
    ]);
    let s = rs_engine::new_game(&nim(), 2, 0, &small).unwrap();
    assert!(!wins(&s, &mut BTreeMap::new()));
}

// US-106 E-1 (section 10.6): whoever takes the last stone wins; the
// outcome names the condition and gives rank 1 to the winner.
#[test]
fn nim_ends_with_the_last_stone() {
    let mut s = start(&nim(), 2, 0);
    for t in [
        take("left", 3),
        take("middle", 3),
        take("middle", 1),
        take("right", 3),
        take("right", 2),
    ] {
        assert!(!rs_engine::is_terminal(&s));
        s = rs_engine::apply(&s, &find(&s, &t)).unwrap();
    }
    assert!(rs_engine::is_terminal(&s));
    assert_eq!(
        serde_json::to_value(rs_engine::outcome(&s)).unwrap(),
        json!({"condition": "last_stone_taken", "key": null, "ranks": [1, 2]})
    );
    assert_eq!(s.turns(), 5);
}

// US-106 E-1 (sections 10.2, 7.2, 7.3): the player count and the overrides
// are checked; an override changes the domains of action parameters.
#[test]
fn new_game_checks_player_count_and_overrides() {
    let code = |players, o: &BTreeMap<String, ParamValue>| {
        rs_engine::new_game(&nim(), players, 0, o).unwrap_err().code
    };
    assert_eq!(code(3, &none()), ErrorCode::E2037);
    assert_eq!(code(1, &none()), ErrorCode::E2037);
    assert_eq!(
        code(2, &overrides(&[("max_takes", ParamValue::Int(2))])),
        ErrorCode::E2035
    );
    assert_eq!(
        code(2, &overrides(&[("max_take", ParamValue::Int(21))])),
        ErrorCode::E2036
    );
    assert_eq!(
        code(2, &overrides(&[("max_take", ParamValue::Bool(true))])),
        ErrorCode::E2036
    );
    let e = rs_engine::new_game(&nim(), 3, 9, &none()).unwrap_err();
    assert_eq!(
        e.operation,
        Operation::NewGame {
            player_count: 3,
            seed: 9
        }
    );
    let s = rs_engine::new_game(
        &nim(),
        2,
        0,
        &overrides(&[("max_take", ParamValue::Int(4))]),
    )
    .unwrap();
    assert_eq!(legal(&s).len(), 3 + 4 + 4);
    assert_eq!(
        s.params(),
        [
            ("left_size".to_owned(), ParamValue::Int(3)),
            ("middle_size".to_owned(), ParamValue::Int(4)),
            ("right_size".to_owned(), ParamValue::Int(5)),
            ("max_take".to_owned(), ParamValue::Int(4)),
        ]
    );
}

// US-106 E-1 (sections 10.4, 12.1): `apply` rejects an action after the
// end (E3008), a malformed action (E3012) and an action that is not legal
// (E3007), with the action and the state in the error.
#[test]
fn apply_rejects_bad_actions() {
    let s = start(&nim(), 2, 0);
    let code = |a: &Action| rs_engine::apply(&s, a).unwrap_err().code;
    let take = |which: &str, amount: i64| {
        Action::new(1, "take")
            .arg("which", ArgValue::Name(which.into()))
            .arg("amount", ArgValue::Int(amount))
    };
    assert_eq!(code(&Action::new(1, "give")), ErrorCode::E3012);
    assert_eq!(code(&Action::new(1, "take")), ErrorCode::E3012);
    assert_eq!(
        code(&take("left", 1).arg("extra", ArgValue::Int(1))),
        ErrorCode::E3012
    );
    assert_eq!(code(&take("centre", 1)), ErrorCode::E3012);
    assert_eq!(
        code(&take("left", 4)),
        ErrorCode::E3012,
        "outside `int 1 to max_take`"
    );
    assert_eq!(code(&take("left", 0)), ErrorCode::E3012);
    assert_eq!(
        code(
            &Action::new(1, "take")
                .arg("which", ArgValue::Int(1))
                .arg("amount", ArgValue::Int(1))
        ),
        ErrorCode::E3012
    );
    let mut wrong_seat = take("left", 1);
    wrong_seat.player = 3;
    assert_eq!(
        code(&wrong_seat),
        ErrorCode::E3007,
        "a seat outside the game: illegal (section 12.1)"
    );
    wrong_seat.player = 2;
    assert_eq!(
        code(&wrong_seat),
        ErrorCode::E3007,
        "seat 2 is not the current player"
    );
    let s2 = rs_engine::apply(&s, &take("left", 3)).unwrap();
    let mut again = take("left", 1);
    again.player = 2;
    let e = rs_engine::apply(&s2, &again).unwrap_err();
    assert_eq!(
        e.code,
        ErrorCode::E3007,
        "`require` is false: the left heap is empty"
    );
    assert_eq!(e.operation, Operation::Apply);
    assert_eq!(e.action.as_ref(), Some(&again));
    assert_eq!(e.state.as_ref(), Some(&s2));
    assert!(e.to_string().starts_with("E3007: "), "{e}");
    // The keys of `args` may come in any order.
    let swapped = Action::new(1, "take")
        .arg("amount", ArgValue::Int(2))
        .arg("which", ArgValue::Name("left".into()));
    assert!(rs_engine::apply(&s, &swapped).is_ok());
    assert!(swapped.same_as(&take("left", 2)));
    assert_eq!(
        swapped,
        take("left", 2),
        "the order of `args` does not matter"
    );
    let end = play(s, |_| 0, 100);
    assert_eq!(
        rs_engine::apply(&end, &take("left", 1)).unwrap_err().code,
        ErrorCode::E3008
    );
}

// US-106 E-1 (section 12.1): the JSON and text forms of actions.
#[test]
fn actions_as_data() {
    let a = Action::new(1, "take")
        .arg("which", ArgValue::Name("left".into()))
        .arg("amount", ArgValue::Int(2));
    let text = r#"{"player":1,"action":"take","args":{"which":"left","amount":2}}"#;
    assert_eq!(serde_json::to_string(&a).unwrap(), text);
    assert_eq!(serde_json::from_str::<Action>(text).unwrap(), a);
    assert_eq!(a.to_string(), "take(which: left, amount: 2)");
    assert_eq!(a.log_line(), "seat 1: take(which: left, amount: 2)");
    let flip = Action::new(2, "flip");
    assert_eq!(
        serde_json::to_string(&flip).unwrap(),
        r#"{"player":2,"action":"flip","args":{}}"#
    );
    assert_eq!(flip.to_string(), "flip");
    let other = r#"{"args":{"amount":2,"which":"left"},"action":"take","player":1}"#;
    assert!(serde_json::from_str::<Action>(other).unwrap().same_as(&a));
    assert!(
        serde_json::from_str::<Action>(r#"{"player":1,"action":"t","args":{"a":1,"a":2}}"#)
            .is_err()
    );
    let cell = Action::new(1, "place")
        .arg("at", ArgValue::Cell { x: 3, y: 1 })
        .arg("open", ArgValue::Bool(true));
    let json = serde_json::to_string(&cell).unwrap();
    assert_eq!(
        json,
        r#"{"player":1,"action":"place","args":{"at":{"x":3,"y":1},"open":true}}"#
    );
    assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), cell);
    assert_eq!(cell.to_string(), "place(at: (3, 1), open: true)");
}

// US-106 E-1 E-5 (sections 10.7, 12.2): Nim after setup seen by seat 1, as
// in the example of section 12.2.
#[test]
fn nim_observation_follows_section_12_2() {
    let s = start(&nim(), 2, 0);
    let o = serde_json::to_value(rs_engine::observation(&s, 1)).unwrap();
    let stones = |n| vec![json!({"kind": "stone", "fields": {}}); n];
    assert_eq!(
        o,
        json!({
            "player": 1,
            "player_count": 2,
            "current_player": 1,
            "step": "main",
            "turns": 0,
            "params": {"left_size": 3, "middle_size": 4, "right_size": 5, "max_take": 3},
            "zones": [
                {"zone": "supply", "key": null, "count": 0, "components": []},
                {"zone": "heap", "key": "left", "count": 3, "components": stones(3)},
                {"zone": "heap", "key": "middle", "count": 4, "components": stones(4)},
                {"zone": "heap", "key": "right", "count": 5, "components": stones(5)},
                {"zone": "taken", "key": null, "count": 0, "components": []}
            ],
            "counters": [],
            "outcome": null
        })
    );
    // Key order of section 12.2.
    let text = serde_json::to_string(&rs_engine::observation(&s, 1)).unwrap();
    assert!(text.starts_with(r#"{"player":1,"player_count":2,"current_player":1,"step":"main","turns":0,"params":{"left_size":3,"#), "{text}");
}

// US-106 E-5 (sections 10.7, 12.2): War's piles are hidden from everyone,
// its battle zones are public; observations show faces, never ids, and two
// games that differ only in hidden order look the same.
#[test]
fn war_observation_hides_the_piles() {
    let s = start(&war(), 2, 42);
    let o = rs_engine::observation(&s, 1);
    let pile2 = o
        .zones
        .iter()
        .find(|z| z.zone == "pile" && z.key == Some(ArgValue::Int(2)))
        .unwrap();
    assert_eq!(
        serde_json::to_value(pile2).unwrap(),
        json!({"zone": "pile", "key": 2, "count": 26, "components": null})
    );
    let pile1 = o
        .zones
        .iter()
        .find(|z| z.zone == "pile" && z.key == Some(ArgValue::Int(1)))
        .unwrap();
    assert_eq!(pile1.components, None, "hidden even from the owner");
    assert_eq!(
        rs_engine::observation(&s, 1),
        rs_engine::observation(&start(&war(), 2, 7), 1)
    );
    let s = rs_engine::apply(&s, &Action::new(1, "flip")).unwrap();
    let o = rs_engine::observation(&s, 2);
    assert_eq!(o.player, 2);
    assert_eq!((o.current_player, o.turns), (2, 1));
    let names: Vec<(&str, Option<&ArgValue>)> = o
        .zones
        .iter()
        .map(|z| (z.zone.as_str(), z.key.as_ref()))
        .collect();
    assert_eq!(
        names.len(),
        5,
        "box, pile(1), pile(2), battle(1), battle(2): {names:?}"
    );
    for z in o.zones.iter().filter(|z| z.zone == "battle") {
        assert_eq!(
            z.components.as_ref().map(Vec::len),
            Some(0),
            "the cards went to a pile"
        );
    }
}

// US-106 E-1 (section 7.13): invariants hold in the corpus games, also
// along a whole game.
#[test]
fn invariants_hold_in_nim_and_war() {
    let s = start(&nim(), 2, 3);
    assert_eq!(
        rs_engine::check_invariants(&s).unwrap(),
        Vec::<String>::new()
    );
    let mut s = start(&war(), 2, 1);
    while !rs_engine::is_terminal(&s) {
        assert_eq!(
            rs_engine::check_invariants(&s).unwrap(),
            Vec::<String>::new()
        );
        s = rs_engine::apply(&s, &Action::new(s.current_player(), "flip")).unwrap();
    }
    assert_eq!(nim().invariant_names(), ["supply_empty_after_setup"]);
}

// US-106 N-1: the same seed and actions give the same states; another seed
// gives another game.
#[test]
fn games_are_reproducible() {
    let run = |seed| {
        let mut bot = Rng::stream(seed, 1);
        play(
            start(&nim(), 2, seed),
            move |n| bot.uniform(n as u64).unwrap() as usize,
            100,
        )
        .snapshot()
    };
    assert_eq!(run(5), run(5));
    let war_a = play(start(&war(), 2, 3), |_| 0, 50).snapshot();
    let war_b = play(start(&war(), 2, 3), |_| 0, 50).snapshot();
    assert_eq!(war_a, war_b);
    assert_ne!(war_a, play(start(&war(), 2, 4), |_| 0, 50).snapshot());
}

/// Names declared by the games of the corpus (without the predeclared
/// ones and very short ones).
fn corpus_names() -> Vec<String> {
    let mut names = Vec::new();
    for path in ["games/nim/nim.rsm", "games/war/war.rsm"] {
        let p = rs_dsl::parse(&common::read(path)).unwrap();
        let v = serde_json::to_value(&p).unwrap();
        collect_names(&v, &mut names);
        names.push(p.game.map(|g| g.name).unwrap_or_default());
    }
    names.sort();
    names.dedup();
    names
}

/// Declarations that introduce a name (section 6.1).
const DECLARATIONS: [&str; 13] = [
    "param",
    "enum",
    "token",
    "card",
    "counter",
    "zone",
    "step",
    "action",
    "trigger",
    "condition",
    "invariant",
    "goal",
    "graph",
];

fn collect_names(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            let declares = m
                .get("node")
                .and_then(|n| n.as_str())
                .is_some_and(|n| DECLARATIONS.contains(&n));
            if declares {
                if let Some(s) = m.get("name").and_then(|x| x.as_str()) {
                    out.push(s.to_owned());
                }
                if let Some(a) = m.get("values").and_then(|x| x.as_array()) {
                    out.extend(a.iter().filter_map(|s| s.as_str().map(str::to_owned)));
                }
                for list in ["fields", "params"] {
                    if let Some(a) = m.get(list).and_then(|x| x.as_array()) {
                        out.extend(
                            a.iter()
                                .filter_map(|f| f["name"].as_str().map(str::to_owned)),
                        );
                    }
                }
            }
            for x in m.values() {
                collect_names(x, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_names(x, out)),
        _ => {}
    }
}

// US-106 E-7: the engine contains no game. No string literal of its
// sources is a name the corpus games declare (`take`, `heap_name`,
// `playing_card`, `pile`, ...): everything comes from the AST.
#[test]
fn engine_sources_name_no_game() {
    let names = corpus_names();
    assert!(names.iter().any(|n| n == "playing_card") && names.iter().any(|n| n == "heap_name"));
    let src = common::repo_root().join("crates/rs-engine/src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        // Code only: doc comments quote the JSON examples of the spec.
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for name in &names {
            if code.contains(&format!("\"{name}\"")) {
                found.push(format!("{}: \"{name}\"", path.display()));
            }
        }
    }
    assert!(found.is_empty(), "game names in the engine: {found:?}");
}
