//! Boundaries of the game parameters and of the player count, and the
//! turn flow they change.

use rs_reference_ttr::driver::{Driver, play};
use rs_reference_ttr::{Action, ActionKind, Color, Condition, ErrorKind, Params, Step, new_game};

fn with(max_turns: u32, cards_per_draw: u32) -> Params {
    Params {
        max_turns,
        cards_per_draw,
    }
}

// US-202: n from 2 to 5 (contract 3.5).
#[test]
fn us202_player_count_bounds() {
    for n in [0, 1, 6, 7, u32::MAX] {
        let err = new_game(n, 1, Params::default()).expect_err("out of range");
        assert_eq!(err.kind(), ErrorKind::PlayerCount, "n = {n}");
        assert!(err.message().contains(&n.to_string()));
    }
    for n in 2..=5 {
        let g = new_game(n, 1, Params::default()).expect("in range");
        assert_eq!(g.player_count(), n);
    }
}

// US-202: any 64-bit seed is valid.
#[test]
fn us202_seed_extremes() {
    for seed in [0, 1, u64::MAX] {
        let run = play(
            new_game(3, seed, Params::default()).expect("setup"),
            &mut Driver::random(seed),
        )
        .expect("plays");
        assert!(run.game.is_terminal());
        assert_eq!(run.game.seed(), seed);
    }
}

// US-202: `max_turns` is `int 1 to 100_000`, default 1000 (contract 3.8).
#[test]
fn us202_max_turns_bounds() {
    assert_eq!(Params::default().max_turns, 1000);
    for bad in [0, 100_001, u32::MAX] {
        let err = new_game(2, 1, with(bad, 2)).expect_err("out of range");
        assert_eq!(err.kind(), ErrorKind::Param);
        assert!(err.message().contains("max_turns"));
    }
    for ok in [1, 2, 1000, 100_000] {
        assert!(new_game(2, 1, with(ok, 2)).is_ok(), "max_turns {ok}");
    }
}

// US-202: the number of cards per drawing turn (orchestrator decision 1),
// default 2.
#[test]
fn us202_cards_per_draw_bounds() {
    assert_eq!(Params::default().cards_per_draw, 2);
    for bad in [0, 6, u32::MAX] {
        let err = new_game(2, 1, with(1000, bad)).expect_err("out of range");
        assert_eq!(err.kind(), ErrorKind::Param);
        assert!(err.message().contains("cards_per_draw"));
    }
    for ok in 1..=5 {
        assert!(new_game(2, 1, with(1000, ok)).is_ok());
    }
}

// US-202 D-8: overriding parameters by name.
#[test]
fn us202_params_set_by_name() {
    let mut p = Params::default();
    p.set("max_turns", 50).expect("in range");
    p.set("cards_per_draw", 3).expect("in range");
    assert_eq!(p, with(50, 3));
    assert_eq!(
        p.set("max_turns", 0).expect_err("low").kind(),
        ErrorKind::Param
    );
    assert_eq!(
        p.set("max_turns", -5).expect_err("negative").kind(),
        ErrorKind::Param
    );
    assert_eq!(
        p.set("cards_per_draw", 6).expect_err("high").kind(),
        ErrorKind::Param
    );
    let err = p.set("trains", 3).expect_err("unknown");
    assert_eq!(err.kind(), ErrorKind::Param);
    assert!(err.message().contains("max_turns, cards_per_draw"));
    assert_eq!(p, with(50, 3), "failed overrides change nothing");
}

// US-202 U-7: `max_turns = 1` ends the game in the opening turns; the
// next seat still has its pending tickets (contract 3.8).
#[test]
fn us202_turn_limit_one() {
    let g = new_game(3, 7, with(1, 2)).expect("setup");
    let a = *g.legal_actions().last().expect("legal");
    let g = g.apply(&a).expect("legal");
    let outcome = g.outcome().expect("over");
    assert_eq!(outcome.condition, Condition::TurnLimit);
    assert_eq!(g.turns(), 1);
    assert_eq!(g.current_player(), 2);
    assert_eq!(g.step(), Step::ChooseTickets);
    assert_eq!(g.pending(2).expect("seat").len(), 3);
    assert_eq!(g.pending(1).expect("seat").len(), 0);
    // Seat 1 kept three tickets and completed none: negative score.
    let lost: i32 = g.tickets(1).expect("seat").iter().map(|t| t.points()).sum();
    assert_eq!(g.score(1), Some(-lost));
    assert_eq!(g.score(2), Some(0));
    assert_eq!(outcome.ranks, vec![3, 1, 1]);
    assert!(g.legal_actions().is_empty());
}

