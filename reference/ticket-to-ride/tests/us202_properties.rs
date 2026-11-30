//! US-202 E-1 E-2 N-1 N-8: property tests of the reference implementation
//! through its public API only (written without reading the source).
//!
//! - every legal action applies; every other candidate of the action domain
//!   is rejected with the right error and leaves the state unchanged;
//! - the legal list is in canonical order (contract 3.7), without duplicates,
//!   never empty in a live state, `pass` only alone;
//! - components are constant (110 train cards with 12 per colour and 14
//!   locomotives, 30 tickets) and in exactly one zone;
//! - counters agree with claimed routes (trains, route points, twin rule);
//! - games end within `max_turns`; the final scoring agrees with an
//!   independent computation of `connected` and `longest_trail` (3.9);
//! - determinism: `apply` is pure, replay gives the same state.

use std::collections::BTreeSet;

use proptest::prelude::*;
use rs_reference_ttr::driver::{self, Driver};
use rs_reference_ttr::{
    Action, ActionKind, Color, ErrorKind, Game, Params, Route, Step, Ticket, card_face, new_game,
};

const ALL_KEEPS: [(bool, bool, bool); 8] = [
    (false, false, false),
    (false, false, true),
    (false, true, false),
    (false, true, true),
    (true, false, false),
    (true, false, true),
    (true, true, false),
    (true, true, true),
];

/// Every candidate of the action domain of contract 3.7 (7021 kinds), in
/// canonical order of the step lists.
fn all_kinds() -> Vec<ActionKind> {
    let mut v = Vec::with_capacity(7021);
    for face in Color::ALL {
        v.push(ActionKind::DrawFaceUp { face });
    }
    v.push(ActionKind::DrawFromDeck);
    for route in Route::all() {
        for face in Color::ALL {
            for locomotives in 0..=6 {
                v.push(ActionKind::ClaimRoute {
                    route,
                    face,
                    locomotives,
                });
            }
        }
    }
    v.push(ActionKind::DrawTickets);
    for (keep_1, keep_2, keep_3) in ALL_KEEPS {
        v.push(ActionKind::KeepTickets {
            keep_1,
            keep_2,
            keep_3,
        });
    }
    v.push(ActionKind::Pass);
    v
}

/// Canonical sort key of contract 3.7 computed here from the domains, not
/// from the crate's `Ord`.
fn canonical_key(step: Step, kind: &ActionKind) -> (u32, usize, usize, u32, u32) {
    let keep_rank = |a: bool, b: bool, c: bool| u32::from(a) * 4 + u32::from(b) * 2 + u32::from(c);
    match (step, kind) {
        (
            _,
            ActionKind::KeepTickets {
                keep_1,
                keep_2,
                keep_3,
            },
        ) => (0, 0, 0, 0, keep_rank(*keep_1, *keep_2, *keep_3)),
        (_, ActionKind::DrawFaceUp { face }) => (1, 0, face.index(), 0, 0),
        (_, ActionKind::DrawFromDeck) => (2, 0, 0, 0, 0),
        (
            _,
            ActionKind::ClaimRoute {
                route,
                face,
                locomotives,
            },
        ) => (3, route.index(), face.index(), *locomotives, 0),
        (_, ActionKind::DrawTickets) => (4, 0, 0, 0, 0),
        (_, ActionKind::Pass) => (5, 0, 0, 0, 0),
    }
}

fn seats(game: &Game) -> std::ops::RangeInclusive<u32> {
    1..=game.player_count()
}

