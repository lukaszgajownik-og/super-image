//! Properties over many seeded games: every legal action applies, games
//! end, the number of components is constant, the legal list is exactly
//! the legal part of the candidate domain in canonical order.

use std::collections::BTreeSet;

use rs_reference_ttr::driver::{Driver, play_with};
use rs_reference_ttr::{
    Action, ActionKind, Color, Condition, Game, Params, Route, Step, TRAINS_PER_PLAYER, new_game,
};

/// The whole candidate domain of the current step in canonical order
/// (contract 3.6, 3.7): `face` over ten values, `locomotives` 0 to 6,
/// `bool` false before true.
fn candidates(g: &Game) -> Vec<Action> {
    let seat = g.current_player();
    let mut out = Vec::new();
    let draws = |out: &mut Vec<Action>| {
        for face in Color::ALL {
            out.push(Action::new(seat, ActionKind::DrawFaceUp { face }));
        }
        out.push(Action::new(seat, ActionKind::DrawFromDeck));
    };
    match g.step() {
        Step::ChooseTickets => {
            for keep_1 in [false, true] {
                for keep_2 in [false, true] {
                    for keep_3 in [false, true] {
                        out.push(Action::new(
                            seat,
                            ActionKind::KeepTickets {
                                keep_1,
                                keep_2,
                                keep_3,
                            },
                        ));
                    }
                }
            }
        }
        Step::Main => {
            draws(&mut out);
            for route in Route::all() {
                for face in Color::ALL {
                    for locomotives in 0..=6 {
                        out.push(Action::new(
                            seat,
                            ActionKind::ClaimRoute {
                                route,
                                face,
                                locomotives,
                            },
                        ));
                    }
                }
            }
            out.push(Action::new(seat, ActionKind::DrawTickets));
            out.push(Action::new(seat, ActionKind::Pass));
        }
        Step::SecondDraw => draws(&mut out),
    }
    out
}

fn check_invariants(g: &Game, label: &str) {
    assert_eq!(g.train_card_total(), 110, "train cards, {label}");
    assert_eq!(g.ticket_total(), 30, "tickets, {label}");
    assert!(g.market().len() <= 5, "market size, {label}");
    let snap = g.snapshot();
    assert_eq!(snap.market_faces.len() as u32, snap.market);
    assert_eq!(snap.market_faces, g.market());
    let n = g.player_count();
    for seat in 1..=n {
        let used: u32 = g.routes_of(seat).iter().map(|r| r.length()).sum();
        assert_eq!(
            g.trains_left(seat).expect("seat") + used,
            TRAINS_PER_PLAYER,
            "trains of seat {seat}, {label}"
        );
        if !g.is_terminal() {
            let points: i32 = g.routes_of(seat).iter().map(|r| r.points()).sum();
            assert_eq!(g.score(seat), Some(points), "U-10 score, {label}");
        }
        // A player never owns both routes of a pair (contract 3.9).
        for r in g.routes_of(seat) {
            if let Some(t) = r.twin() {
                assert_ne!(g.claimed_by(t), Some(seat), "{r} and its twin, {label}");
                if n <= 3 {
                    assert_eq!(g.claimed_by(t), None, "{r} twin closed, {label}");
                }
            }
        }
    }
    let claimed: usize = (1..=n).map(|s| g.routes_of(s).len()).sum();
    assert_eq!(snap.claimed.len(), claimed);
    assert!(g.current_player() >= 1 && g.current_player() <= n);
}

