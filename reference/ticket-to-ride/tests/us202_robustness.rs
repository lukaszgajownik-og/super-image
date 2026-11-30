//! US-202 N-8 D-8: hostile action JSON and extreme parameters. Every bad
//! input is an error with a kind, a stable code and a message, never a
//! panic, and never a state change. Spec 12.1: wrong name, missing or extra
//! argument, wrong type or a value outside the parameter's domain is
//! malformed (`E3012`); a well-formed action that is not legal here is
//! `E3007`.

use proptest::prelude::*;
use rs_reference_ttr::{
    Action, ActionKind, Color, ErrorKind, Game, MAX_PLAYERS, MIN_PLAYERS, Params, Route, new_game,
};
use serde_json::{Value, json};

fn game_in_main() -> Game {
    // n = 2, seed 42: two opening turns, then seat 1 in `main` (contract 5.1).
    let mut g = new_game(2, 42, Params::default()).expect("new game");
    for _ in 0..2 {
        let a = g.legal_actions()[0];
        g.apply_in_place(&a).expect("opening");
    }
    assert_eq!(g.step().name(), "main");
    g
}

fn malformed(text: &str) {
    match Action::from_json_str(text) {
        Ok(a) => panic!("accepted malformed action {text:?} as {}", a.log_line()),
        Err(e) => {
            assert_eq!(e.kind(), ErrorKind::MalformedAction, "{text:?}: {e}");
            assert_eq!(e.code(), "E3012", "{text:?}");
            assert!(!e.message().is_empty(), "{text:?}: empty message");
        }
    }
}

// US-202 N-8: syntax errors and wrong top-level shapes.
#[test]
fn us202_n8_not_an_action() {
    for text in [
        "",
        " ",
        "null",
        "true",
        "0",
        "\"draw_from_deck\"",
        "[]",
        "[1, \"pass\", {}]",
        "{}",
        "{",
        "}",
        "{\"player\": 1, \"action\": \"pass\", \"args\": {}",
        "{\"player\": 1, \"action\": \"pass\", \"args\": {}} trailing",
        "{\"player\": 1, \"action\": \"pass\", \"args\": {},}",
        "{player: 1, action: pass, args: {}}",
        "{'player': 1, 'action': 'pass', 'args': {}}",
        "\u{feff}{\"player\": 1, \"action\": \"pass\", \"args\": {}}",
        "{\"player\": 1, \"action\": \"pass\", \"args\": {}}\u{0}",
    ] {
        malformed(text);
    }
}

// US-202 N-8: the `player` field.
#[test]
fn us202_n8_bad_player_field() {
    for player in [
        "null",
        "\"1\"",
        "1.0",
        "1.5",
        "-1",
        "true",
        "[1]",
        "{}",
        "1e400",
        "18446744073709551616",
        "99999999999999999999999999999999",
    ] {
        malformed(&format!(
            "{{\"player\": {player}, \"action\": \"pass\", \"args\": {{}}}}"
        ));
    }
    malformed("{\"action\": \"pass\", \"args\": {}}");
}

// US-202 N-8: seats outside 1..=n are never playable. Parsing may accept a
// number (the parser does not know n), applying must refuse it cleanly.
#[test]
fn us202_n8_seat_out_of_range() {
    let g = game_in_main();
    for player in [
        0u64,
        3,
        5,
        6,
        u64::from(u32::MAX),
        u64::from(u32::MAX) + 1,
        u64::MAX,
    ] {
        let text =
            format!("{{\"player\": {player}, \"action\": \"draw_from_deck\", \"args\": {{}}}}");
        match Action::from_json_str(&text) {
            Err(e) => assert_eq!(e.kind(), ErrorKind::MalformedAction, "{text}: {e}"),
            Ok(a) => {
                let mut copy = g.clone();
                let e = copy.apply_in_place(&a).expect_err("another seat");
                assert!(
                    matches!(
                        e.kind(),
                        ErrorKind::NotCurrentPlayer | ErrorKind::MalformedAction
                    ),
                    "{text}: {e:?}"
                );
                assert_eq!(copy, g, "{text}: state changed");
                assert!(!g.is_legal(&a));
            }
        }
    }
}