/// Structural invariants that must hold in every reachable state.
fn check_state(game: &Game) -> Result<(), String> {
    let n = game.player_count();
    // Components: 110 train cards, each in exactly one zone, faces by id.
    let mut ids: Vec<u32> = game.train_deck_ids();
    ids.extend(game.market_ids());
    for s in seats(game) {
        ids.extend(game.hand_ids(s).ok_or("hand_ids")?);
    }
    let discard_n = game.discard().len();
    let distinct: BTreeSet<u32> = ids.iter().copied().collect();
    if distinct.len() != ids.len() {
        return Err(format!("a card id is in two zones: {ids:?}"));
    }
    if ids.len() + discard_n != 110 || game.train_card_total() != 110 {
        return Err(format!(
            "train cards: {} outside discard + {discard_n} discard, total() {}",
            ids.len(),
            game.train_card_total()
        ));
    }
    if ids.iter().any(|&id| id >= 110) {
        return Err(format!("card id out of range: {ids:?}"));
    }
    let mut per_face = [0u32; 10];
    let mut faces: Vec<Color> = game.train_deck();
    faces.extend(game.market());
    faces.extend(game.discard());
    for s in seats(game) {
        faces.extend(game.hand(s).ok_or("hand")?);
    }
    for f in &faces {
        per_face[f.index()] += 1;
    }
    let expected = [12, 12, 12, 12, 12, 12, 12, 12, 14, 0];
    if per_face != expected {
        return Err(format!(
            "cards per face {per_face:?}, expected {expected:?}"
        ));
    }
    // Faces and ids agree (contract 3.2: 12c + k, 96 + k).
    for (zone_ids, zone_faces) in [
        (game.train_deck_ids(), game.train_deck()),
        (game.market_ids(), game.market()),
    ] {
        let by_id: Vec<Option<Color>> = zone_ids.iter().map(|&id| card_face(id)).collect();
        let faces: Vec<Option<Color>> = zone_faces.into_iter().map(Some).collect();
        if by_id != faces {
            return Err(format!("faces do not match ids: {by_id:?} vs {faces:?}"));
        }
    }
    let market_ids = game.market_ids();
    if market_ids.windows(2).any(|w| w[0] >= w[1]) {
        return Err("market not in ascending id order".into());
    }
    if market_ids.len() > 5 {
        return Err("market over 5 cards".into());
    }
    if market_ids.len() < 5 && (!game.train_deck().is_empty() || discard_n != 0) {
        return Err(format!(
            "market of {} cards while the deck ({}) or the discard ({discard_n}) has cards",
            market_ids.len(),
            game.train_deck().len()
        ));
    }
    // Tickets: 30, each in exactly one zone.
    let mut tickets: Vec<Ticket> = game.ticket_deck();
    for s in seats(game) {
        tickets.extend(game.pending(s).ok_or("pending")?);
        tickets.extend(game.tickets(s).ok_or("tickets")?);
    }
    let distinct: BTreeSet<usize> = tickets.iter().map(|t| t.index()).collect();
    if tickets.len() != 30 || distinct.len() != 30 || game.ticket_total() != 30 {
        return Err(format!(
            "tickets: {} ({} distinct)",
            tickets.len(),
            distinct.len()
        ));
    }
    // Routes, trains, route points, twin rule.
    for s in seats(game) {
        let mine = game.routes_of(s);
        let len: u32 = mine.iter().map(|r| r.length()).sum();
        let pts: i32 = mine.iter().map(|r| r.points()).sum();
        if game.trains_left(s) != Some(45 - len) {
            return Err(format!(
                "seat {s}: trains_left {:?}, routes {len}",
                game.trains_left(s)
            ));
        }
        if game.route_score(s) != Some(pts) {
            return Err(format!(
                "seat {s}: route_score {:?}, routes {pts}",
                game.route_score(s)
            ));
        }
        if !game.is_terminal() && game.score(s) != Some(pts) {
            return Err(format!(
                "seat {s}: score during the game is not route points only (U-10)"
            ));
        }
        for r in &mine {
            if game.claimed_by(*r) != Some(s) {
                return Err(format!(
                    "routes_of({s}) lists {} owned by {:?}",
                    r.name(),
                    game.claimed_by(*r)
                ));
            }
            if let Some(t) = r.twin() {
                let other = game.claimed_by(t);
                if other == Some(s) {
                    return Err(format!("seat {s} owns both {} and {}", r.name(), t.name()));
                }
                if n <= 3 && other.is_some() {
                    return Err(format!(
                        "n = {n}: both {} and {} claimed",
                        r.name(),
                        t.name()
                    ));
                }
            }
        }
        let hand = game.hand(s).ok_or("hand")?;
        let snap = game.snapshot();
        let p = snap
            .players
            .get((s - 1) as usize)
            .ok_or("snapshot players")?;
        if p.hand as usize != hand.len()
            || Some(p.trains_left) != game.trains_left(s)
            || Some(p.score) != game.score(s)
            || p.tickets as usize != game.tickets(s).ok_or("tickets")?.len()
        {
            return Err(format!("snapshot of seat {s} disagrees with the getters"));
        }
    }
    let total_claimed: usize = seats(game).map(|s| game.routes_of(s).len()).sum();
    let snap = game.snapshot();
    if snap.claimed.len() != total_claimed
        || snap
            .claimed
            .iter()
            .any(|(r, o)| game.claimed_by(*r) != Some(*o))
        || snap
            .claimed
            .windows(2)
            .any(|w| w[0].0.index() >= w[1].0.index())
    {
        return Err("snapshot.claimed disagrees with claimed_by or is not in route order".into());
    }
    if snap.market_faces != game.market()
        || snap.market as usize != game.market().len()
        || snap.discard as usize != discard_n
        || snap.train_deck as usize != game.train_deck().len()
        || snap.current_player != game.current_player()
        || snap.step != game.step()
        || snap.turns != game.turns()
        || snap.players.len() != n as usize
    {
        return Err("snapshot disagrees with the getters".into());
    }
    // Turn structure (3.6).
    let cur = game.current_player();
    if !(1..=n).contains(&cur) {
        return Err(format!("current player {cur} of {n}"));
    }
    if !game.is_terminal() && game.turns() < n && game.step() != Step::ChooseTickets {
        return Err("opening turn not in choose_tickets".into());
    }
    if !game.is_terminal() {
        for s in seats(game) {
            let pend = game.pending(s).ok_or("pending")?;
            let may_hold = (s == cur && game.step() == Step::ChooseTickets)
                || (game.turns() < n && s > game.turns());
            if !pend.is_empty() && !may_hold {
                return Err(format!("seat {s} has pending tickets outside its choice"));
            }
            if pend.len() > 3 {
                return Err(format!("seat {s} has {} pending tickets", pend.len()));
            }
        }
    }
    if game.turns() > game.params().max_turns {
        return Err("turns over max_turns".into());
    }
    Ok(())
}

