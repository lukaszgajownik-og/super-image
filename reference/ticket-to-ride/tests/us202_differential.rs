//! US-202 E-2 E-4 N-1: differential test of the reference implementation
//! against the independent Python readings of the contract
//! (`docs/games/ticket-to-ride.md`, part 3).
//!
//! `tests/spec/us202_ttr_trace.py` plays games with `tests/spec/ttr_hand.py`
//! (written by the tester of US-207 from the contract only) and, with
//! `--cross`, checks it in lockstep against
//! `tests/spec/ttr_contract/ttr_contract.py` (the contract author's script
//! that produced the vectors of part 5). It prints, decision by decision, the
//! full legal list, the chosen action as the JSON of spec 12.1 and the state
//! after it. This test replays the trace on `rs-reference-ttr` and compares:
//!
//! - at every decision: the full list of legal actions, order included
//!   (contract 3.12 point 2);
//! - after every action: the snapshot of 3.12 point 1 and, stronger, the
//!   hidden zones (hands, pending and kept tickets, deck order, discard,
//!   ticket deck), `end_turn`, `passes` and the shuffle and market-reset
//!   counters;
//! - at the end: 3.12 point 3 and the route points before final scoring.
//!
//! Drivers: random (stream 1), first, last (contract 5.2), hoarders that
//! empty the deck, the discard pile and the ticket deck, a starved seat that
//! has to `pass`, small and large `max_turns`. `cards_per_draw` 1 and 3 are a
//! variant the contract does not fix; see `variant_cards_per_draw_*`.
//!
//! Written by the tester of US-202 without reading the reference source.
//! Runs the script with `python3 -I`; without Python 3.8+ the tests are
//! skipped unless `RULESMITH_REQUIRE_PYTHON=1` (set in CI).
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "host-side integration test: runs tests/spec/us202_ttr_trace.py as a child process"
)]

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use rs_reference_ttr::{Action, Game, Params, Snapshot, new_game};
use serde_json::{Value, json};

fn repo_root() -> PathBuf {
    // reference/ticket-to-ride -> repository root
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the repository root")
        .to_path_buf()
}

/// The first interpreter that runs and is Python 3.8 or newer.
fn python() -> Option<&'static str> {
    let found = ["python3", "python"].into_iter().find(|name| {
        Command::new(name)
            .args([
                "-I",
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)",
            ])
            .output()
            .is_ok_and(|out| out.status.success())
    });
    if found.is_none() {
        let required = std::env::var("RULESMITH_REQUIRE_PYTHON").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "RULESMITH_REQUIRE_PYTHON=1 but no python3 >= 3.8 was found"
        );
        eprintln!("skipped: python3 >= 3.8 not found, tests/spec/us202_ttr_trace.py did not run");
    }
    found
}

/// What one run of the script covered and where it disagreed.
#[derive(Default, Debug)]
struct Report {
    games: u32,
    decisions: u64,
    /// First disagreement of each game: `driver/n/seed/max_turns/cpd: ...`.
    mismatches: Vec<String>,
    /// The `stats` line of the script.
    stats: Value,
}

struct Current {
    label: String,
    game: Game,
    step: u64,
    failed: bool,
}

/// The reference state in the shape of the script's `snap`.
fn reference_snap(game: &Game) -> Value {
    let snapshot: Snapshot = game.snapshot();
    let seats = 1..=game.player_count();
    let faces = |v: Vec<rs_reference_ttr::Color>| -> Vec<&'static str> {
        v.into_iter().map(|c| c.name()).collect()
    };
    let tickets = |v: Vec<rs_reference_ttr::Ticket>| -> Vec<&'static str> {
        v.into_iter().map(|t| t.name()).collect()
    };
    json!({
        "current": snapshot.current_player,
        "step": snapshot.step.name(),
        "turns": snapshot.turns,
        "score": snapshot.players.iter().map(|p| p.score).collect::<Vec<_>>(),
        "trains_left": snapshot.players.iter().map(|p| p.trains_left).collect::<Vec<_>>(),
        "hand": snapshot.players.iter().map(|p| p.hand).collect::<Vec<_>>(),
        "tickets": snapshot.players.iter().map(|p| p.tickets).collect::<Vec<_>>(),
        "claimed": snapshot.claimed.iter().map(|(r, o)| json!([r.name(), o])).collect::<Vec<_>>(),
        "deck": snapshot.train_deck,
        "discard": snapshot.discard,
        "market": snapshot.market,
        "market_faces": faces(snapshot.market_faces.clone()),
        "hand_faces": seats.clone().map(|s| faces(game.hand(s).expect("seat"))).collect::<Vec<_>>(),
        "pending": seats.clone().map(|s| tickets(game.pending(s).expect("seat"))).collect::<Vec<_>>(),
        "kept": seats.clone().map(|s| tickets(game.tickets(s).expect("seat"))).collect::<Vec<_>>(),
        "deck_faces": faces(game.train_deck()),
        "discard_faces": faces(game.discard()),
        "ticket_deck": tickets(game.ticket_deck()),
        "end_turn": game.end_turn(),
        "passes": game.passes(),
        "shuffles": game.discard_shuffles(),
        "resets": game.market_resets(),
    })
}

