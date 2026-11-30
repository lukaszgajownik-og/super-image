//! Actions as data (spec 12.1) and errors of `apply`.

use rs_reference_ttr::driver::{Driver, play};
use rs_reference_ttr::{Action, ActionKind, Color, ErrorKind, Params, Route, new_game};

fn claim(player: u32, route: &str, face: Color, locomotives: u32) -> Action {
    Action::new(
        player,
        ActionKind::ClaimRoute {
            route: Route::from_name(route).expect("route"),
            face,
            locomotives,
        },
    )
}

// US-202: JSON of spec 12.1, the example of contract 3.7, key order of the
// spec and the canonical text form.
#[test]
fn us202_action_json_and_text_forms() {
    let a = claim(2, "boston_new_york_2", Color::Yellow, 0);
    assert_eq!(
        a.to_json_string(),
        r#"{"player": 2, "action": "claim_route", "args": {"route": "boston_new_york_2", "face": "yellow", "locomotives": 0}}"#
    );
    assert_eq!(
        a.text(),
        "claim_route(route: boston_new_york_2, face: yellow, locomotives: 0)"
    );
    assert_eq!(a.to_string(), a.text());
    assert_eq!(
        a.log_line(),
        "seat 2: claim_route(route: boston_new_york_2, face: yellow, locomotives: 0)"
    );

    let cases = [
        (
            Action::new(1, ActionKind::DrawFromDeck),
            r#"{"player": 1, "action": "draw_from_deck", "args": {}}"#,
            "draw_from_deck",
        ),
        (
            Action::new(
                3,
                ActionKind::DrawFaceUp {
                    face: Color::Locomotive,
                },
            ),
            r#"{"player": 3, "action": "draw_face_up", "args": {"face": "locomotive"}}"#,
            "draw_face_up(face: locomotive)",
        ),
        (
            Action::new(4, ActionKind::DrawTickets),
            r#"{"player": 4, "action": "draw_tickets", "args": {}}"#,
            "draw_tickets",
        ),
        (
            Action::new(
                5,
                ActionKind::KeepTickets {
                    keep_1: true,
                    keep_2: false,
                    keep_3: true,
                },
            ),
            r#"{"player": 5, "action": "keep_tickets", "args": {"keep_1": true, "keep_2": false, "keep_3": true}}"#,
            "keep_tickets(keep_1: true, keep_2: false, keep_3: true)",
        ),
        (
            Action::new(1, ActionKind::Pass),
            r#"{"player": 1, "action": "pass", "args": {}}"#,
            "pass",
        ),
    ];
    for (action, json, text) in cases {
        assert_eq!(action.to_json_string(), json);
        assert_eq!(action.text(), text);
        assert_eq!(Action::from_json_str(json), Ok(action));
        assert_eq!(Action::from_json(&action.to_json()), Ok(action));
    }
}

// US-202: key order does not matter when reading (spec 12).
#[test]
fn us202_action_json_key_order_is_free() {
    let json = r#"{"args": {"locomotives": 2, "face": "locomotive", "route": "atlanta_miami"}, "action": "claim_route", "player": 1}"#;
    assert_eq!(
        Action::from_json_str(json),
        Ok(claim(1, "atlanta_miami", Color::Locomotive, 2))
    );
}

// US-202: malformed actions are `E3012` (spec 12.1).
#[test]
fn us202_malformed_actions_are_e3012() {
    let bad = [
        "not json",
        "[]",
        r#"{"player": 1, "action": "fly", "args": {}}"#,
        r#"{"player": "1", "action": "pass", "args": {}}"#,
        r#"{"player": 1, "action": "pass"}"#,
        r#"{"player": 1, "action": "pass", "args": {}, "extra": 1}"#,
        r#"{"player": 1, "action": "pass", "args": {"x": 1}}"#,
        r#"{"player": 1, "action": "draw_face_up", "args": {}}"#,
        r#"{"player": 1, "action": "draw_face_up", "args": {"face": "purple"}}"#,
        r#"{"player": 1, "action": "draw_face_up", "args": {"face": 3}}"#,
        r#"{"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "blue", "locomotives": 7}}"#,
        r#"{"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "blue", "locomotives": -1}}"#,
        r#"{"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "blue", "locomotives": 1.5}}"#,
        r#"{"player": 1, "action": "claim_route", "args": {"route": "atlanta", "face": "blue", "locomotives": 0}}"#,
        r#"{"player": 1, "action": "claim_route", "args": {"route": "atlanta_miami", "face": "blue"}}"#,
        r#"{"player": 1, "action": "keep_tickets", "args": {"keep_1": true, "keep_2": 1, "keep_3": true}}"#,
        r#"{"player": 1, "action": "keep_tickets", "args": {"keep_1": true, "keep_2": true}}"#,
    ];
    for text in bad {
        let err = Action::from_json_str(text).expect_err(text);
        assert_eq!(err.kind(), ErrorKind::MalformedAction, "{text}");
        assert_eq!(err.code(), "E3012", "{text}");
        assert!(!err.message().is_empty());
    }
}