/// Legal list properties (3.7) at a live state.
fn check_legal_list(game: &Game) -> Result<Vec<Action>, String> {
    let legal = game.legal_actions();
    if game.is_terminal() {
        if !legal.is_empty() {
            return Err("legal actions after the end".into());
        }
        return Ok(legal);
    }
    if legal.is_empty() {
        return Err("no legal action in a live state".into());
    }
    let step = game.step();
    let keys: Vec<_> = legal.iter().map(|a| canonical_key(step, &a.kind)).collect();
    if keys.windows(2).any(|w| w[0] >= w[1]) {
        return Err(format!(
            "legal list not in canonical order or with duplicates: {:?}",
            legal.iter().map(Action::text).collect::<Vec<_>>()
        ));
    }
    let cur = game.current_player();
    if legal.iter().any(|a| a.player != cur) {
        return Err("a legal action of another seat".into());
    }
    if legal_for_disagrees(game, &legal) {
        return Err("legal_actions_for disagrees".into());
    }
    let has_pass = legal.iter().any(|a| a.kind == ActionKind::Pass);
    if has_pass && legal.len() != 1 {
        return Err("pass legal next to other actions (U-5)".into());
    }
    for a in &legal {
        let ok = match (step, a.kind) {
            (Step::ChooseTickets, ActionKind::KeepTickets { .. }) => true,
            (Step::ChooseTickets, _) => false,
            (_, ActionKind::KeepTickets { .. }) => false,
            (Step::SecondDraw, ActionKind::DrawFaceUp { face }) => face != Color::Locomotive,
            (Step::SecondDraw, ActionKind::DrawFromDeck) => true,
            (Step::SecondDraw, _) => false,
            (Step::Main, ActionKind::DrawFaceUp { face }) => face != Color::Gray,
            (Step::Main, ActionKind::ClaimRoute { face, .. }) => face != Color::Gray,
            (Step::Main, _) => true,
        };
        if !ok {
            return Err(format!("{} legal in step {}", a.text(), step.name()));
        }
    }
    Ok(legal)
}

