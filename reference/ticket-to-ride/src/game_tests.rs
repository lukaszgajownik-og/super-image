//! Rules that random games rarely reach, on hand-built states.

use super::*;

fn route(name: &str) -> Route {
    Route::from_name(name).unwrap()
}

fn claim(seat: u32, name: &str, face: Color, locomotives: u32) -> Action {
    Action::new(
        seat,
        ActionKind::ClaimRoute {
            route: route(name),
            face,
            locomotives,
        },
    )
}

/// A game of `n` players after the opening turns, with every card and
/// ticket zone empty: each test places what it needs.
fn bare(n: u32) -> Game {
    let mut g = Game::new(n, 1, Params::default()).unwrap();
    g.train_deck.clear();
    g.ticket_deck.clear();
    g.market = CardSet::default();
    g.discard = CardSet::default();
    for p in &mut g.players {
        p.hand = CardSet::default();
        p.pending = TicketSet::default();
    }
    g.turns = n;
    g.step = Step::Main;
    g.current = 1;
    g
}

/// Ids of the first `count` copies of a face.
fn cards(face: usize, count: u8) -> Vec<u8> {
    let first = if face == LOCO {
        96
    } else {
        u8::try_from(face).unwrap() * 12
    };
    (first..first + count).collect()
}

fn set_of(ids: &[u8]) -> CardSet {
    let mut s = CardSet::default();
    for id in ids {
        s.insert(*id);
    }
    s
}

// US-202 U-5 U-6: `pass` is the only action when nothing else is legal; n
// passes in a row end the game by `stalemate`, with final scoring.
#[test]
fn us202_pass_and_stalemate() {
    let mut g = bare(2);
    g.claimed_by[route("calgary_winnipeg").index()] = 2;
    g.players[1].trains_left = 39;
    g.players[1].score = 15;
    let legal = g.legal_actions();
    assert_eq!(legal, vec![Action::new(1, ActionKind::Pass)]);
    let g = g.apply(&legal[0]).unwrap();
    assert_eq!(g.passes(), 1);
    assert!(!g.is_terminal());
    assert_eq!(g.legal_actions(), vec![Action::new(2, ActionKind::Pass)]);
    let g = g.apply(&Action::new(2, ActionKind::Pass)).unwrap();
    let outcome = g.outcome().unwrap();
    assert_eq!(outcome.condition, Condition::Stalemate);
    assert_eq!(g.longest_path(2), Some(6));
    assert_eq!(g.longest_bonus(2), Some(true));
    assert_eq!(g.score(2), Some(25));
    assert_eq!(outcome.ranks, vec![2, 1]);
}

// US-202 U-5: `pass` is not legal while some other action is.
#[test]
fn us202_pass_only_when_nothing_else() {
    let mut g = bare(2);
    g.ticket_deck.push_back(0);
    assert!(!g.is_legal(&Action::new(1, ActionKind::Pass)));
    assert_eq!(
        g.legal_actions(),
        vec![Action::new(1, ActionKind::DrawTickets)]
    );
    let mut g = bare(2);
    g.players[0].hand = set_of(&[0]);
    // One black card pays any gray route of length 1.
    assert!(g.is_legal(&claim(1, "atlanta_nashville", Color::Black, 0)));
    assert!(!g.is_legal(&Action::new(1, ActionKind::Pass)));
}

// US-202 U-6: any other action resets the pass counter.
#[test]
fn us202_other_actions_reset_passes() {
    let mut g = bare(3);
    g.passes = 2;
    g.train_deck.push_back(0);
    let g = g.apply(&Action::new(1, ActionKind::DrawFromDeck)).unwrap();
    assert_eq!(g.passes(), 0);
    // Deck, discard and market are empty: no second draw.
    assert_eq!(g.current_player(), 2);
}

