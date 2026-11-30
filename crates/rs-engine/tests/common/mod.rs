//! Helpers shared by the integration tests of rs-engine (US-106).
//!
//! The tests read the corpus games from the repository at run time: the
//! scratch workspaces of the rs-cli tests copy only `crates/`, so an
//! `include_str!` of a file outside the crate would not compile there.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    dead_code,
    reason = "host-side test helpers: read games/ from the repository; \
              each test crate uses a different part of them"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use rs_engine::{Action, ParamValue, Rules, State};

/// The repository root (`crates/rs-engine` is two levels below it).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("rs-engine lives two levels below the repository root")
        .to_path_buf()
}

/// A file of the repository, by its path relative to the root.
pub fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Parses and compiles DSL source.
pub fn rules_from(source: &str) -> Rules {
    let program = rs_dsl::parse(source).unwrap_or_else(|d| panic!("parse error: {d:?}"));
    Rules::compile(&program).unwrap_or_else(|e| panic!("compile error: {e}"))
}

/// Parses and compiles a game file of the repository.
pub fn rules(relative: &str) -> Rules {
    rules_from(&read(relative))
}

pub fn nim() -> Rules {
    rules("games/nim/nim.rsm")
}

pub fn war() -> Rules {
    rules("games/war/war.rsm")
}

pub fn none() -> BTreeMap<String, ParamValue> {
    BTreeMap::new()
}

pub fn overrides(pairs: &[(&str, ParamValue)]) -> BTreeMap<String, ParamValue> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
}

/// A new game with default params.
pub fn start(rules: &Rules, players: u32, seed: u64) -> State {
    rs_engine::new_game(rules, players, seed, &none()).unwrap_or_else(|e| panic!("new_game: {e}"))
}

/// The legal actions of the current player.
pub fn legal(state: &State) -> Vec<Action> {
    rs_engine::legal_actions(state, state.current_player())
        .unwrap_or_else(|e| panic!("legal_actions: {e}"))
}

/// The canonical text of each legal action of the current player.
pub fn legal_text(state: &State) -> Vec<String> {
    legal(state).iter().map(ToString::to_string).collect()
}

/// Plays the legal action with index `pick(len)` until the game ends or
/// `limit` actions were applied; returns the last state.
pub fn play(mut state: State, mut pick: impl FnMut(usize) -> usize, limit: usize) -> State {
    for _ in 0..limit {
        if rs_engine::is_terminal(&state) {
            break;
        }
        let legal = legal(&state);
        assert!(!legal.is_empty(), "deadlock at turn {}", state.turns());
        let action = &legal[pick(legal.len())];
        state = rs_engine::apply(&state, action).unwrap_or_else(|e| panic!("apply {action}: {e}"));
    }
    state
}

/// The first action with this canonical text among the legal ones.
pub fn find(state: &State, text: &str) -> Action {
    legal(state)
        .into_iter()
        .find(|a| a.to_string() == text)
        .unwrap_or_else(|| panic!("`{text}` is not legal: {:?}", legal_text(state)))
}