/// True when `legal_actions_for` disagrees with `legal_actions`: the same
/// list for the current seat, empty for any other (also out of range).
fn legal_for_disagrees(game: &Game, legal: &[Action]) -> bool {
    let cur = game.current_player();
    [0, 1, 2, 3, 4, 5, 6, u32::MAX].into_iter().any(|s| {
        let got = game.legal_actions_for(s);
        if s == cur {
            got != legal
        } else {
            !got.is_empty()
        }
    })
}

/// Every candidate of the domain: legal ones apply, the others fail with
/// `IllegalAction` (or `NotCurrentPlayer`) and change nothing.
fn check_all_candidates(game: &Game, legal: &[Action]) -> Result<(), String> {
    let cur = game.current_player();
    let legal_set: BTreeSet<ActionKind> = legal.iter().map(|a| a.kind).collect();
    for kind in all_kinds() {
        let action = Action::new(cur, kind);
        let is_legal = legal_set.contains(&kind);
        if game.is_legal(&action) != is_legal {
            return Err(format!(
                "is_legal({}) != membership {is_legal}",
                action.text()
            ));
        }
        let mut copy = game.clone();
        match copy.apply_in_place(&action) {
            Ok(()) if is_legal => {
                if game.apply(&action).as_ref() != Ok(&copy) {
                    return Err(format!(
                        "apply and apply_in_place differ for {}",
                        action.text()
                    ));
                }
                check_state(&copy).map_err(|e| format!("after {}: {e}", action.text()))?;
            }
            Ok(()) => return Err(format!("illegal {} applied", action.text())),
            Err(e) if is_legal => return Err(format!("legal {} failed: {e}", action.text())),
            Err(e) => {
                if e.kind() != ErrorKind::IllegalAction {
                    return Err(format!(
                        "illegal {} gave {:?}, not IllegalAction",
                        action.text(),
                        e.kind()
                    ));
                }
                if &copy != game {
                    return Err(format!("failed {} changed the state", action.text()));
                }
            }
        }
    }
    // Another seat: never legal, NotCurrentPlayer, nothing changes.
    for other in seats(game).filter(|&s| s != cur) {
        for a in legal.iter().take(3) {
            let action = Action::new(other, a.kind);
            let mut copy = game.clone();
            let err = copy
                .apply_in_place(&action)
                .err()
                .ok_or_else(|| format!("seat {other} played {}", action.text()))?;
            if err.kind() != ErrorKind::NotCurrentPlayer || &copy != game || game.is_legal(&action)
            {
                return Err(format!(
                    "seat {other}: {:?} for {}",
                    err.kind(),
                    action.text()
                ));
            }
        }
    }
    Ok(())
}

/// How a test picks among legal actions.
#[derive(Clone, Copy, Debug)]
enum Pick {
    Random,
    First,
    Last,
    /// Draws whenever it can (empties the deck and the discard pile).
    Hoard,
}

fn choose(pick: Pick, legal: &[Action], r: u32) -> usize {
    let len = legal.len();
    match pick {
        Pick::Random => r as usize % len,
        Pick::First => 0,
        Pick::Last => len - 1,
        Pick::Hoard => legal
            .iter()
            .position(|a| a.kind == ActionKind::DrawFromDeck)
            .or_else(|| {
                legal
                    .iter()
                    .position(|a| matches!(a.kind, ActionKind::DrawFaceUp { .. }))
            })
            .unwrap_or(len - 1),
    }
}

fn pick_strategy() -> impl Strategy<Value = Pick> {
    prop_oneof![
        3 => Just(Pick::Random),
        1 => Just(Pick::First),
        1 => Just(Pick::Last),
        2 => Just(Pick::Hoard),
    ]
}