// US-202 U-3: at most three market replacements per refill; the fourth
// market stays even with three locomotives.
#[test]
fn us202_market_replaced_at_most_three_times() {
    let mut g = bare(2);
    let locos = cards(LOCO, 14);
    let blacks = cards(0, 12);
    let mut deck = Vec::new();
    for i in 0..4 {
        deck.extend_from_slice(&locos[i * 3..i * 3 + 3]);
        deck.extend_from_slice(&blacks[i * 2..i * 2 + 2]);
    }
    g.train_deck = deck.into_iter().collect();
    g.refill_market();
    assert_eq!(g.market_resets(), 3);
    assert_eq!(g.market.count_face(LOCO), 3);
    assert_eq!(g.market.count(), 5);
    assert_eq!(g.discard.count(), 15);
    assert!(g.train_deck.is_empty());
    assert_eq!(g.discard_shuffles(), 0);
    // The next refill may replace it again; the deck is empty, so the
    // discard pile is shuffled lazily (U-2).
    g.refill_market();
    assert!(g.discard_shuffles() >= 1);
    assert_eq!(g.train_card_total(), 20);
}

// US-202 U-2: the discard pile is shuffled only when a card is drawn from
// an empty deck, from ascending id order.
#[test]
fn us202_lazy_reshuffle() {
    let mut g = bare(2);
    g.discard = set_of(&[5, 40, 100]);
    let mut expected: VecDeque<u8> = [5u8, 40, 100].into_iter().collect();
    let mut rng = g.rng.clone();
    rng.shuffle(&mut expected);
    let g2 = g.apply(&Action::new(1, ActionKind::DrawFromDeck)).unwrap();
    assert_eq!(g2.discard_shuffles(), 1);
    assert_eq!(
        g2.players[0].hand.ids().collect::<Vec<_>>(),
        vec![expected[0]]
    );
    assert_eq!(g2.train_deck.len(), 2);
    assert_eq!(g2.rng, rng);
    // A draw that needs no shuffle does not touch the generator.
    let g3 = g2.apply(&Action::new(1, ActionKind::DrawFromDeck)).unwrap();
    assert_eq!(g3.rng, rng);
    assert_eq!(g3.discard_shuffles(), 1);
}

// US-202: the second draw is skipped when nothing can be drawn (only
// locomotives on the market and no deck or discard).
#[test]
fn us202_no_second_draw_when_impossible() {
    let mut g = bare(2);
    g.market = set_of(&[0, 96, 97]);
    let g = g
        .apply(&Action::new(
            1,
            ActionKind::DrawFaceUp { face: Color::Black },
        ))
        .unwrap();
    assert!(!g.can_draw_second());
    assert_eq!((g.current_player(), g.step()), (2, Step::Main));
}

// US-202: double routes (contract 1.5 and 3.7, condition 2).
#[test]
fn us202_double_routes_by_player_count() {
    for n in [2u32, 3, 4, 5] {
        let mut g = bare(n);
        g.players[0].hand = set_of(&cards(4, 4)); // four pink cards
        g.claimed_by[route("kansas_city_saint_louis").index()] = 2;
        let twin = claim(1, "kansas_city_saint_louis_2", Color::Pink, 0);
        assert_eq!(g.is_legal(&twin), n >= 4, "n = {n}");
        // Nobody may take both routes of a pair.
        g.claimed_by[route("kansas_city_saint_louis").index()] = 1;
        assert!(!g.is_legal(&twin), "n = {n}");
    }
}

// US-202: a claim needs enough trains (contract 3.7, condition 3).
#[test]
fn us202_claim_needs_trains() {
    let mut g = bare(2);
    g.players[0].hand = set_of(&cards(LOCO, 6));
    g.players[0].trains_left = 5;
    assert!(!g.is_legal(&claim(1, "calgary_winnipeg", Color::Locomotive, 6)));
    assert!(g.is_legal(&claim(1, "atlanta_miami", Color::Locomotive, 5)));
    g.players[0].trains_left = 6;
    assert!(g.is_legal(&claim(1, "calgary_winnipeg", Color::Locomotive, 6)));
}

