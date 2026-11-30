//! US-106 E-1 E-7 N-1: the engine against the independent interpreters of
//! the spec checker (tests/spec/rsm_exec.py and tests/spec/rsm_engine.py).
//!
//! `tests/engine_runs.py` plays Nim, War and `tests/data/features.rsm` (a
//! test game with triggers, costs, a graph, `roll` and `by_score`) with
//! those interpreters and exports every state of each run to
//! `tests/data/engine_runs.json`: the legal actions in canonical order, the
//! chosen action, a digest of the whole state, full states, violated
//! invariants, observations and the outcome. The engine plays the same runs
//! (same seed, same policy over its own legal actions) and must agree on
//! every one of them. With Python available, the committed export is
//! checked to be up to date.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "host-side integration test: runs tests/engine_runs.py"
)]

mod common;

use std::collections::BTreeMap;
use std::process::Command;

use rs_engine::rng::Rng;
use rs_engine::{ArgValue, ParamValue, State, StateSnapshot};
use serde_json::{Value, json};

const RUNS: &str = include_str!("data/engine_runs.json");

fn runs() -> Value {
    serde_json::from_str(RUNS).expect("engine_runs.json is JSON")
}

fn key_json(k: Option<&ArgValue>) -> Value {
    k.map_or(Value::Null, |k| serde_json::to_value(k).expect("key"))
}

/// The state in the shape of `state_json` of engine_runs.py.
fn state_json(s: &StateSnapshot) -> Value {
    json!({
        "current": s.current_player,
        "step": s.step,
        "turns": s.turns,
        "rng": s.rng,
        "zones": s.zones.iter().map(|z| json!([z.zone, key_json(z.key.as_ref()), z.ids])).collect::<Vec<_>>(),
        "counters": s.counters.iter().map(|c| json!([c.counter, key_json(c.key.as_ref()), c.value])).collect::<Vec<_>>(),
        "outcome": serde_json::to_value(&s.outcome).expect("outcome"),
    })
}

fn key_text(k: Option<&ArgValue>) -> String {
    match k {
        None => "-".to_owned(),
        Some(ArgValue::Int(v)) => v.to_string(),
        Some(ArgValue::Bool(b)) => b.to_string(),
        Some(ArgValue::Name(n)) => n.clone(),
        Some(ArgValue::Cell { x, y }) => format!("{x},{y}"),
    }
}

fn join<T: ToString>(items: impl IntoIterator<Item = T>, sep: &str) -> String {
    items
        .into_iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(sep)
}