// US-202 U-7: `max_turns = n` ends right after the opening turns.
#[test]
fn us202_turn_limit_after_opening() {
    for n in 2..=5 {
        let mut g = new_game(n, 11, with(n, 2)).expect("setup");
        for _ in 0..n {
            assert!(!g.is_terminal());
            assert_eq!(g.step(), Step::ChooseTickets);
            let a = *g.legal_actions().first().expect("legal");
            g = g.apply(&a).expect("legal");
        }
        assert_eq!(g.outcome().map(|o| o.condition), Some(Condition::TurnLimit));
        assert_eq!(g.turns(), n);
        assert_eq!(g.step(), Step::Main, "the step advanced before the check");
        assert_eq!(g.current_player(), 1);
    }
}

/// n = 2 after both opening turns (each seat keeps all three tickets).
fn after_opening(seed: u64, params: Params) -> rs_reference_ttr::Game {
    let mut g = new_game(2, seed, params).expect("setup");
    for _ in 0..2 {
        let a = *g.legal_actions().last().expect("legal");
        g = g.apply(&a).expect("legal");
    }
    assert_eq!(g.step(), Step::Main);
    g
}

fn deck(seat: u32) -> Action {
    Action::new(seat, ActionKind::DrawFromDeck)
}

// US-202: two draws per turn by default; the second step ends the turn.
#[test]
fn us202_default_turn_draws_two_cards() {
    let g = after_opening(42, Params::default());
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!(
        (g.current_player(), g.step(), g.turns()),
        (1, Step::SecondDraw, 2)
    );
    // No claim, no tickets, no face-up locomotive in the second step.
    for a in g.legal_actions() {
        assert!(matches!(
            a.kind,
            ActionKind::DrawFromDeck | ActionKind::DrawFaceUp { .. }
        ));
        assert_ne!(
            a.kind,
            ActionKind::DrawFaceUp {
                face: Color::Locomotive
            }
        );
    }
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!(
        (g.current_player(), g.step(), g.turns()),
        (2, Step::Main, 3)
    );
    assert_eq!(g.hand(1).expect("seat").len(), 6);
}

// US-202: one card per turn with `cards_per_draw = 1`.
#[test]
fn us202_one_card_per_turn() {
    let g = after_opening(42, with(1000, 1));
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!(
        (g.current_player(), g.step(), g.turns()),
        (2, Step::Main, 3)
    );
    assert_eq!(g.hand(1).expect("seat").len(), 5);
}

// US-202: three cards per turn with `cards_per_draw = 3`; later cards
// follow the rules of the second one.
#[test]
fn us202_three_cards_per_turn() {
    let g = after_opening(42, with(1000, 3));
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!((g.current_player(), g.step()), (1, Step::SecondDraw));
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!((g.current_player(), g.step()), (1, Step::SecondDraw));
    assert!(!g.legal_actions().iter().any(|a| a.kind
        == ActionKind::DrawFaceUp {
            face: Color::Locomotive
        }));
    let g = g.apply(&deck(1)).expect("legal");
    assert_eq!(
        (g.current_player(), g.step(), g.turns()),
        (2, Step::Main, 3)
    );
    assert_eq!(g.hand(1).expect("seat").len(), 7);
}

// US-202: a face-up locomotive taken first is the whole turn, also with
// three cards per turn (contract 3.6).
#[test]
fn us202_face_up_locomotive_ends_the_turn() {
    for cards in [2, 3] {
        // n = 3, seed 7 has a locomotive on the market (contract 5.1).
        let mut g = new_game(3, 7, with(1000, cards)).expect("setup");
        for _ in 0..3 {
            let a = *g.legal_actions().last().expect("legal");
            g = g.apply(&a).expect("legal");
        }
        let loco = Action::new(
            1,
            ActionKind::DrawFaceUp {
                face: Color::Locomotive,
            },
        );
        assert!(g.is_legal(&loco), "locomotive on the market");
        let g = g.apply(&loco).expect("legal");
        assert_eq!(
            (g.current_player(), g.step(), g.turns()),
            (2, Step::Main, 4)
        );
    }
}