/// The reference final values in the shape of the script's `final`.
fn reference_final(game: &Game) -> Value {
    let Some(fin) = game.final_snapshot() else {
        return json!(null);
    };
    let seats = 1..=game.player_count();
    json!({
        "condition": fin.outcome.condition.name(),
        "ranks": fin.outcome.ranks,
        "score": fin.players.iter().map(|p| p.score).collect::<Vec<_>>(),
        "route_points": seats.map(|s| game.route_score(s).expect("seat")).collect::<Vec<_>>(),
        "tickets_completed": fin.players.iter().map(|p| p.tickets_completed).collect::<Vec<_>>(),
        "longest_path": fin.players.iter().map(|p| p.longest_path).collect::<Vec<_>>(),
        "longest_bonus": fin.players.iter().map(|p| p.longest_bonus).collect::<Vec<_>>(),
        "turns": fin.turns,
        "actions": fin.actions,
        "shuffles": game.discard_shuffles(),
        "resets": game.market_resets(),
    })
}

/// Keys whose values differ, with both values (reference first).
fn diff_objects(reference: &Value, oracle: &Value) -> String {
    let mut out = String::new();
    let (Some(r), Some(o)) = (reference.as_object(), oracle.as_object()) else {
        let _ = write!(out, "reference {reference} vs oracle {oracle}");
        return out;
    };
    for (key, ov) in o {
        let rv = r.get(key).unwrap_or(&Value::Null);
        if rv != ov {
            let _ = write!(out, "\n    {key}: reference {rv} vs oracle {ov}");
        }
    }
    out
}

/// First difference of two legal lists, with context.
fn diff_lists(reference: &[String], oracle: &[String]) -> String {
    let first = reference
        .iter()
        .zip(oracle)
        .position(|(r, o)| r != o)
        .unwrap_or(reference.len().min(oracle.len()));
    let window = |v: &[String]| -> Vec<String> {
        v.iter()
            .skip(first.saturating_sub(2))
            .take(5)
            .cloned()
            .collect()
    };
    format!(
        "lengths reference {} vs oracle {}; first difference at index {first}:\n    reference {:?}\n    oracle    {:?}",
        reference.len(),
        oracle.len(),
        window(reference),
        window(oracle),
    )
}

fn params(max_turns: i64, cards_per_draw: i64) -> Params {
    let mut p = Params::default();
    p.set("max_turns", max_turns).expect("max_turns in range");
    p.set("cards_per_draw", cards_per_draw)
        .expect("cards_per_draw in range");
    p
}