// US-202 N-8 spec 12.1: action names and arguments.
#[test]
fn us202_n8_bad_names_and_arguments() {
    let cases: &[Value] = &[
        json!({"player": 1, "action": "Pass", "args": {}}),
        json!({"player": 1, "action": "pass ", "args": {}}),
        json!({"player": 1, "action": "", "args": {}}),
        json!({"player": 1, "action": "draw", "args": {}}),
        json!({"player": 1, "action": "draw_card", "args": {"card": "red"}}),
        json!({"player": 1, "action": 7, "args": {}}),
        json!({"player": 1, "action": null, "args": {}}),
        json!({"player": 1, "args": {}}),
        // args
        json!({"player": 1, "action": "pass"}),
        json!({"player": 1, "action": "pass", "args": null}),
        json!({"player": 1, "action": "pass", "args": []}),
        json!({"player": 1, "action": "pass", "args": "x"}),
        json!({"player": 1, "action": "pass", "args": {"x": 1}}),
        json!({"player": 1, "action": "draw_from_deck", "args": {"face": "red"}}),
        // draw_face_up
        json!({"player": 1, "action": "draw_face_up", "args": {}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"card": "red"}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": "purple"}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": "Red"}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": "rainbow"}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": 0}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": null}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": ["red"]}}),
        json!({"player": 1, "action": "draw_face_up", "args": {"face": "red", "extra": 1}}),
        // claim_route
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_charleston", "face": "red"}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_charleston", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"face": "red", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta", "face": "red", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_charleston_2", "face": "red", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "charleston_atlanta", "face": "red", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": 0, "x": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": 0, "face": "red", "locomotives": 0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": 7}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": -1}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": 1.0}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": "1"}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": true}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": u64::MAX}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": 4_294_967_296_u64}}),
        json!({"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "red", "locomotives": i64::MIN}}),
        // keep_tickets
        json!({"player": 1, "action": "keep_tickets", "args": {"keep_1": true, "keep_2": true}}),
        json!({"player": 1, "action": "keep_tickets", "args": {"keep_1": 1, "keep_2": 1, "keep_3": 0}}),
        json!({"player": 1, "action": "keep_tickets", "args": {"keep_1": "true", "keep_2": true, "keep_3": true}}),
        json!({"player": 1, "action": "keep_tickets", "args": {"keep_1": true, "keep_2": true, "keep_3": true, "keep_4": true}}),
        json!({"player": 1, "action": "keep_tickets", "args": {"keep_1": null, "keep_2": true, "keep_3": true}}),
    ];
    for v in cases {
        let text = v.to_string();
        malformed(&text);
        assert!(Action::from_json(v).is_err(), "from_json accepted {text}");
    }
}

// US-202 N-8: hostile sizes: deep nesting, huge strings, many keys.
#[test]
fn us202_n8_hostile_sizes() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    malformed(&deep);
    let deep_obj = format!("{}1{}", "{\"a\":".repeat(50_000), "}".repeat(50_000));
    malformed(&deep_obj);
    let deep_args = format!(
        "{{\"player\": 1, \"action\": \"pass\", \"args\": {}{}}}",
        "{\"x\":".repeat(20_000),
        "}".repeat(20_000)
    );
    malformed(&deep_args);
    let long_name = "a".repeat(1 << 20);
    malformed(&format!(
        "{{\"player\": 1, \"action\": \"{long_name}\", \"args\": {{}}}}"
    ));
    malformed(&format!(
        "{{\"player\": 1, \"action\": \"draw_face_up\", \"args\": {{\"face\": \"{long_name}\"}}}}"
    ));
    let many: String = (0..10_000).map(|i| format!("\"k{i}\": {i},")).collect();
    malformed(&format!(
        "{{{many} \"player\": 1, \"action\": \"pass\", \"args\": {{}}}}"
    ));
    let big_number = "9".repeat(10_000);
    malformed(&format!(
        "{{\"player\": {big_number}, \"action\": \"pass\", \"args\": {{}}}}"
    ));
}