/// `digest` of engine_runs.py: FNV-1a 64 of a canonical text of the state.
fn digest(s: &StateSnapshot) -> String {
    let mut parts = vec![
        format!("c={}", s.current_player),
        format!("s={}", s.step),
        format!("t={}", s.turns),
        format!("r={}", join(s.rng, ",")),
        format!(
            "z={}",
            join(
                s.zones.iter().map(|z| format!(
                    "{}/{}:{}",
                    z.zone,
                    key_text(z.key.as_ref()),
                    join(&z.ids, ",")
                )),
                "|"
            )
        ),
        format!(
            "k={}",
            join(
                s.counters.iter().map(|c| format!(
                    "{}/{}:{}",
                    c.counter,
                    key_text(c.key.as_ref()),
                    c.value
                )),
                "|"
            )
        ),
    ];
    parts.push(match &s.outcome {
        None => "o=-".to_owned(),
        Some(o) => format!(
            "o={}/{}/{}",
            o.condition,
            key_text(o.key.as_ref()),
            join(&o.ranks, ",")
        ),
    });
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.join(";").bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn overrides_of(run: &Value) -> BTreeMap<String, ParamValue> {
    run["overrides"]
        .as_object()
        .expect("overrides")
        .iter()
        .map(|(k, v)| {
            let v = match v {
                Value::Bool(b) => ParamValue::Bool(*b),
                other => ParamValue::Int(other.as_i64().expect("int override")),
            };
            (k.clone(), v)
        })
        .collect()
}

/// Plays one exported run with the engine; returns the differences.
fn replay(run: &Value) -> Vec<String> {
    let game = run["game"].as_str().expect("game");
    let seed = run["seed"].as_u64().expect("seed");
    let players = u32::try_from(run["players"].as_u64().expect("players")).expect("u32");
    let label = format!("{game} players {players} seed {seed} {}", run["overrides"]);
    let mut out = Vec::new();
    let rules = common::rules(game);
    let mut state = match rs_engine::new_game(&rules, players, seed, &overrides_of(run)) {
        Ok(s) => s,
        Err(e) => return vec![format!("{label}: new_game: {e}")],
    };
    let mut bot = Rng::stream(seed, 1);
    let mut states: Vec<State> = Vec::new();
    let steps = run["steps"].as_array().expect("steps");
    for (i, step) in steps.iter().enumerate() {
        let at = format!("{label}, state {i}");
        let snap = state.snapshot();
        if let Some(expected) = step.get("state") {
            let got = state_json(&snap);
            if got != *expected {
                out.push(format!(
                    "{at}: state\n    engine {got}\n    python {expected}"
                ));
                return out;
            }
        }
        if digest(&snap) != step["digest"] {
            out.push(format!("{at}: digest differs, state {}", state_json(&snap)));
            return out;
        }
        if let Some(expected) = step.get("invariants") {
            let got = rs_engine::check_invariants(&state).map(|v| json!(v));
            if got.as_ref().ok() != Some(expected) {
                out.push(format!("{at}: invariants {got:?}, python {expected}"));
            }
        }
        let legal = match rs_engine::legal_actions(&state, state.current_player()) {
            Ok(l) => l,
            Err(e) => {
                out.push(format!("{at}: legal_actions: {e}"));
                return out;
            }
        };
        if Some(legal.len() as u64) != step["legal_count"].as_u64() {
            out.push(format!(
                "{at}: {} legal actions, python {}: {:?}",
                legal.len(),
                step["legal_count"],
                legal.iter().map(ToString::to_string).collect::<Vec<_>>()
            ));
            return out;
        }
        if let Some(expected) = step.get("legal") {
            let got = serde_json::to_value(&legal).expect("actions");
            if got != *expected {
                out.push(format!(
                    "{at}: legal actions\n    engine {got}\n    python {expected}"
                ));
                return out;
            }
        }
        states.push(state.clone());
        if legal.is_empty() {
            if i + 1 != steps.len() {
                out.push(format!("{at}: no legal action, python goes on"));
            }
            break;
        }
        let pick = match run["policy"].as_str() {
            Some("first") => 0,
            _ => usize::try_from(bot.uniform(legal.len() as u64).expect("uniform")).expect("usize"),
        };
        let action = &legal[pick];
        if let Some(expected) = step.get("chosen")
            && serde_json::to_value(action).expect("action") != *expected
        {
            out.push(format!("{at}: chose {action}, python {expected}"));
            return out;
        }
        state = match rs_engine::apply(&state, action) {
            Ok(s) => s,
            Err(e) => {
                out.push(format!("{at}: apply {action}: {e}"));
                return out;
            }
        };
    }
    let outcome = serde_json::to_value(rs_engine::outcome(&state)).expect("outcome");
    if outcome != run["outcome"] {
        out.push(format!(
            "{label}: outcome {outcome}, python {}",
            run["outcome"]
        ));
    }
    if Some(state.turns()) != run["turns"].as_i64() {
        out.push(format!(
            "{label}: {} turns, python {}",
            state.turns(),
            run["turns"]
        ));
    }
    for o in run["observations"].as_array().expect("observations") {
        let i = usize::try_from(o["step"].as_u64().expect("step")).expect("usize");
        let p = u32::try_from(o["player"].as_u64().expect("player")).expect("u32");
        let got = serde_json::to_value(rs_engine::observation(&states[i], p)).expect("observation");
        if got != o["observation"] {
            out.push(format!(
                "{label}, state {i}, seat {p}: observation\n    engine {got}\n    python {}",
                o["observation"]
            ));
        }
    }
    out
}

// US-106 E-1 E-7 N-1: every exported run of Nim, War and the feature game:
// same legal actions in the same order (section 10.3), same states after
// setup and after every action (sections 7 - 11), same invariants, same
// observations (section 12.2) and outcome (section 12.3).
#[test]
fn engine_agrees_with_the_python_interpreters_on_every_state() {
    let runs = runs();
    let runs = runs["runs"].as_array().expect("runs");
    let mut failures = Vec::new();
    let mut states = 0;
    for run in runs {
        states += run["steps"].as_array().map_or(0, Vec::len);
        failures.extend(replay(run));
    }
    assert!(failures.is_empty(), "\n  {}", failures.join("\n  "));
    assert!(states > 5_000, "only {states} states compared");
}

// US-106: the export covers what the comparison needs to mean something:
// both games, the feature game with 2 and 3 players, the outcomes of every
// kind, and the War vectors of section 11.5.
#[test]
fn export_covers_games_outcomes_and_vectors() {
    let runs = runs();
    let runs = runs["runs"].as_array().expect("runs");
    let games: std::collections::BTreeSet<(&str, u64)> = runs
        .iter()
        .map(|r| {
            (
                r["game"].as_str().expect("game"),
                r["players"].as_u64().expect("players"),
            )
        })
        .collect();
    for want in [
        ("games/nim/nim.rsm", 2),
        ("games/war/war.rsm", 2),
        ("crates/rs-engine/tests/data/features.rsm", 2),
        ("crates/rs-engine/tests/data/features.rsm", 3),
    ] {
        assert!(games.contains(&want), "{want:?} missing");
    }
    let conditions: std::collections::BTreeSet<&str> = runs
        .iter()
        .filter_map(|r| r["outcome"]["condition"].as_str())
        .collect();
    for c in [
        "last_stone_taken",
        "out_of_cards",
        "turn_limit",
        "reached_goal",
        "long_game",
    ] {
        assert!(conditions.contains(c), "no run ends by `{c}`");
    }
    let war = |seed: u64| {
        runs.iter()
            .find(|r| {
                r["game"] == "games/war/war.rsm" && r["seed"] == seed && r["overrides"] == json!({})
            })
            .expect("war run")
    };
    assert_eq!(war(1)["turns"], 234);
    assert_eq!(
        war(1)["outcome"],
        json!({"condition": "out_of_cards", "key": 1, "ranks": [2, 1]})
    );
    for seed in [0, 42] {
        assert_eq!(war(seed)["turns"], 2000);
        assert_eq!(
            war(seed)["outcome"],
            json!({"condition": "turn_limit", "key": null, "ranks": [1, 1]})
        );
    }
}

/// The first interpreter that runs and is Python 3.8 or newer.
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|name| {
        Command::new(name)
            .args([
                "-I",
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)",
            ])
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

// US-106: the committed export is what tests/engine_runs.py produces now,
// so a change of tests/spec/, of the games or of the script reaches the
// comparison. Without Python the check is skipped, unless
// RULESMITH_REQUIRE_PYTHON=1.
#[test]
fn committed_runs_are_up_to_date() {
    let Some(python) = python() else {
        let required = std::env::var("RULESMITH_REQUIRE_PYTHON").is_ok_and(|v| v == "1");
        assert!(
            !required,
            "RULESMITH_REQUIRE_PYTHON=1 but no python3 >= 3.8 was found"
        );
        eprintln!("skipped: python3 >= 3.8 not found, the runs were not regenerated");
        return;
    };
    let root = common::repo_root();
    let script = root
        .join("crates")
        .join("rs-engine")
        .join("tests")
        .join("engine_runs.py");
    let out = Command::new(python)
        .arg("-I")
        .arg(&script)
        .current_dir(&root)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {python} {}: {e}", script.display()));
    assert!(
        out.status.success(),
        "{python} -I crates/rs-engine/tests/engine_runs.py failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let fresh: Value = serde_json::from_slice(&out.stdout).expect("the script prints JSON");
    assert!(
        fresh == runs(),
        "crates/rs-engine/tests/data/engine_runs.json is out of date; regenerate it with\n  \
         python3 -I crates/rs-engine/tests/engine_runs.py > crates/rs-engine/tests/data/engine_runs.json"
    );
}
