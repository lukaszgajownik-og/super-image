//! Control vectors of the contract (docs/games/ticket-to-ride.md, part 5)
//! and of the generator (docs/dsl-spec.md, section 11.5).

use std::collections::VecDeque;

use rs_reference_ttr::driver::{Driver, play, play_with};
use rs_reference_ttr::rng::{Rng, SplitMix64, mix64};
use rs_reference_ttr::{
    Action, ActionKind, Color, Condition, Game, Params, Route, Step, Ticket, new_game,
};

fn game(n: u32, seed: u64) -> Game {
    new_game(n, seed, Params::default()).expect("valid setup")
}

fn colors(names: &[&str]) -> Vec<Color> {
    names
        .iter()
        .map(|n| Color::from_name(n).expect("color name"))
        .collect()
}

fn tickets(names: &[&str]) -> Vec<Ticket> {
    names
        .iter()
        .map(|n| Ticket::from_name(n).expect("ticket name"))
        .collect()
}

fn texts(actions: &[Action]) -> Vec<String> {
    actions.iter().map(Action::text).collect()
}

// ---------------------------------------------------------------------------
// Generator (spec 11.5).
// ---------------------------------------------------------------------------

// US-202 N-1: SplitMix64 from 1234567.
#[test]
fn us202_splitmix64_vector() {
    let mut sm = SplitMix64::new(1_234_567);
    let got: Vec<u64> = (0..5).map(|_| sm.next_u64()).collect();
    assert_eq!(
        got,
        [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821
        ]
    );
}

// US-202 N-1: rules stream of seed 0 (state words and outputs) and mix64(1).
#[test]
fn us202_rules_stream_seed_0_vector() {
    let mut rng = Rng::rules(0);
    assert_eq!(
        rng.state(),
        [
            0xe220_a839_7b1d_cdaf,
            0x6e78_9e6a_a1b9_65f4,
            0x06c4_5d18_8009_454f,
            0xf88b_b8a8_724c_81ec
        ]
    );
    let got: Vec<u64> = (0..5).map(|_| rng.next_u64()).collect();
    assert_eq!(
        got,
        [
            11_091_344_671_253_066_420,
            13_793_997_310_169_335_082,
            1_900_383_378_846_508_768,
            7_684_712_102_626_143_532,
            13_521_403_990_117_723_737
        ]
    );
    assert_eq!(mix64(0), 0);
    assert_eq!(mix64(1), 6_238_072_747_940_578_789);
}

// US-202 N-1: rules stream and stream 1 of seed 42.
#[test]
fn us202_streams_of_seed_42_vector() {
    let mut rules = Rng::rules(42);
    let got: Vec<u64> = (0..5).map(|_| rules.next_u64()).collect();
    assert_eq!(
        got,
        [
            1_546_998_764_402_558_742,
            6_990_951_692_964_543_102,
            12_544_586_762_248_559_009,
            17_057_574_109_182_124_193,
            18_295_552_978_065_317_476
        ]
    );
    let mut one = Rng::stream(42, 1);
    let got: Vec<u64> = (0..3).map(|_| one.next_u64()).collect();
    assert_eq!(
        got,
        [
            7_284_982_534_971_705_589,
            4_309_365_612_182_931_655,
            10_355_837_192_019_320_926
        ]
    );
}

// US-202 N-1: shuffle and uniform (roll 1 to 6 = 1 + uniform(6)).
#[test]
fn us202_shuffle_and_uniform_vectors() {
    let mut deck: VecDeque<u32> = (0..10).collect();
    Rng::rules(42).shuffle(&mut deck);
    assert_eq!(Vec::from(deck), [7, 3, 8, 9, 5, 6, 4, 1, 0, 2]);

    let mut rng = Rng::rules(7);
    let rolls: Vec<u64> = (0..10).map(|_| 1 + rng.uniform(6)).collect();
    assert_eq!(rolls, [1, 3, 1, 5, 3, 6, 5, 5, 5, 2]);
}

// ---------------------------------------------------------------------------
// Setup (contract 5.1).
// ---------------------------------------------------------------------------