// US-202 spec 12.1, orchestrator point 7: `gray` is in the `face` domain, so it parses
// (well formed) and is never legal (E3007), unlike a value outside it.
#[test]
fn us202_gray_is_well_formed_but_never_legal() {
    let g = game_in_main();
    let seat = g.current_player();
    let route = Route::from_name("atlanta_charleston").expect("route");
    for v in [
        json!({"player": seat, "action": "draw_face_up", "args": {"face": "gray"}}),
        json!({"player": seat, "action": "claim_route", "args": {"route": "atlanta_charleston", "face": "gray", "locomotives": 0}}),
        json!({"player": seat, "action": "claim_route", "args": {"route": "atlanta_charleston", "face": "gray", "locomotives": 1}}),
    ] {
        let a = Action::from_json(&v).unwrap_or_else(|e| panic!("{v}: gray must parse: {e}"));
        let mut copy = g.clone();
        let e = copy.apply_in_place(&a).expect_err("gray is never legal");
        assert_eq!(e.kind(), ErrorKind::IllegalAction, "{v}");
        assert_eq!(e.code(), "E3007");
        assert_eq!(copy, g);
    }
    let a = Action::new(
        seat,
        ActionKind::ClaimRoute {
            route,
            face: Color::Gray,
            locomotives: 2,
        },
    );
    assert!(!g.is_legal(&a));
}

// US-202 spec 12.1: a typed `Action` whose `locomotives` is outside
// `int 0 to 6` is malformed (E3012): the range is part of the type.
#[test]
fn us202_locomotives_out_of_type_range_is_malformed() {
    let g = game_in_main();
    let seat = g.current_player();
    let route = Route::from_name("atlanta_miami").expect("route");
    for k in [7, 8, 100, u32::MAX] {
        let a = Action::new(
            seat,
            ActionKind::ClaimRoute {
                route,
                face: Color::Locomotive,
                locomotives: k,
            },
        );
        assert!(!g.is_legal(&a), "{k}");
        let mut copy = g.clone();
        let e = copy.apply_in_place(&a).expect_err("out of range");
        assert_eq!(copy, g, "{k}: state changed");
        // The JSON of such an action is rejected as malformed.
        let parsed = Action::from_json_str(&a.to_json_string());
        assert_eq!(
            parsed.map_err(|e| e.kind()),
            Err(ErrorKind::MalformedAction),
            "{k}"
        );
        // The typed API must classify it the same way (spec 12.1: E3012,
        // not E3007), or the engine and the reference report different
        // codes for the same action in the differential test.
        assert_eq!(e.kind(), ErrorKind::MalformedAction, "locomotives {k}: {e}");
    }
}

// US-202 spec 12.1: JSON round trip, key order free, canonical text.
#[test]
fn us202_action_json_round_trip() {
    let mut g = new_game(4, 7, Params::default()).expect("new game");
    let mut seen = 0;
    while !g.is_terminal() && seen < 20_000 {
        let legal = g.legal_actions();
        for a in &legal {
            let text = a.to_json_string();
            let back = Action::from_json_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(&back, a, "{text}");
            assert_eq!(Action::from_json(&a.to_json()).as_ref(), Ok(a));
            // Keys in another order, extra whitespace.
            let v: Value = serde_json::from_str(&text).expect("json");
            let shuffled = format!(
                "{{ \"args\" : {} ,\n\t\"action\":{}, \"player\" :{} }}",
                v["args"], v["action"], v["player"]
            );
            assert_eq!(
                Action::from_json_str(&shuffled).as_ref(),
                Ok(a),
                "{shuffled}"
            );
            assert_eq!(a.log_line(), format!("seat {}: {}", a.player, a.text()));
            assert!(!format!("{a}").is_empty());
            seen += 1;
        }
        let a = legal[legal.len() / 2];
        g.apply_in_place(&a).expect("apply");
    }
    assert!(seen > 1000, "{seen}");
    // Exact forms from contract 3.7.
    let a = Action::from_json_str(
        r#"{"player": 2, "action": "claim_route", "args": {"route": "boston_new_york_2", "face": "yellow", "locomotives": 0}}"#,
    )
    .expect("contract example");
    assert_eq!(
        a.text(),
        "claim_route(route: boston_new_york_2, face: yellow, locomotives: 0)"
    );
    let canonical = a.to_json_string();
    let v: Value = serde_json::from_str(&canonical).expect("json");
    assert_eq!(
        v,
        json!({"player": 2, "action": "claim_route", "args": {"route": "boston_new_york_2", "face": "yellow", "locomotives": 0}})
    );
    // Keys in the order of spec 12.1 and of the parameters.
    let pos = |k: &str| canonical.find(k).unwrap_or(usize::MAX);
    assert!(
        pos("\"player\"") < pos("\"action\"") && pos("\"action\"") < pos("\"args\""),
        "{canonical}"
    );
    assert!(
        pos("\"route\"") < pos("\"face\"") && pos("\"face\"") < pos("\"locomotives\""),
        "{canonical}"
    );
}