// US-202: the payment goes to the discard pile, the score grows at once and
// the market refills from the discard pile (lazy shuffle).
#[test]
fn us202_claim_effect() {
    let mut g = bare(2);
    g.players[0].hand = set_of(&[13, 14, 15, 96, 97]);
    let a = claim(1, "atlanta_miami", Color::Blue, 2);
    assert!(g.is_legal(&a));
    assert!(!g.is_legal(&claim(1, "atlanta_miami", Color::Blue, 1)));
    assert!(!g.is_legal(&claim(1, "atlanta_miami", Color::Red, 2)));
    let g = g.apply(&a).unwrap();
    assert!(g.players[0].hand.is_empty());
    assert_eq!(g.market.count(), 5);
    assert_eq!(g.discard.count(), 0);
    assert_eq!(g.discard_shuffles(), 1);
    assert_eq!(g.score(1), Some(10));
    assert_eq!(g.route_score(1), Some(10));
    assert_eq!(g.trains_left(1), Some(40));
    assert_eq!(g.claimed_by(route("atlanta_miami")), Some(1));
    assert_eq!((g.current_player(), g.turns()), (2, 3));
}

// US-202: keep_tickets with fewer pending tickets, and the order of the
// returned tickets at the bottom of the deck (contract 3.7).
#[test]
fn us202_keep_tickets_positions() {
    let mut g = bare(2);
    g.ticket_deck = [9u8, 4].into_iter().collect();
    let g = g.apply(&Action::new(1, ActionKind::DrawTickets)).unwrap();
    assert_eq!((g.current_player(), g.step()), (1, Step::ChooseTickets));
    let legal: Vec<String> = g.legal_actions().iter().map(Action::text).collect();
    assert_eq!(
        legal,
        vec![
            "keep_tickets(keep_1: false, keep_2: true, keep_3: false)",
            "keep_tickets(keep_1: true, keep_2: false, keep_3: false)",
            "keep_tickets(keep_1: true, keep_2: true, keep_3: false)",
        ]
    );
    // Position 1 is ticket 4 (ascending ids), position 2 ticket 9.
    let keep_second = Action::new(
        1,
        ActionKind::KeepTickets {
            keep_1: false,
            keep_2: true,
            keep_3: false,
        },
    );
    let mut g = g.apply(&keep_second).unwrap();
    assert_eq!(g.tickets(1).unwrap(), vec![Ticket::from_index(9).unwrap()]);
    assert_eq!(g.ticket_deck, VecDeque::from(vec![4u8]));
    assert_eq!(g.current_player(), 2);
    // Three pending, keep the middle one: the others go under the deck in
    // ascending order.
    g.ticket_deck = [20u8, 2, 25, 7].into_iter().collect();
    let g = g.apply(&Action::new(2, ActionKind::DrawTickets)).unwrap();
    let keep_middle = Action::new(
        2,
        ActionKind::KeepTickets {
            keep_1: false,
            keep_2: true,
            keep_3: false,
        },
    );
    let g = g.apply(&keep_middle).unwrap();
    assert_eq!(g.tickets(2).unwrap(), vec![Ticket::from_index(20).unwrap()]);
    assert_eq!(g.ticket_deck, VecDeque::from(vec![7u8, 2, 25]));
    // With one pending ticket only (true, false, false) is legal.
    let mut h = bare(2);
    h.ticket_deck = [3u8].into_iter().collect();
    let h = h.apply(&Action::new(1, ActionKind::DrawTickets)).unwrap();
    let legal: Vec<String> = h.legal_actions().iter().map(Action::text).collect();
    assert_eq!(
        legal,
        vec!["keep_tickets(keep_1: true, keep_2: false, keep_3: false)"]
    );
}