// US-202: setup of n = 2, seed 42, in full.
#[test]
fn us202_setup_n2_seed42() {
    let g = game(2, 42);
    assert_eq!(
        g.hand(1).expect("seat 1"),
        colors(&["black", "orange", "yellow", "locomotive"])
    );
    assert_eq!(g.hand_ids(1).expect("seat 1"), [9, 42, 88, 103]);
    assert_eq!(
        g.hand(2).expect("seat 2"),
        colors(&["black", "blue", "green", "pink"])
    );
    assert_eq!(g.hand_ids(2).expect("seat 2"), [3, 15, 26, 54]);
    assert_eq!(
        g.market(),
        colors(&["green", "orange", "red", "white", "white"])
    );
    assert_eq!(g.market_resets(), 0, "no market replacement");
    let deck = g.train_deck();
    assert_eq!(deck.len(), 97);
    assert_eq!(
        deck.get(..5).expect("five cards"),
        colors(&["red", "orange", "orange", "green", "red"])
    );
    assert_eq!(
        g.pending(1).expect("seat 1"),
        tickets(&[
            "calgary_salt_lake_city",
            "houston_winnipeg",
            "new_york_seattle"
        ])
    );
    assert_eq!(
        g.pending(2).expect("seat 2"),
        tickets(&["miami_toronto", "nashville_portland", "santa_fe_vancouver"])
    );
    let tdeck = g.ticket_deck();
    assert_eq!(tdeck.len(), 24);
    assert_eq!(
        tdeck.get(..3).expect("three tickets"),
        tickets(&[
            "los_angeles_new_york",
            "phoenix_portland",
            "chicago_los_angeles"
        ])
    );
    assert_eq!(g.current_player(), 1);
    assert_eq!(g.step(), Step::ChooseTickets);
    assert_eq!(g.turns(), 0);
    assert!(g.outcome().is_none());
    assert_eq!(
        texts(&g.legal_actions()),
        [
            "keep_tickets(keep_1: false, keep_2: true, keep_3: true)",
            "keep_tickets(keep_1: true, keep_2: false, keep_3: true)",
            "keep_tickets(keep_1: true, keep_2: true, keep_3: false)",
            "keep_tickets(keep_1: true, keep_2: true, keep_3: true)"
        ]
    );
}

// US-202: n = 2, seed 42; seat 1 takes the first legal action, seat 2 the
// last; then the first `main` list of seat 1.
#[test]
fn us202_first_main_list_n2_seed42() {
    let mut g = game(2, 42);
    let first = *g.legal_actions().first().expect("seat 1 has actions");
    g = g.apply(&first).expect("legal");
    assert_eq!(g.current_player(), 2);
    let last = *g.legal_actions().last().expect("seat 2 has actions");
    g = g.apply(&last).expect("legal");
    assert_eq!(g.current_player(), 1);
    assert_eq!(g.step(), Step::Main);
    assert_eq!(g.turns(), 2);

    let list = texts(&g.legal_actions());
    assert_eq!(list.len(), 123);
    assert_eq!(
        list.get(..9).expect("nine"),
        [
            "draw_face_up(face: green)",
            "draw_face_up(face: orange)",
            "draw_face_up(face: red)",
            "draw_face_up(face: white)",
            "draw_from_deck",
            "claim_route(route: atlanta_charleston, face: black, locomotives: 1)",
            "claim_route(route: atlanta_charleston, face: orange, locomotives: 1)",
            "claim_route(route: atlanta_charleston, face: yellow, locomotives: 1)",
            "claim_route(route: atlanta_nashville, face: black, locomotives: 0)",
        ]
    );
    assert!(
        list.iter().any(|a| a
            == "claim_route(route: atlanta_nashville, face: locomotive, locomotives: 1)"),
        "the list contains the locomotive payment for atlanta_nashville"
    );
    assert_eq!(
        list.get(list.len() - 3..).expect("three"),
        [
            "claim_route(route: seattle_vancouver_2, face: yellow, locomotives: 0)",
            "claim_route(route: seattle_vancouver_2, face: locomotive, locomotives: 1)",
            "draw_tickets",
        ]
    );
}