fn handle_line(line: &str, cur: &mut Option<Current>, report: &mut Report) {
    let msg: Value = serde_json::from_str(line.trim())
        .unwrap_or_else(|e| panic!("bad line from the script ({e}): {line}"));
    let kind = msg["t"].as_str().unwrap_or("");
    if kind == "game" {
        let n = msg["n"].as_u64().expect("n") as u32;
        let seed = msg["seed"].as_u64().expect("seed");
        let mt = msg["max_turns"].as_i64().expect("max_turns");
        let cpd = msg["cards_per_draw"].as_i64().expect("cards_per_draw");
        let label = format!(
            "{}/{n}/{seed}/{mt}/{cpd}",
            msg["driver"].as_str().unwrap_or("?")
        );
        let game = new_game(n, seed, params(mt, cpd))
            .unwrap_or_else(|e| panic!("{label}: new_game failed: {e}"));
        report.games += 1;
        *cur = Some(Current {
            label,
            game,
            step: 0,
            failed: false,
        });
        return;
    }
    if kind == "stats" {
        report.stats = msg;
        return;
    }
    let Some(c) = cur.as_mut() else {
        panic!("line before the first game: {line}");
    };
    if c.failed {
        return;
    }
    let mut fail = |c: &mut Current, what: String| {
        c.failed = true;
        report
            .mismatches
            .push(format!("{} decision {}: {what}", c.label, c.step));
    };
    match kind {
        "setup" | "after" => {
            let mine = reference_snap(&c.game);
            if mine != msg["snap"] {
                let d = diff_objects(&mine, &msg["snap"]);
                fail(c, format!("state after the {kind} differs:{d}"));
            }
        }
        "decide" => {
            report.decisions += 1;
            if c.game.is_terminal() {
                fail(c, "the reference ended the game, the oracle did not".into());
                return;
            }
            let legal = c.game.legal_actions();
            let mine: Vec<String> = legal.iter().map(Action::text).collect();
            let oracle: Vec<String> = msg["legal"]
                .as_array()
                .expect("legal")
                .iter()
                .map(|v| v.as_str().expect("text").to_owned())
                .collect();
            if mine != oracle {
                let d = diff_lists(&mine, &oracle);
                fail(c, format!("legal actions differ: {d}"));
                return;
            }
            let seat = c.game.current_player();
            if let Some(bad) = legal.iter().find(|a| a.player != seat) {
                fail(
                    c,
                    format!("legal action of another seat: {}", bad.log_line()),
                );
                return;
            }
            let pick = msg["pick"].as_u64().expect("pick") as usize;
            let action = match Action::from_json(&msg["act"]) {
                Ok(a) => a,
                Err(e) => {
                    fail(
                        c,
                        format!("the oracle's action JSON is rejected: {e} ({})", msg["act"]),
                    );
                    return;
                }
            };
            if legal.get(pick) != Some(&action) {
                fail(
                    c,
                    format!("JSON {} does not parse to legal[{pick}]", msg["act"]),
                );
                return;
            }
            if let Err(e) = c.game.apply_in_place(&action) {
                fail(c, format!("apply({}) failed: {e}", action.log_line()));
                return;
            }
            c.step += 1;
        }
        "end" => {
            if !c.game.is_terminal() {
                fail(c, "the oracle ended the game, the reference did not".into());
                return;
            }
            let mine = reference_final(&c.game);
            if mine != msg["final"] {
                let d = diff_objects(&mine, &msg["final"]);
                fail(c, format!("final values differ:{d}"));
                return;
            }
            if !c.game.legal_actions().is_empty() {
                fail(c, "legal actions after the end".into());
            }
        }
        other => panic!("unknown line kind {other:?}: {line}"),
    }
}

/// Runs the script on `games` and replays every trace on the reference.
/// `None` when Python is missing (and not required).
fn run(cross: bool, games: &[&str]) -> Option<Report> {
    let python = python()?;
    let root = repo_root();
    let script = root.join("tests").join("spec").join("us202_ttr_trace.py");
    let mut cmd = Command::new(python);
    cmd.arg("-I").arg(&script);
    if cross {
        cmd.arg("--cross");
    }
    let mut child = cmd
        .args(games)
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {python} {}: {e}", script.display()));
    let stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    // Drain stderr on a thread so that a chatty failure cannot block stdout.
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut report = Report::default();
    let mut cur = None;
    for line in BufReader::new(stdout).lines() {
        let line = line.expect("read a line of the script");
        if line.trim().is_empty() {
            continue;
        }
        handle_line(&line, &mut cur, &mut report);
    }
    let status = child.wait().expect("wait for the script");
    let err = err_thread.join().unwrap_or_default();
    assert!(
        status.success(),
        "{python} -I tests/spec/us202_ttr_trace.py failed ({status}):\n{err}"
    );
    assert!(
        report.stats.is_object(),
        "the script ended without its stats line:\n{err}"
    );
    eprintln!(
        "us202_ttr_trace.py {games:?}: {} games, {} decisions, stats {}",
        report.games, report.decisions, report.stats
    );
    Some(report)
}

fn assert_agree(report: &Report, expected_games: u32) {
    assert!(
        report.mismatches.is_empty(),
        "reference and oracle disagree in {} of {} games:\n{}",
        report.mismatches.len(),
        report.games,
        report.mismatches.join("\n")
    );
    assert_eq!(report.games, expected_games, "games replayed");
}

