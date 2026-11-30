//! Game state, actions and the interpreter of rules written in the Rulesmith DSL.
//!
//! Core crate: no files, network or threads, builds for
//! `wasm32-unknown-unknown` (N-3), depends on no CLI, report, translator
//! or simulator crate (N-4) and never panics on any input (N-8).
//!
//! The lint attributes below are required in every core crate and checked
//! by `crates/rs-cli/tests/core_lints.rs`. The list of core crates and of the
//! external crates they may use is `[workspace.metadata.rulesmith]` in the
//! root `Cargo.toml`.
//!
//! # The state machine (US-106, E-1, E-7)
//!
//! The engine is a pure state machine over the rules of `docs/dsl-spec.md`
//! (section 10). It knows no game: every rule comes from the AST that
//! rs-dsl parses. A host compiles the rules once, creates games and drives
//! them with actions:
//!
//! ```
//! use std::collections::BTreeMap;
//!
//! let source = "dsl 0\n\ngame coin {\n  title: \"Coin\"\n}\n\nplayers {\n  count: 2\n}\n\n\
//!     components {\n  counter flips: int 0 to 3 = 0\n}\n\n\
//!     turn {\n  order: seats\n  step main { choose: flip }\n}\n\n\
//!     actions {\n  action flip {\n    effect {\n      flips += 1\n    }\n  }\n}\n\n\
//!     end {\n  condition done {\n    when: flips == 3\n    outcome: win(actor)\n  }\n}\n";
//! let program = rs_dsl::parse(source).unwrap();
//! let rules = rs_engine::Rules::compile(&program).unwrap();
//! let mut state = rs_engine::new_game(&rules, 2, 42, &BTreeMap::new()).unwrap();
//! while !rs_engine::is_terminal(&state) {
//!     let seat = state.current_player();
//!     let legal = rs_engine::legal_actions(&state, seat).unwrap();
//!     state = rs_engine::apply(&state, &legal[0]).unwrap();
//! }
//! let outcome = rs_engine::outcome(&state).unwrap();
//! assert_eq!(outcome.ranks, [1, 2]); // seat 1 made the third flip
//! ```
//!
//! - [`Rules::compile`] resolves the AST once ([`Rules`] is shared by every
//!   game of those rules).
//! - [`new_game`] (section 10.2), [`legal_actions`] (10.3), [`apply`]
//!   (10.4), [`observation`] (10.7), [`is_terminal`] and [`outcome`] (10.6),
//!   [`check_invariants`] (7.13). The `*_with` variants report what runs to
//!   an [`Observer`].
//! - Actions, observations and outcomes are the data of section 12
//!   ([`Action`], [`Observation`], [`Outcome`]); with serde they are its
//!   JSON. [`State::snapshot`] lists every part of the state (section 10.1).
//! - Errors are values ([`RuleError`]) with a stable code, the place in the
//!   DSL, the operation, the action and the state before it (section 10.9).
//! - Randomness comes only from the rules stream of the seed ([`rng`],
//!   section 11).
#![forbid(unsafe_code)]
// N-8: production code of a core crate must not panic. Tests may.
// D-4: integer arithmetic is checked, never wrapping (spec section 8.2).
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::unreachable,
        clippy::arithmetic_side_effects
    )
)]
// N-3: no files, network, threads, processes, clocks or host environment.
// The banned std paths are listed in this crate's clippy.toml. `forbid`, so
// a local `allow` cannot switch the ban off.
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::disallowed_macros
    )
)]

mod data;
mod engine;
mod error;
mod exec;
mod instance;
mod ir;
pub mod observer;
pub mod rng;
mod rules;
mod state;
mod turn;

pub use data::{
    Action, ArgValue, CounterView, Face, Observation, Outcome, ParamValue, StateSnapshot,
    ZoneSnapshot, ZoneView, ordered_map,
};
pub use engine::{
    apply, apply_with, check_invariants, is_terminal, legal_actions, legal_actions_with, new_game,
    new_game_with, observation, outcome,
};
pub use error::{ErrorCode, ErrorDetails, Operation, RuleError};
pub use exec::STEP_BUDGET;
pub use instance::{MAX_ACTION_COMBINATIONS, MAX_COMPONENTS, MAX_GRID_CELLS, MAX_INSTANCES};
pub use observer::{Event, EventLog, NoObserver, Observer, Phase};
pub use rules::Rules;
pub use state::State;