/// 48 cases in the gate; `PROPTEST_CASES` raises it for a long local run.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(48)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]

    // US-202 E-1 N-8: from random reachable states, every candidate of the
    // whole domain is either legal and applies, or fails with IllegalAction
    // without changing the state.
    #[test]
    fn us202_prop_every_candidate_applies_or_fails_cleanly(
        n in 2u32..=5,
        seed in any::<u64>(),
        pick in pick_strategy(),
        rolls in proptest::collection::vec(any::<u32>(), 0..260),
    ) {
        let mut game = new_game(n, seed, Params::default()).expect("new game");
        prop_assert_eq!(check_state(&game), Ok(()));
        for r in rolls {
            let legal = check_legal_list(&game).map_err(TestCaseError::fail)?;
            if legal.is_empty() {
                break;
            }
            let a = legal[choose(pick, &legal, r)];
            game.apply_in_place(&a).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(check_state(&game), Ok(()), "after {}", a.log_line());
        }
        let legal = check_legal_list(&game).map_err(TestCaseError::fail)?;
        if game.is_terminal() {
            let any = Action::new(game.current_player(), ActionKind::Pass);
            prop_assert_eq!(game.apply(&any).map_err(|e| e.kind()), Err(ErrorKind::GameOver));
        } else {
            prop_assert_eq!(check_all_candidates(&game, &legal), Ok(()));
        }
    }

    // US-202 E-2 N-1: whole games end within max_turns, every step keeps
    // the invariants, apply is pure, and replay gives the same state.
    #[test]
    fn us202_prop_games_end_and_replay(
        n in 2u32..=5,
        seed in any::<u64>(),
        pick in pick_strategy(),
        max_turns in prop_oneof![1u32..=12, 13u32..=300, Just(1000u32), Just(100_000u32)],
        roll_seed in any::<u64>(),
    ) {
        let mut params = Params::default();
        params.set("max_turns", i64::from(max_turns)).expect("max_turns");
        let start = new_game(n, seed, params).expect("new game");
        let mut game = start.clone();
        let mut actions = Vec::new();
        let mut r = roll_seed;
        let mut steps = 0u32;
        while !game.is_terminal() {
            let legal = check_legal_list(&game).map_err(TestCaseError::fail)?;
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let a = legal[choose(pick, &legal, (r >> 33) as u32)];
            let before = game.clone();
            let next = game.apply(&a).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(&game, &before, "apply changed self");
            game = next;
            actions.push(a);
            steps += 1;
            prop_assert!(steps <= 2 * 100_000 + 10, "no end");
        }
        prop_assert_eq!(check_state(&game), Ok(()));
        prop_assert!(game.turns() <= max_turns);
        prop_assert_eq!(game.actions_applied() as usize, actions.len());
        check_final(&game).map_err(TestCaseError::fail)?;
        let replayed = driver::replay(n, seed, params, &actions)
            .map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(&replayed, &game);
    }
}