// US-202 E-2 E-4: contract 5.2 drivers, n = 2..5, default parameters; covers
// keep_tickets from fewer than 3 tickets and both routes of a double pair
// claimed (n >= 4, contract 3.7 condition 2).
#[test]
fn us202_diff_random_driver_all_player_counts() {
    if let Some(r) = run(
        false,
        &[
            "random/2/1..4/1000/2",
            "random/3/1..3/1000/2",
            "random/4/1..3/1000/2",
            "random/5/1..3/1000/2",
            "random/2/42/1000/2",
            "random/4/42/1000/2",
            "random/5/18446744073709551615/1000/2",
        ],
    ) {
        assert_agree(&r, 16);
        for key in ["keep_from_fewer_than_3", "twins_both_claimed"] {
            assert!(
                r.stats[key].as_u64().unwrap_or(0) > 0,
                "coverage: no {key}: {}",
                r.stats
            );
        }
    }
}

// US-202 E-2 E-4: "first" (market cards first, locomotives stay: resets and
// reshuffles, hands over 1000 legal actions) and "last" drivers.
#[test]
fn us202_diff_first_and_last_drivers() {
    if let Some(r) = run(
        false,
        &[
            "first/2/1/1000/2",
            "first/4/42/1000/2",
            "first/5/9/1000/2",
            "last/3/2/1000/2",
            "last/5/4/1000/2",
            "last/2/0/1000/2",
        ],
    ) {
        assert_agree(&r, 6);
        assert!(
            r.stats["max_legal"].as_u64().unwrap_or(0) > 1000,
            "the first driver should reach a step with over 1000 legal actions: {}",
            r.stats
        );
    }
}

// US-202 E-2 E-4: hamsters empty the deck, the discard pile and the ticket
// deck: lazy reshuffles (U-2), several reshuffles in one action, partial
// market, market resets up to the cap of three (U-3), draw_from_deck
// illegal, a drawing turn cut short by `can_draw_second()` (U-9).
#[test]
fn us202_diff_hoarding_drivers() {
    if let Some(r) = run(
        false,
        &[
            "hoard/2/1/1000/2",
            "hoard/4/2/1000/2",
            "hoard_claim/3/5/1000/2",
            "mixed/5/7/1000/2",
        ],
    ) {
        assert_agree(&r, 4);
        for key in [
            "deck_and_discard_empty",
            "ticket_deck_empty",
            "partial_market",
            "multi_shuffle_actions",
            "resets",
            "reset_cap_hit",
            "draw_ends_turn_early",
        ] {
            assert!(
                r.stats[key].as_u64().unwrap_or(0) > 0,
                "coverage: no {key} in the hoarding games: {}",
                r.stats
            );
        }
    }
}

// US-202 E-2 E-4 U-5 U-6: a starved seat (it claims at once, the others
// hoard every card) has no legal action but `pass`; `last/3/1006` ends in a
// stalemate (every seat passes in a row), found by the long run.
#[test]
fn us202_diff_starved_seat_passes() {
    if let Some(r) = run(
        false,
        &[
            "split-hoard_claim-hoard/3/0..1/1000/2",
            "split-hoard_claim-hoard/4/0/1000/2",
            "last/3/1006/1000/2",
        ],
    ) {
        assert_agree(&r, 4);
        assert!(
            r.stats["pass"].as_u64().unwrap_or(0) > 0,
            "coverage: no pass action: {}",
            r.stats
        );
        assert_eq!(
            r.stats["conditions"]["stalemate"].as_u64(),
            Some(1),
            "coverage: stalemate: {}",
            r.stats
        );
    }
}

// US-202 E-2 E-4 U-7: max_turns from 1 (the game ends in the opening turns,
// with tickets still pending) to 100_000.
#[test]
fn us202_diff_max_turns_small_and_large() {
    if let Some(r) = run(
        false,
        &[
            "random/2/3/1/2",
            "random/5/3/1/2",
            "last/5/3/2/2",
            "random/3/4/2/2",
            "random/3/4/3/2",
            "random/4/5/4/2",
            "first/4/5/5/2",
            "random/5/6/6/2",
            "random/2/7/40/2",
            "hoard/3/8/60/2",
            "random/4/9/100/2",
            "random/2/10/100000/2",
            "hoard/5/11/100000/2",
        ],
    ) {
        assert_agree(&r, 13);
        assert!(
            r.stats["conditions"]["turn_limit"].as_u64().unwrap_or(0) >= 10,
            "coverage: turn_limit: {}",
            r.stats
        );
    }
}

