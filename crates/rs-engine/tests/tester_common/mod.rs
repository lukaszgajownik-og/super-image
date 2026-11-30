//! Helpers of the black-box tests of US-106 written by the tester. They use
//! only the public API of rs-dsl and rs-engine.

#![allow(dead_code, reason = "each test file uses a different subset")]

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rs_engine::{Action, ArgValue, ErrorCode, ParamValue, RuleError, Rules, State};

/// Reads a corpus game from `games/` at run time. `include_str!` would tie
/// the test crate to files outside `crates/rs-engine`, which the scratch
/// workspaces of the rs-cli structure tests do not copy.
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "host-side integration test: reads the corpus games from games/"
)]
fn corpus(cell: &'static OnceLock<String>, path: &str) -> &'static str {
    cell.get_or_init(|| {
        let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join(path);
        std::fs::read_to_string(&full)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", full.display()))
    })
}

/// `games/nim/nim.rsm`.
pub fn nim() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    corpus(&CELL, "games/nim/nim.rsm")
}

/// `games/war/war.rsm`.
pub fn war() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    corpus(&CELL, "games/war/war.rsm")
}

/// Parses and compiles rules, panicking with the diagnostic on failure.
pub fn rules(src: &str) -> Rules {
    let program = rs_dsl::parse(src).unwrap_or_else(|d| panic!("parse failed: {d:?}\n{src}"));
    Rules::compile(&program).unwrap_or_else(|e| panic!("compile failed: {e}\n{src}"))
}

/// A minimal game: header, `game`, the optional `params` block and
/// `players`, then `rest` (components and later sections).
pub fn src(params: &str, players: &str, rest: &str) -> String {
    let mut s = String::from("dsl 0\n\ngame tester_game {\n  title: \"T\"\n}\n\n");
    if !params.is_empty() {
        s.push_str("params {\n");
        s.push_str(params);
        s.push_str("\n}\n\n");
    }
    s.push_str("players {\n  count: ");
    s.push_str(players);
    s.push_str("\n}\n\n");
    s.push_str(rest);
    s.push('\n');
    s
}

pub fn no_overrides() -> BTreeMap<String, ParamValue> {
    BTreeMap::new()
}

pub fn start(src: &str, players: u32, seed: u64) -> State {
    rs_engine::new_game(&rules(src), players, seed, &no_overrides())
        .unwrap_or_else(|e| panic!("new_game failed: {e}"))
}

pub fn start_with(
    src: &str,
    players: u32,
    seed: u64,
    overrides: &[(&str, ParamValue)],
) -> Result<State, RuleError> {
    let map = overrides
        .iter()
        .map(|(k, v)| ((*k).to_owned(), *v))
        .collect::<BTreeMap<_, _>>();
    rs_engine::new_game(&rules(src), players, seed, &map)
}

pub fn new_game_err(src: &str, players: u32, seed: u64) -> RuleError {
    match rs_engine::new_game(&rules(src), players, seed, &no_overrides()) {
        Ok(_) => panic!("new_game succeeded, expected an error"),
        Err(e) => e,
    }
}

pub fn texts(actions: &[Action]) -> Vec<String> {
    actions.iter().map(ToString::to_string).collect()
}

/// The legal actions of the current player as text.
pub fn legal_texts(state: &State) -> Vec<String> {
    let seat = state.current_player();
    texts(&rs_engine::legal_actions(state, seat).unwrap_or_else(|e| panic!("legal: {e}")))
}

/// Applies the legal action of the current player whose text is `text`.
pub fn play(state: &State, text: &str) -> State {
    let seat = state.current_player();
    let legal = rs_engine::legal_actions(state, seat).unwrap_or_else(|e| panic!("legal: {e}"));
    let action = legal
        .iter()
        .find(|a| a.to_string() == text)
        .unwrap_or_else(|| panic!("`{text}` is not legal; legal: {:?}", texts(&legal)));
    rs_engine::apply(state, action).unwrap_or_else(|e| panic!("apply `{text}`: {e}"))
}

pub fn counter(state: &State, name: &str) -> i64 {
    state
        .counter(name, None)
        .unwrap_or_else(|| panic!("no counter `{name}`"))
}

pub fn counter_at(state: &State, name: &str, key: ArgValue) -> i64 {
    state
        .counter(name, Some(&key))
        .unwrap_or_else(|| panic!("no counter `{name}({key})`"))
}

pub fn ids(state: &State, zone: &str, key: Option<ArgValue>) -> Vec<u32> {
    state
        .zone_ids(zone, key.as_ref())
        .unwrap_or_else(|| panic!("no zone `{zone}`"))
}

pub fn code(err: &RuleError) -> &'static str {
    err.code.as_str()
}

pub fn expect_code<T>(result: Result<T, RuleError>, expected: ErrorCode) -> RuleError {
    match result {
        Ok(_) => panic!("expected {}, got Ok", expected.as_str()),
        Err(e) => {
            assert_eq!(e.code, expected, "expected {}, got {e}", expected.as_str());
            e
        }
    }
}

pub fn seat(n: i64) -> ArgValue {
    ArgValue::Int(n)
}

pub fn name(n: &str) -> ArgValue {
    ArgValue::Name(n.to_owned())
}

/// A game that mixes costs, triggers, shuffles, rolls, owner zones, a
/// `per player` trigger and `by_score`, for 2 to 4 players.
pub const SINK: &str = r#"dsl 0

game sink {
  title: "Sink"
}

params {
  param limit: int 1 to 50 = 12
}

players {
  count: 2 to 4
}

components {
  enum color { red, blue }
  card c(v: int 1 to 4, col: color) {
    copies: 2
    start: deck
  }
  counter score per player: int -1_000 to 1_000 = 0
  counter bonus per color: int 0 to 1_000 = 0
  counter reshuffles: int 0 to 1_000 = 0
}

zones {
  zone deck {
    visibility: hidden
    ordered: true
  }
  zone hand per player {
    visibility: owner
    ordered: true
  }
  zone discard {
    visibility: public
    ordered: true
  }
}

setup {
  shuffle deck
  deal 1 from deck to hand
}

turn {
  order: seats
  step draw_step { choose: draw, skip }
  step play_step { choose: play, roll_it, gift, pass }
}

actions {
  action draw(n: int 1 to 2) {
    cost {
      move n from deck to hand(actor)
    }
  }

  action skip {
    effect {
      score(actor) -= 1
    }
  }

  action play(k: int 1 to 3, col: color) {
    require { count(hand(actor)) >= k }
    cost {
      score(actor) -= 1
    }
    effect {
      move k from hand(actor) to discard
      if top(discard).col == col {
        score(actor) += top(discard).v
        bonus(col) += 1
      }
    }
  }

  action roll_it(m: int 1 to 3) {
    effect {
      let r = roll 1 to 6
      score(actor) += r - m * 2
    }
  }

  action gift(whom: player) {
    require {
      whom != actor
      count(hand(actor)) > 0
    }
    effect {
      move 1 from hand(actor) to hand(whom)
    }
  }

  action pass {
    effect {
      bonus(red) += 0
    }
  }
}

triggers {
  trigger restock {
    on: emptied(deck)
    when: count(discard) > 0
    effect {
      move all from discard to deck
      shuffle deck
      reshuffles += 1
    }
  }

  trigger empty_hand per player {
    on: emptied(hand(player))
    effect {
      score(player) += 1
    }
  }
}

end {
  condition over {
    when: turns >= limit
    outcome: by_score
  }
}

scoring {
  final {
    for p in players {
      score(p) += count(hand(p))
    }
  }
  rank_by: score
}
"#;