/// Plays a game with the random driver and checks every decision.
/// `full_every`: check the whole candidate domain every that many steps.
fn check_game(n: u32, seed: u64, params: Params, full_every: usize) -> Game {
    let label = format!("n = {n}, seed {seed}");
    let mut g = new_game(n, seed, params).expect("setup");
    let mut driver = Driver::random(seed);
    let mut step = 0usize;
    check_invariants(&g, &label);
    while !g.is_terminal() {
        let legal = g.legal_actions();
        assert!(!legal.is_empty(), "no legal action, {label}");
        let unique: BTreeSet<_> = legal.iter().collect();
        assert_eq!(unique.len(), legal.len(), "duplicate actions, {label}");
        for a in &legal {
            assert_eq!(a.player, g.current_player());
            assert!(g.is_legal(a));
            assert_eq!(Action::from_json_str(&a.to_json_string()), Ok(*a));
        }
        if step.is_multiple_of(full_every) {
            // The legal list is exactly the legal candidates, in order.
            let filtered: Vec<Action> = candidates(&g)
                .into_iter()
                .filter(|a| g.is_legal(a))
                .collect();
            assert_eq!(filtered, legal, "canonical order, {label}, step {step}");
            // Every legal action applies; every other candidate fails.
            for a in candidates(&g) {
                let r = g.apply(&a);
                assert_eq!(r.is_ok(), legal.contains(&a), "{a}, {label}");
                if let Ok(next) = r {
                    check_invariants(&next, &label);
                }
            }
            // `pass` is legal exactly when it is the only action (U-5).
            let has_pass = legal.iter().any(|a| a.kind == ActionKind::Pass);
            assert_eq!(has_pass, legal.len() == 1 && has_pass);
        }
        let i = driver.choose(legal.len()).expect("non-empty");
        g = g.apply(&legal[i]).expect("a legal action applies");
        check_invariants(&g, &label);
        step += 1;
    }
    assert!(g.legal_actions().is_empty());
    let outcome = g.outcome().expect("outcome");
    assert_eq!(outcome.ranks.len() as u32, n);
    // Competition ranking: rank = 1 + number of strictly better players.
    let keys: Vec<(i32, u32, u32)> = (1..=n)
        .map(|s| {
            (
                g.score(s).expect("seat"),
                g.tickets_completed(s).expect("seat"),
                u32::from(g.longest_bonus(s).expect("seat")),
            )
        })
        .collect();
    for (i, k) in keys.iter().enumerate() {
        let better = keys.iter().filter(|o| *o > k).count() as u32;
        assert_eq!(outcome.ranks[i], better + 1, "rank, {label}");
    }
    assert!(outcome.ranks.contains(&1));
    // The longest bonus goes to every player with the best positive trail.
    let best = (1..=n).map(|s| g.longest_path(s).expect("seat")).max();
    for s in 1..=n {
        let lp = g.longest_path(s).expect("seat");
        assert_eq!(
            g.longest_bonus(s),
            Some(Some(lp) == best && lp > 0),
            "bonus, {label}"
        );
    }
    g
}

// US-202: random games for every player count; full candidate checks on a
// sample of decisions.
#[test]
fn us202_random_games_hold_the_properties() {
    for n in 2..=5 {
        for seed in 0..6u64 {
            let g = check_game(n, 1000 + seed * 7 + u64::from(n), Params::default(), 17);
            assert!(g.turns() < Params::MAX_TURNS_DEFAULT);
        }
    }
}

// US-202: many more games end within the bound, with the components
// constant at the end (cheap version, no candidate enumeration).
#[test]
fn us202_many_games_end() {
    let mut conditions = BTreeSet::new();
    for seed in 0..200u64 {
        let n = 2 + (seed % 4) as u32;
        let mut decisions = 0usize;
        let run = play_with(
            new_game(n, seed, Params::default()).expect("setup"),
            &mut Driver::random(seed),
            |g, legal, _| {
                decisions += 1;
                assert!(!legal.is_empty());
                assert_eq!(g.train_card_total(), 110);
            },
        )
        .expect("ends");
        let g = run.game;
        assert!(g.is_terminal());
        assert_eq!(g.train_card_total(), 110);
        assert_eq!(g.ticket_total(), 30);
        assert_eq!(run.actions.len(), decisions);
        assert_eq!(g.actions_applied() as usize, decisions);
        assert!(g.turns() >= n, "at least the opening turns");
        conditions.insert(g.outcome().expect("outcome").condition);
        let replayed = rs_reference_ttr::driver::replay(n, seed, Params::default(), &run.actions)
            .expect("replays");
        assert_eq!(replayed, g, "replay of seed {seed}");
    }
    assert!(conditions.contains(&Condition::FinalRound));
}

// US-202: the "first" and "last" drivers, and three cards per turn, also
// hold the properties.
#[test]
fn us202_other_drivers_and_variant_hold_the_properties() {
    for (n, seed) in [(2u32, 5u64), (4, 6)] {
        for mut d in [Driver::first(), Driver::last()] {
            let run = play_with(
                new_game(n, seed, Params::default()).expect("setup"),
                &mut d,
                |g, legal, _| {
                    check_invariants(g, "first/last");
                    assert!(!legal.is_empty());
                },
            )
            .expect("ends");
            assert!(run.game.is_terminal());
        }
    }
    let three = Params {
        cards_per_draw: 3,
        ..Params::default()
    };
    for n in 2..=5 {
        check_game(n, 77 + u64::from(n), three, 23);
    }
}