// US-202: the two Python readings agree with each other (the script stops
// otherwise) and with the reference.
#[test]
fn us202_diff_cross_checked_with_contract_script() {
    if let Some(r) = run(
        true,
        &[
            "random/2/20..22/1000/2",
            "last/4/23/1000/2",
            "random/5/24/1000/2",
        ],
    ) {
        assert_agree(&r, 5);
        assert_eq!(r.stats["cross_games"].as_u64(), Some(5), "{}", r.stats);
    }
}

// US-202 orchestrator decision 1: the variant `cards_per_draw` = 1 and 3.
// The contract does not fix its turn flow; the oracle reads it as "up to
// `cards_per_draw` cards, a face-up locomotive only as the first card and
// then alone, every later card like the second one". The reference documents
// the same reading on `Params::cards_per_draw`, so the two must agree.
#[test]
fn us202_variant_cards_per_draw_1() {
    if let Some(r) = run(
        false,
        &[
            "random/2/1..2/1000/1",
            "random/4/3/1000/1",
            "first/3/4/1000/1",
            "hoard/2/5/1000/1",
        ],
    ) {
        assert_agree(&r, 5);
    }
}

#[test]
fn us202_variant_cards_per_draw_3_and_5() {
    if let Some(r) = run(
        false,
        &[
            "random/3/1..2/1000/3",
            "random/5/3/1000/3",
            "last/4/4/1000/3",
            "hoard/2/5/1000/3",
            "random/2/6/1000/5",
            "hoard/3/7/1000/5",
        ],
    ) {
        assert_agree(&r, 7);
    }
}

/// Long run for the report, not part of the gate:
/// `US202_DIFF_SEEDS=200 cargo test --release -p rs-reference-ttr --test
/// us202_differential -- --ignored --nocapture`. Runs one script per
/// (driver, n, variant) in parallel.
#[test]
#[ignore = "long differential run; set US202_DIFF_SEEDS"]
fn us202_diff_long_run() {
    let seeds: u64 = std::env::var("US202_DIFF_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(50);
    let mut jobs: Vec<(bool, String)> = Vec::new();
    for driver in ["random", "first", "last", "hoard", "hoard_claim", "mixed"] {
        for n in 2..=5 {
            let hi = if driver == "random" || driver == "mixed" {
                seeds
            } else {
                seeds.div_ceil(5)
            };
            jobs.push((
                false,
                format!("{driver}/{n}/1000..{}/1000/2", 1000 + hi - 1),
            ));
        }
    }
    for n in 2..=5 {
        jobs.push((
            false,
            format!(
                "split-hoard_claim-hoard/{n}/0..{}/1000/2",
                seeds.div_ceil(5)
            ),
        ));
        jobs.push((false, format!("random/{n}/0..{}/{}/2", seeds - 1, 10 * n)));
        jobs.push((
            true,
            format!("random/{n}/5000..{}/1000/2", 5000 + seeds.div_ceil(5)),
        ));
        for cpd in [1, 3] {
            jobs.push((
                false,
                format!("random/{n}/2000..{}/1000/{cpd}", 2000 + seeds.div_ceil(2)),
            ));
            jobs.push((
                false,
                format!("hoard/{n}/3000..{}/1000/{cpd}", 3000 + seeds.div_ceil(10)),
            ));
        }
    }
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get());
    let jobs = std::sync::Mutex::new(jobs);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let job = jobs.lock().expect("lock").pop();
                    let Some((cross, spec)) = job else { break };
                    let r = run(cross, &[spec.as_str()]);
                    results.lock().expect("lock").push((spec, r));
                }
            });
        }
    });
    let results = results.into_inner().expect("lock");
    let mut games = 0;
    let mut decisions = 0;
    let mut bad = Vec::new();
    for (_, r) in &results {
        let Some(r) = r else { return };
        games += r.games;
        decisions += r.decisions;
        bad.extend(r.mismatches.iter().cloned());
    }
    eprintln!(
        "long run: {games} games, {decisions} decisions, {} mismatches",
        bad.len()
    );
    assert!(bad.is_empty(), "mismatches:\n{}", bad.join("\n"));
}