// US-202 N-8: random bytes and random JSON never panic.
proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn us202_n8_random_text_never_panics(text in ".{0,200}") {
        let _ = Action::from_json_str(&text);
    }

    #[test]
    fn us202_n8_random_action_like_json(
        player in prop_oneof![Just(json!(1)), Just(json!(2)), any::<i64>().prop_map(|v| json!(v)), Just(json!("1")), Just(json!(null))],
        name in prop_oneof![
            Just("draw_face_up"), Just("draw_from_deck"), Just("claim_route"),
            Just("draw_tickets"), Just("keep_tickets"), Just("pass"), Just("nope")
        ],
        keys in proptest::collection::vec(prop_oneof![
            Just("face"), Just("route"), Just("locomotives"), Just("keep_1"),
            Just("keep_2"), Just("keep_3"), Just("card"), Just("x")
        ], 0..5),
        values in proptest::collection::vec(prop_oneof![
            Just(json!("red")), Just(json!("gray")), Just(json!("locomotive")),
            Just(json!("atlanta_miami")), Just(json!("seattle_vancouver_2")),
            any::<i64>().prop_map(|v| json!(v)), (0i64..8).prop_map(|v| json!(v)),
            any::<bool>().prop_map(|v| json!(v)), Just(json!(null)), Just(json!(1.5))
        ], 0..5),
    ) {
        let mut args = serde_json::Map::new();
        for (k, v) in keys.iter().zip(values.iter()) {
            args.insert((*k).to_owned(), v.clone());
        }
        let v = json!({"player": player, "action": name, "args": Value::Object(args)});
        let g = game_in_main();
        if let Ok(a) = Action::from_json(&v) {
            // Whatever parses round-trips and applies or fails cleanly.
            let back = Action::from_json_str(&a.to_json_string());
            prop_assert_eq!(back.as_ref(), Ok(&a));
            let mut copy = g.clone();
            match copy.apply_in_place(&a) {
                Ok(()) => prop_assert!(g.is_legal(&a)),
                Err(e) => {
                    prop_assert_eq!(&copy, &g);
                    prop_assert!(!g.is_legal(&a));
                    prop_assert!(!e.code().is_empty());
                }
            }
        }
    }
}