/// Final scoring and ranking (3.8, 3.9) recomputed here.
fn check_final(game: &Game) -> Result<(), String> {
    let fin = game.final_snapshot().ok_or("no final snapshot")?;
    let outcome = game.outcome().ok_or("no outcome")?;
    if &fin.outcome != outcome {
        return Err("final_snapshot.outcome != outcome()".into());
    }
    let n = game.player_count();
    let cond = outcome.condition.name();
    let ok_cond = match cond {
        "final_round" => game.end_turn() > 0 && game.turns() == game.end_turn(),
        "stalemate" => game.passes() >= n,
        "turn_limit" => game.turns() == game.params().max_turns,
        _ => false,
    };
    if !ok_cond {
        return Err(format!(
            "condition {cond} with turns {} end_turn {} passes {}",
            game.turns(),
            game.end_turn(),
            game.passes()
        ));
    }
    if fin.turns != game.turns()
        || fin.actions != game.actions_applied()
        || fin.players.len() != n as usize
    {
        return Err("final snapshot counters".into());
    }
    let mut longest = Vec::new();
    for s in seats(game) {
        let routes = game.routes_of(s);
        let p = fin.players.get((s - 1) as usize).ok_or("players")?;
        let mut score = game.route_score(s).ok_or("route_score")?;
        let mut done = 0;
        for t in game.tickets(s).ok_or("tickets")? {
            let (a, b) = t.cities();
            if connected(&routes, a.index(), b.index()) {
                score += t.points();
                done += 1;
            } else {
                score -= t.points();
            }
        }
        let lt = longest_trail(&routes);
        if p.tickets_completed != done || p.longest_path != lt {
            return Err(format!(
                "seat {s}: tickets_completed {} vs {done}, longest_path {} vs {lt}",
                p.tickets_completed, p.longest_path
            ));
        }
        longest.push((score, lt));
    }
    let best = longest.iter().map(|x| x.1).max().unwrap_or(0);
    let mut keys = Vec::new();
    for (i, (score, lt)) in longest.iter().enumerate() {
        let bonus = u32::from(best > 0 && *lt == best);
        let p = &fin.players[i];
        let expected = score + if bonus == 1 { 10 } else { 0 };
        if p.longest_bonus != bonus
            || p.score != expected
            || game.score(i as u32 + 1) != Some(expected)
        {
            return Err(format!(
                "seat {}: score {} vs {expected}, bonus {} vs {bonus}",
                i + 1,
                p.score,
                p.longest_bonus
            ));
        }
        keys.push((p.score, p.tickets_completed, p.longest_bonus));
    }
    let ranks: Vec<u32> = keys
        .iter()
        .map(|k| 1 + keys.iter().filter(|q| *q > k).count() as u32)
        .collect();
    if ranks != outcome.ranks {
        return Err(format!("ranks {:?} vs {:?}", outcome.ranks, ranks));
    }
    Ok(())
}

fn connected(routes: &[Route], a: usize, b: usize) -> bool {
    let mut seen = BTreeSet::from([a]);
    let mut todo = vec![a];
    while let Some(v) = todo.pop() {
        for r in routes {
            let (x, y) = r.cities();
            for (u, w) in [(x.index(), y.index()), (y.index(), x.index())] {
                if u == v && seen.insert(w) {
                    todo.push(w);
                }
            }
        }
    }
    seen.contains(&b)
}

fn longest_trail(routes: &[Route]) -> u32 {
    fn dfs(routes: &[Route], used: &mut Vec<bool>, v: usize, total: u32, best: &mut u32) {
        *best = (*best).max(total);
        for i in 0..routes.len() {
            if used[i] {
                continue;
            }
            let (x, y) = routes[i].cities();
            let next = if x.index() == v {
                y.index()
            } else if y.index() == v {
                x.index()
            } else {
                continue;
            };
            used[i] = true;
            dfs(routes, used, next, total + routes[i].length(), best);
            used[i] = false;
        }
    }
    let mut best = 0;
    let mut used = vec![false; routes.len()];
    for r in routes {
        let (x, y) = r.cities();
        for v in [x.index(), y.index()] {
            dfs(routes, &mut used, v, 0, &mut best);
        }
    }
    best
}