// US-202 N-8: apply rejects illegal actions, other seats and actions after
// the end, and leaves the state unchanged.
#[test]
fn us202_apply_errors_leave_the_state_unchanged() {
    let g = new_game(2, 42, Params::default()).expect("setup");
    // Keeping fewer than two tickets in the opening turn.
    let keep_one = Action::new(
        1,
        ActionKind::KeepTickets {
            keep_1: true,
            keep_2: false,
            keep_3: false,
        },
    );
    let err = g.apply(&keep_one).expect_err("illegal");
    assert_eq!(err.kind(), ErrorKind::IllegalAction);
    assert_eq!(err.code(), "E3007");
    assert!(!g.is_legal(&keep_one));

    // A `main` action in the opening step.
    let err = g
        .apply(&Action::new(1, ActionKind::DrawFromDeck))
        .expect_err("illegal");
    assert_eq!(err.kind(), ErrorKind::IllegalAction);

    // Another seat, and seats outside 1..=n: not in the legal actions of
    // that seat, `E3007` (spec 10.4).
    let legal = *g.legal_actions().first().expect("legal");
    for seat in [0, 2, 3, u32::MAX] {
        let other = Action::new(seat, legal.kind);
        let err = g.apply(&other).expect_err("not current");
        assert_eq!(err.kind(), ErrorKind::NotCurrentPlayer, "seat {seat}");
        assert_eq!(err.code(), "E3007", "seat {seat}");
    }
    let zero = Action::from_json_str(r#"{"player": 0, "action": "draw_from_deck", "args": {}}"#)
        .expect("well formed");
    assert_eq!(g.apply(&zero).map_err(|e| e.code()), Err("E3007"));

    // Out of the type range of `locomotives` (int 0 to 6): `E3012` before
    // any legality check, also for another seat (spec 10.4, 12.1).
    for seat in [1, 2] {
        let seven = claim(seat, "atlanta_miami", Color::Locomotive, 7);
        assert_eq!(g.apply(&seven).map_err(|e| e.code()), Err("E3012"));
    }
    assert!(g.legal_actions_for(2).is_empty());
    assert_eq!(g.legal_actions_for(1), g.legal_actions());

    // In place: unchanged on error.
    let mut h = g.clone();
    assert!(h.apply_in_place(&keep_one).is_err());
    assert_eq!(h, g);

    // After the end.
    let run = play(g.clone(), &mut Driver::random(42)).expect("plays");
    let end = run.game;
    assert!(end.is_terminal());
    assert!(end.legal_actions().is_empty());
    let any = Action::new(end.current_player(), ActionKind::Pass);
    let err = end.apply(&any).expect_err("game over");
    assert_eq!(err.kind(), ErrorKind::GameOver);
    assert_eq!(err.code(), "E3008");
    assert!(err.to_string().contains("E3008"));
    // The end is checked first, even for a malformed action.
    let seven = claim(end.current_player(), "atlanta_miami", Color::Locomotive, 7);
    assert_eq!(end.apply(&seven).map_err(|e| e.code()), Err("E3008"));
}

// US-202: claim_route payment rules (contract 3.7, conditions 4-6): each
// payment has exactly one candidate.
#[test]
fn us202_payment_candidates_are_unique() {
    // n = 2, seed 42: after the opening turns seat 1 holds black, orange,
    // yellow and one locomotive (contract 5.1).
    let mut g = new_game(2, 42, Params::default()).expect("setup");
    for _ in 0..2 {
        let a = *g.legal_actions().last().expect("legal");
        g = g.apply(&a).expect("legal");
    }
    let legal = g.legal_actions();
    let has = |route: &str, face: Color, k: u32| legal.contains(&claim(1, route, face, k));
    // Gray route of length 1: one card of any held color, or the locomotive.
    assert!(has("atlanta_nashville", Color::Black, 0));
    assert!(has("atlanta_nashville", Color::Locomotive, 1));
    // The locomotive paid as `face: black, locomotives: 1` would duplicate
    // `face: locomotive, locomotives: 1`: not a candidate (k < L).
    assert!(!has("atlanta_nashville", Color::Black, 1));
    // Gray route of length 2: one color card plus the locomotive.
    assert!(has("atlanta_charleston", Color::Orange, 1));
    assert!(!has("atlanta_charleston", Color::Orange, 0));
    assert!(!has("atlanta_charleston", Color::Locomotive, 2));
    // `gray` is never a face.
    assert!(!legal.iter().any(|a| matches!(
        a.kind,
        ActionKind::ClaimRoute {
            face: Color::Gray,
            ..
        }
    )));
}