// US-202 N-8 D-8: player counts and parameters at and beyond their limits.
#[test]
fn us202_extreme_parameters() {
    for n in [0, 1, MAX_PLAYERS + 1, 6, 100, u32::MAX] {
        let e = new_game(n, 0, Params::default()).expect_err("player count");
        assert_eq!(e.kind(), ErrorKind::PlayerCount, "{n}");
        assert!(!e.message().is_empty());
    }
    for n in MIN_PLAYERS..=MAX_PLAYERS {
        for seed in [0, 1, u64::MAX, u64::MAX - 1, 0x8000_0000_0000_0000] {
            new_game(n, seed, Params::default()).expect("valid game");
        }
    }
    let d = Params::default();
    assert_eq!(
        (d.max_turns, d.cards_per_draw),
        (1000, 2),
        "defaults (3.8, orchestrator points 1 and 8)"
    );
    assert_eq!(Params::NAMES, ["max_turns", "cards_per_draw"]);
    // Out of range through `set` (D-8 overrides by name).
    for (name, value) in [
        ("max_turns", 0),
        ("max_turns", -1),
        ("max_turns", 100_001),
        ("max_turns", i64::MAX),
        ("max_turns", i64::MIN),
        ("max_turns", i64::from(u32::MAX) + 1),
        ("cards_per_draw", 0),
        ("cards_per_draw", -2),
        ("cards_per_draw", i64::MAX),
        ("cards_per_draw", i64::from(u32::MAX) + 2),
        ("unknown", 1),
        ("", 1),
        ("MAX_TURNS", 10),
        ("max_turns ", 10),
    ] {
        let mut p = Params::default();
        let e = p.set(name, value).expect_err("out of range");
        assert_eq!(e.kind(), ErrorKind::Param, "{name} = {value}");
        assert_eq!(
            p,
            Params::default(),
            "{name} = {value}: failed set changed params"
        );
    }
    // Out of range directly in the struct.
    for (mt, cpd) in [
        (0, 2),
        (100_001, 2),
        (u32::MAX, 2),
        (1000, 0),
        (1000, u32::MAX),
    ] {
        let p = Params {
            max_turns: mt,
            cards_per_draw: cpd,
        };
        assert!(p.validate().is_err(), "{mt} {cpd}");
        let e = new_game(2, 1, p).expect_err("bad params");
        assert_eq!(e.kind(), ErrorKind::Param, "{mt} {cpd}");
    }
    // Limits are inclusive.
    for (mt, cpd) in [(1, 1), (100_000, 2), (1000, 5)] {
        let mut p = Params::default();
        p.set("max_turns", mt).expect("max_turns");
        p.set("cards_per_draw", cpd).expect("cards_per_draw");
        let mut g = new_game(5, 9, p).expect("valid");
        while !g.is_terminal() {
            let a = g.legal_actions()[0];
            g.apply_in_place(&a).expect("apply");
        }
        assert!(g.turns() <= mt as u32);
    }
}

// US-202 U-7 3.8: max_turns = 1 ends the game after the first opening turn;
// the other seats keep their pending tickets and are scored without them.
#[test]
fn us202_max_turns_one_ends_in_the_opening() {
    for n in 2..=5 {
        let mut p = Params::default();
        p.set("max_turns", 1).expect("max_turns");
        let mut g = new_game(n, 3, p).expect("game");
        let a = *g.legal_actions().last().expect("keep all");
        g.apply_in_place(&a).expect("apply");
        assert!(g.is_terminal(), "n = {n}");
        let o = g.outcome().expect("outcome");
        assert_eq!(o.condition.name(), "turn_limit");
        assert_eq!(g.turns(), 1);
        assert_eq!(g.tickets(1).map(|t| t.len()), Some(3));
        for s in 2..=n {
            assert_eq!(g.pending(s).map(|t| t.len()), Some(3), "seat {s}");
            assert_eq!(g.tickets(s).map(|t| t.len()), Some(0));
            assert_eq!(g.score(s), Some(0), "seat {s} has no ticket and no route");
        }
        let fin = g.final_snapshot().expect("final");
        let s1 = fin.players[0].score;
        let lost: i32 = g.tickets(1).expect("t").iter().map(|t| t.points()).sum();
        assert_eq!(s1, -lost, "seat 1 loses all three tickets");
        assert_eq!(o.ranks[0], n, "seat 1 is last");
        assert!(o.ranks[1..].iter().all(|&r| r == 1));
        let e = g
            .apply(&Action::new(2, ActionKind::Pass))
            .expect_err("over");
        assert_eq!(e.kind(), ErrorKind::GameOver);
    }
}