// US-202: the last round (contract 1.6, 3.6, 3.8): end_turn = turns + n,
// every player plays once more, a second low player changes nothing.
#[test]
fn us202_final_round() {
    let mut g = bare(3);
    g.train_deck = (0..30u8).collect();
    g.players[0].hand = set_of(&cards(LOCO, 2));
    g.players[0].trains_left = 4;
    g.players[1].trains_left = 3;
    let mut g = g
        .apply(&claim(1, "atlanta_charleston", Color::Locomotive, 2))
        .unwrap();
    assert_eq!(g.trains_left(1), Some(2));
    assert_eq!(g.turns(), 4);
    assert_eq!(g.end_turn(), 7);
    g.players[1].hand = set_of(&cards(LOCO, 1));
    let g = g
        .apply(&claim(2, "atlanta_nashville", Color::Locomotive, 1))
        .unwrap();
    assert_eq!(g.trains_left(2), Some(2));
    assert_eq!(g.end_turn(), 7, "unchanged by a second low player");
    let g = g.apply(&Action::new(3, ActionKind::DrawFromDeck)).unwrap();
    let g = g.apply(&Action::new(3, ActionKind::DrawFromDeck)).unwrap();
    assert!(!g.is_terminal());
    assert_eq!(g.current_player(), 1);
    let g = g.apply(&Action::new(1, ActionKind::DrawFromDeck)).unwrap();
    assert!(!g.is_terminal(), "the turn of seat 1 is not over");
    let g = g.apply(&Action::new(1, ActionKind::DrawFromDeck)).unwrap();
    assert_eq!(g.turns(), 7);
    assert_eq!(g.outcome().unwrap().condition, Condition::FinalRound);
}

fn graph(names: &[&str]) -> PlayerGraph {
    let mut claimed = [0u8; ROUTE_COUNT];
    for n in names {
        claimed[route(n).index()] = 1;
    }
    PlayerGraph::new(&claimed, 1)
}

fn city(name: &str) -> City {
    City::from_name(name).unwrap()
}

// US-202: longest trail and connectivity (contract 3.9).
#[test]
fn us202_longest_trail_and_connected() {
    assert_eq!(graph(&[]).longest_trail(), 0);
    assert!(!graph(&[]).connected(city("atlanta"), city("boston")));
    assert_eq!(graph(&["calgary_winnipeg"]).longest_trail(), 6);
    // A path: seattle-portland-salt_lake_city-denver.
    let path = graph(&[
        "portland_seattle",
        "portland_salt_lake_city",
        "denver_salt_lake_city",
    ]);
    assert_eq!(path.longest_trail(), 1 + 6 + 3);
    assert!(path.connected(city("seattle"), city("denver")));
    assert!(!path.connected(city("seattle"), city("helena")));
    // A star at kansas_city: the trail takes the two longest arms.
    let star = graph(&[
        "denver_kansas_city",
        "kansas_city_omaha",
        "kansas_city_saint_louis",
        "kansas_city_oklahoma_city",
    ]);
    assert_eq!(star.longest_trail(), 4 + 2);
    // A triangle with two tails: four odd cities, so no trail uses all
    // five edges. Without atlanta_nashville (1) two odd cities remain:
    // washington-raleigh-atlanta-charleston-raleigh, 2 + 2 + 2 + 2 = 8;
    // raleigh repeats, no edge does.
    let lollipop = graph(&[
        "atlanta_charleston",
        "charleston_raleigh",
        "atlanta_raleigh",
        "raleigh_washington",
        "atlanta_nashville",
    ]);
    assert_eq!(lollipop.longest_trail(), 8);
    // Two triangles sharing raleigh (a figure eight): all six edges.
    let eight = graph(&[
        "atlanta_charleston",
        "charleston_raleigh",
        "atlanta_raleigh",
        "raleigh_washington",
        "pittsburgh_washington",
        "pittsburgh_raleigh",
    ]);
    assert_eq!(eight.longest_trail(), 12);
}