// US-202 E-2: the whole-game vectors of contract 5.2 through the public
// drivers (`driver::play`, `play_random`).
#[test]
fn us202_contract_5_2_vectors_through_drivers() {
    struct Row {
        driver: &'static str,
        n: u32,
        seed: u64,
        cond: &'static str,
        turns: u32,
        actions: u32,
        score: &'static [i32],
        ranks: &'static [u32],
    }
    let rows = [
        Row {
            driver: "random",
            n: 2,
            seed: 1,
            cond: "final_round",
            turns: 98,
            actions: 149,
            score: &[-65, -21],
            ranks: &[2, 1],
        },
        Row {
            driver: "random",
            n: 3,
            seed: 2,
            cond: "final_round",
            turns: 166,
            actions: 267,
            score: &[31, -85, -90],
            ranks: &[1, 2, 3],
        },
        Row {
            driver: "random",
            n: 4,
            seed: 3,
            cond: "final_round",
            turns: 189,
            actions: 295,
            score: &[-21, -24, -26, -70],
            ranks: &[1, 2, 3, 4],
        },
        Row {
            driver: "random",
            n: 5,
            seed: 4,
            cond: "final_round",
            turns: 228,
            actions: 359,
            score: &[-6, -40, 27, -54, -11],
            ranks: &[2, 4, 1, 5, 3],
        },
        Row {
            driver: "random",
            n: 2,
            seed: 42,
            cond: "final_round",
            turns: 103,
            actions: 158,
            score: &[-37, -149],
            ranks: &[1, 2],
        },
        Row {
            driver: "random",
            n: 4,
            seed: 42,
            cond: "final_round",
            turns: 197,
            actions: 302,
            score: &[-20, 6, -63, -46],
            ranks: &[2, 1, 4, 3],
        },
        Row {
            driver: "first",
            n: 2,
            seed: 1,
            cond: "final_round",
            turns: 136,
            actions: 217,
            score: &[53, 63],
            ranks: &[2, 1],
        },
        Row {
            driver: "first",
            n: 4,
            seed: 42,
            cond: "final_round",
            turns: 189,
            actions: 278,
            score: &[43, 0, 12, 54],
            ranks: &[2, 4, 3, 1],
        },
        Row {
            driver: "last",
            n: 3,
            seed: 2,
            cond: "final_round",
            turns: 140,
            actions: 225,
            score: &[-69, -47, -44],
            ranks: &[3, 2, 1],
        },
        Row {
            driver: "last",
            n: 5,
            seed: 4,
            cond: "final_round",
            turns: 210,
            actions: 334,
            score: &[-25, 1, -6, -28, 10],
            ranks: &[4, 2, 3, 5, 1],
        },
    ];
    for row in rows {
        let game = new_game(row.n, row.seed, Params::default()).expect("new game");
        let mut d = match row.driver {
            "random" => Driver::random(row.seed),
            "first" => Driver::first(),
            _ => Driver::last(),
        };
        let p = driver::play(game, &mut d).expect("play");
        let label = format!("{} n={} seed={}", row.driver, row.n, row.seed);
        let fin = p.game.final_snapshot().expect("final");
        assert_eq!(fin.outcome.condition.name(), row.cond, "{label}");
        assert_eq!(fin.turns, row.turns, "{label}");
        assert_eq!(fin.actions, row.actions, "{label}");
        assert_eq!(p.actions.len() as u32, row.actions, "{label}");
        let score: Vec<i32> = fin.players.iter().map(|x| x.score).collect();
        assert_eq!(score, row.score, "{label}");
        assert_eq!(fin.outcome.ranks, row.ranks, "{label}");
        check_final(&p.game).unwrap_or_else(|e| panic!("{label}: {e}"));
        if row.driver == "random" {
            let again =
                driver::play_random(row.n, row.seed, Params::default()).expect("play_random");
            assert_eq!(
                again, p,
                "{label}: play_random differs from play(Driver::random)"
            );
        }
    }
}

// US-202 N-1: setup is a pure function of (n, seed, params); different seeds
// give different decks.
#[test]
fn us202_setup_is_deterministic() {
    for n in 2..=5 {
        for seed in [0, 1, 42, u64::MAX, 1 << 63] {
            let a = new_game(n, seed, Params::default()).expect("a");
            let b = new_game(n, seed, Params::default()).expect("b");
            assert_eq!(a, b);
            assert_eq!(a.seed(), seed);
            assert_eq!(a.player_count(), n);
            assert_eq!(check_state(&a), Ok(()));
            assert_eq!(a.step(), Step::ChooseTickets);
            assert_eq!(
                (a.current_player(), a.turns(), a.passes(), a.end_turn()),
                (1, 0, 0, 0)
            );
            for s in 1..=n {
                assert_eq!(a.hand(s).map(|h| h.len()), Some(4));
                assert_eq!(a.pending(s).map(|h| h.len()), Some(3));
                assert_eq!(a.trains_left(s), Some(45));
            }
            assert_eq!(
                a.train_deck().len() + a.market().len() + a.discard().len() + 4 * n as usize,
                110
            );
            assert_eq!(a.ticket_deck().len(), 30 - 3 * n as usize);
            let c = new_game(n, seed ^ 1, Params::default()).expect("c");
            assert_ne!(
                a.train_deck_ids(),
                c.train_deck_ids(),
                "seed {seed} vs {}",
                seed ^ 1
            );
        }
    }
}