/// n, seed, market, hand(1), pending(1).
type SetupCase = (
    u32,
    u64,
    [&'static str; 5],
    [&'static str; 4],
    [&'static str; 3],
);

// US-202: the other setups of contract 5.1.
#[test]
fn us202_other_setups() {
    let cases: [SetupCase; 3] = [
        (
            3,
            7,
            ["black", "pink", "red", "white", "locomotive"],
            ["orange", "pink", "red", "locomotive"],
            ["chicago_santa_fe", "denver_el_paso", "new_york_seattle"],
        ),
        (
            4,
            1,
            ["green", "orange", "white", "yellow", "locomotive"],
            ["black", "green", "pink", "locomotive"],
            [
                "atlanta_san_francisco",
                "calgary_salt_lake_city",
                "duluth_houston",
            ],
        ),
        (
            5,
            0,
            ["green", "pink", "pink", "pink", "white"],
            ["black", "green", "green", "red"],
            [
                "atlanta_montreal",
                "calgary_salt_lake_city",
                "miami_toronto",
            ],
        ),
    ];
    for (n, seed, market, hand, pending) in cases {
        let g = game(n, seed);
        assert_eq!(g.market(), colors(&market), "market, n = {n}, seed {seed}");
        assert_eq!(
            g.hand(1).expect("seat 1"),
            colors(&hand),
            "hand(1), n = {n}, seed {seed}"
        );
        assert_eq!(
            g.pending(1).expect("seat 1"),
            tickets(&pending),
            "pending(1), n = {n}, seed {seed}"
        );
        // Common shape of every setup.
        let resets = g.market_resets() as usize;
        assert_eq!(g.train_deck().len(), 110 - 4 * n as usize - 5 - 5 * resets);
        assert_eq!(g.ticket_deck().len(), 30 - 3 * n as usize);
        for seat in 1..=n {
            assert_eq!(g.hand(seat).expect("seat").len(), 4);
            assert_eq!(g.pending(seat).expect("seat").len(), 3);
        }
    }
}

// ---------------------------------------------------------------------------
// Whole games (contract 5.2).
// ---------------------------------------------------------------------------

struct GameVector {
    driver: &'static str,
    n: u32,
    seed: u64,
    turns: u32,
    actions: u32,
    scores: &'static [i32],
    ranks: &'static [u32],
}

const GAMES: [GameVector; 10] = [
    GameVector {
        driver: "random",
        n: 2,
        seed: 1,
        turns: 98,
        actions: 149,
        scores: &[-65, -21],
        ranks: &[2, 1],
    },
    GameVector {
        driver: "random",
        n: 3,
        seed: 2,
        turns: 166,
        actions: 267,
        scores: &[31, -85, -90],
        ranks: &[1, 2, 3],
    },
    GameVector {
        driver: "random",
        n: 4,
        seed: 3,
        turns: 189,
        actions: 295,
        scores: &[-21, -24, -26, -70],
        ranks: &[1, 2, 3, 4],
    },
    GameVector {
        driver: "random",
        n: 5,
        seed: 4,
        turns: 228,
        actions: 359,
        scores: &[-6, -40, 27, -54, -11],
        ranks: &[2, 4, 1, 5, 3],
    },
    GameVector {
        driver: "random",
        n: 2,
        seed: 42,
        turns: 103,
        actions: 158,
        scores: &[-37, -149],
        ranks: &[1, 2],
    },
    GameVector {
        driver: "random",
        n: 4,
        seed: 42,
        turns: 197,
        actions: 302,
        scores: &[-20, 6, -63, -46],
        ranks: &[2, 1, 4, 3],
    },
    GameVector {
        driver: "first",
        n: 2,
        seed: 1,
        turns: 136,
        actions: 217,
        scores: &[53, 63],
        ranks: &[2, 1],
    },
    GameVector {
        driver: "first",
        n: 4,
        seed: 42,
        turns: 189,
        actions: 278,
        scores: &[43, 0, 12, 54],
        ranks: &[2, 4, 3, 1],
    },
    GameVector {
        driver: "last",
        n: 3,
        seed: 2,
        turns: 140,
        actions: 225,
        scores: &[-69, -47, -44],
        ranks: &[3, 2, 1],
    },
    GameVector {
        driver: "last",
        n: 5,
        seed: 4,
        turns: 210,
        actions: 334,
        scores: &[-25, 1, -6, -28, 10],
        ranks: &[4, 2, 3, 5, 1],
    },
];

fn driver(name: &str, seed: u64) -> Driver {
    match name {
        "random" => Driver::random(seed),
        "first" => Driver::first(),
        "last" => Driver::last(),
        other => panic!("unknown driver {other}"),
    }
}

/// Plays a vector game; also returns the number of decision steps.
fn play_vector(v: &GameVector) -> (Game, usize) {
    let mut decisions = 0;
    let run = play_with(
        game(v.n, v.seed),
        &mut driver(v.driver, v.seed),
        |_, _, _| {
            decisions += 1;
        },
    )
    .expect("the game plays to the end");
    (run.game, decisions)
}

// US-202: the ten whole games of contract 5.2 (condition, turns, actions,
// scores, ranks).
#[test]
fn us202_whole_games() {
    for v in &GAMES {
        let label = format!("{} n = {} seed {}", v.driver, v.n, v.seed);
        let (g, decisions) = play_vector(v);
        let outcome = g.outcome().expect("finished");
        assert_eq!(outcome.condition, Condition::FinalRound, "{label}");
        assert_eq!(g.turns(), v.turns, "turns, {label}");
        assert_eq!(g.actions_applied(), v.actions, "actions, {label}");
        assert_eq!(decisions, v.actions as usize, "decisions, {label}");
        let scores: Vec<i32> = (1..=v.n).map(|s| g.score(s).expect("seat")).collect();
        assert_eq!(scores, v.scores, "scores, {label}");
        assert_eq!(outcome.ranks, v.ranks, "ranks, {label}");
        assert_eq!(
            outcome.to_json_string(),
            format!(
                "{{\"condition\": \"final_round\", \"key\": null, \"ranks\": [{}]}}",
                v.ranks
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        );
        let fin = g.final_snapshot().expect("final snapshot");
        assert_eq!(fin.turns, v.turns);
        assert_eq!(fin.actions, v.actions);
    }
}

struct Details {
    route_points: [i32; 2],
    tickets_completed: [u32; 2],
    longest_path: [u32; 2],
    routes: [usize; 2],
    trains: [u32; 2],
    shuffles: u32,
    resets: u32,
}

fn check_details(v: &GameVector, d: &Details) {
    let label = format!("{} n = {} seed {}", v.driver, v.n, v.seed);
    let (g, _) = play_vector(v);
    for (i, seat) in [1u32, 2].into_iter().enumerate() {
        let at = |a: &[i32; 2]| a.get(i).copied();
        assert_eq!(
            g.route_score(seat),
            at(&d.route_points),
            "route points of seat {seat}, {label}"
        );
        assert_eq!(
            g.tickets_completed(seat),
            d.tickets_completed.get(i).copied(),
            "tickets of seat {seat}, {label}"
        );
        assert_eq!(
            g.longest_path(seat),
            d.longest_path.get(i).copied(),
            "trail of seat {seat}, {label}"
        );
        assert_eq!(
            Some(g.routes_of(seat).len()),
            d.routes.get(i).copied(),
            "routes of seat {seat}, {label}"
        );
        assert_eq!(
            g.trains_left(seat),
            d.trains.get(i).copied(),
            "trains of seat {seat}, {label}"
        );
    }
    assert_eq!(g.discard_shuffles(), d.shuffles, "shuffles, {label}");
    assert_eq!(g.market_resets(), d.resets, "market replacements, {label}");
}

// US-202: details of "random, n = 2, seed 1" (contract 5.2).
#[test]
fn us202_details_random_n2_seed1() {
    check_details(
        &GAMES[0],
        &Details {
            route_points: [44, 50],
            tickets_completed: [1, 0],
            longest_path: [10, 27],
            routes: [20, 19],
            trains: [5, 2],
            shuffles: 1,
            resets: 2,
        },
    );
}

// US-202: details of "first, n = 2, seed 1" (contract 5.2).
#[test]
fn us202_details_first_n2_seed1() {
    check_details(
        &GAMES[6],
        &Details {
            route_points: [73, 69],
            tickets_completed: [0, 0],
            longest_path: [10, 16],
            routes: [12, 15],
            trains: [3, 0],
            shuffles: 61,
            resets: 56,
        },
    );
}

// US-202: the "first" driver grows hands past 1000 legal actions (contract
// 3.11 and 5.2); the largest list stays within the domain of 7000 claims.
#[test]
fn us202_first_driver_reaches_large_lists() {
    let mut largest = 0;
    let run = play_with(game(2, 1), &mut Driver::first(), |_, legal, _| {
        largest = largest.max(legal.len());
    })
    .expect("plays");
    assert!(run.game.is_terminal());
    assert!(largest > 1000, "largest list {largest}");
    assert!(largest < 7000 + 20);
}

// US-202: the face domain has ten values and `gray` is never legal.
#[test]
fn us202_gray_is_never_legal() {
    for v in &GAMES {
        let mut g = game(v.n, v.seed);
        let mut d = driver(v.driver, v.seed);
        while !g.is_terminal() {
            let legal = g.legal_actions();
            for a in &legal {
                match a.kind {
                    ActionKind::DrawFaceUp { face } | ActionKind::ClaimRoute { face, .. } => {
                        assert_ne!(face, Color::Gray);
                    }
                    _ => {}
                }
            }
            let i = d.choose(legal.len()).expect("non-empty");
            g = g.apply(&legal[i]).expect("legal");
        }
    }
    assert_eq!(Color::ALL.len(), 10);
    assert_eq!(Color::ALL[8], Color::Locomotive);
    assert_eq!(Color::ALL[9], Color::Gray);
    assert_eq!(Route::all().count(), 100);
}

// US-202 N-1: the same seed and driver give the same game.
#[test]
fn us202_games_are_deterministic() {
    let a = play(game(3, 99), &mut Driver::random(99)).expect("plays");
    let b = play(game(3, 99), &mut Driver::random(99)).expect("plays");
    assert_eq!(a, b);
}