// US-202 U-8 and ties (contract 3.9): no bonus without routes; competition
// ranking 1, 2, 2, 4; the bonus breaks a tie on score and tickets.
#[test]
fn us202_ranking_ties_and_bonus() {
    let mut g = bare(4);
    g.players[0].score = 5;
    g.players[1].score = 3;
    g.players[2].score = 3;
    g.players[3].score = 1;
    g.final_scoring(Condition::TurnLimit);
    assert_eq!(g.outcome().unwrap().ranks, vec![1, 2, 2, 4]);
    assert!(g.players.iter().all(|p| !p.longest_bonus));

    // Seats 2 and 3 tie on the trail (6): both get the bonus.
    let mut g = bare(3);
    g.claimed_by[route("calgary_winnipeg").index()] = 2;
    g.claimed_by[route("duluth_helena").index()] = 3;
    g.players[0].score = 25;
    g.players[1].score = 15;
    g.players[2].score = 15;
    g.final_scoring(Condition::TurnLimit);
    assert_eq!(g.score(2), Some(25));
    assert_eq!(g.score(3), Some(25));
    assert_eq!(g.outcome().unwrap().ranks, vec![3, 1, 1]);

    // Unfinished tickets cost their points; the bonus goes to the longest
    // trail even when its owner ends lower.
    let mut g = bare(2);
    g.claimed_by[route("atlanta_nashville").index()] = 1;
    g.players[0].score = 1;
    g.players[0].tickets.insert(1); // atlanta_new_york (6): not connected
    g.claimed_by[route("calgary_helena").index()] = 2;
    g.claimed_by[route("boston_montreal").index()] = 2;
    g.players[1].score = 6;
    g.players[1].tickets.insert(0); // atlanta_montreal (9): not connected
    g.players[1].tickets.insert(5); // calgary_salt_lake_city (7): not connected
    g.final_scoring(Condition::TurnLimit);
    // Seat 1: 1 - 6 = -5, trail 1. Seat 2: 6 - 9 - 7 + 10 = 0, trail 4.
    assert_eq!(g.score(1), Some(-5));
    assert_eq!(g.score(2), Some(0));
    assert_eq!(g.longest_bonus(2), Some(true));
    assert_eq!(g.tickets_completed(2), Some(0));
    assert_eq!(g.outcome().unwrap().ranks, vec![2, 1]);

    let mut g = bare(2);
    g.claimed_by[route("atlanta_nashville").index()] = 1;
    g.claimed_by[route("atlanta_raleigh").index()] = 2;
    g.players[0].score = 3;
    g.players[1].tickets_completed = 0;
    g.final_scoring(Condition::TurnLimit);
    // Seat 1: 3, trail 1; seat 2: 0 + 10 (trail 2) = 10.
    assert_eq!(g.score(1), Some(3));
    assert_eq!(g.score(2), Some(10));
    assert_eq!(g.outcome().unwrap().ranks, vec![2, 1]);
}

// US-202: equal score, tickets decide, then the bonus (contract 3.9, 4).
#[test]
fn us202_tie_break_order() {
    // Ticket denver_el_paso (4 points) through denver_santa_fe and
    // el_paso_santa_fe.
    let mut g = bare(2);
    g.claimed_by[route("denver_santa_fe").index()] = 1;
    g.claimed_by[route("el_paso_santa_fe").index()] = 1;
    g.players[0].tickets.insert(10); // denver_el_paso, 4 points
    g.players[0].score = 0;
    // Seat 2 has the longest trail (6).
    g.claimed_by[route("calgary_winnipeg").index()] = 2;
    g.players[1].score = -2;
    g.final_scoring(Condition::TurnLimit);
    assert_eq!(g.tickets_completed(1), Some(1));
    assert_eq!(g.score(1), Some(4));
    assert_eq!(g.score(2), Some(8));
    assert_eq!(g.outcome().unwrap().ranks, vec![2, 1]);

    // Same score: the completed ticket wins over the bonus.
    let mut g = bare(2);
    g.claimed_by[route("denver_santa_fe").index()] = 1;
    g.claimed_by[route("el_paso_santa_fe").index()] = 1;
    g.players[0].tickets.insert(10);
    g.players[0].score = 6;
    g.claimed_by[route("calgary_winnipeg").index()] = 2;
    g.players[1].score = 0;
    g.final_scoring(Condition::TurnLimit);
    assert_eq!(g.score(1), Some(10));
    assert_eq!(g.score(2), Some(10));
    assert_eq!(g.outcome().unwrap().ranks, vec![1, 2]);

    // Same score and tickets: the bonus wins.
    let mut g = bare(2);
    g.claimed_by[route("calgary_winnipeg").index()] = 2;
    g.players[0].score = 10;
    g.final_scoring(Condition::TurnLimit);
    assert_eq!(g.score(2), Some(10));
    assert_eq!(g.outcome().unwrap().ranks, vec![2, 1]);
}
