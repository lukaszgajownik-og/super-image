//! Reference implementation of Ticket to Ride (USA map, base game) for the
//! differential test of Rulesmith (US-202, US-203).
//!
//! Written by hand from `docs/games/ticket-to-ride.md` (the shared rules
//! description; its part 3, the ambiguity contract, is normative) and from
//! sections 11, 12 and 16 of `docs/dsl-spec.md`, without access to the
//! engine, the DSL crate or the DSL file of the game. It depends on no
//! Rulesmith crate (checked by `tests/independence.rs`).
//!
//! The API mirrors the engine's (spec section 12.4) so that both can be
//! driven with the same list of actions:
//!
//! - [`new_game`] builds the state after setup (contract section 3.5);
//! - [`Game::legal_actions`] lists legal actions in canonical order (3.7);
//! - [`Game::apply`] returns the next state or an error (3.6–3.9);
//! - [`Game::current_player`], [`Game::is_terminal`], [`Game::outcome`];
//! - [`Game::snapshot`] and [`Game::final_snapshot`] are the values the
//!   differential test compares (3.12);
//! - [`Action`] reads and writes the JSON of spec section 12.1;
//! - [`driver`] plays whole games with the drivers of contract 5.2.
//!
//! Not implemented: `observation(state, player)` (spec 12.2, contract
//! 3.10). Its zone and counter instances follow the names of the DSL file,
//! which the reference must not see, and the differential test compares
//! the snapshots of contract 3.12 instead. The values it would show are
//! available through the accessors of [`Game`].
//!
//! Deterministic (N-1): no hash maps, no floats, no clock; randomness only
//! from the explicit seed through the generator of spec section 11
//! ([`rng`]). No panics in production code (N-8).
//!
//! PRIVATE TEST DATA: the map and tickets are facts of a published game,
//! kept only as test data (PRD, decision 6). Never publish.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::unreachable
    )
)]

mod action;
mod data;
pub mod driver;
mod error;
mod game;
pub mod rng;
mod snapshot;
mod types;

pub use action::{Action, ActionKind};
pub use error::{Error, ErrorKind};
pub use game::{Game, Params, card_face, new_game};
pub use snapshot::{Condition, FinalPlayer, FinalSnapshot, Outcome, PlayerSnapshot, Snapshot};
pub use types::{City, Color, Route, Step, Ticket, route_points};

/// Lowest supported number of players.
pub const MIN_PLAYERS: u32 = 2;
/// Highest supported number of players.
pub const MAX_PLAYERS: u32 = 5;
/// Train cards of each of the eight colors.
pub const CARDS_PER_COLOR: u32 = 12;
/// Locomotive cards.
pub const LOCOMOTIVES: u32 = 14;
/// All train cards (8 × 12 + 14).
pub const TRAIN_CARDS: u32 = 110;
/// All tickets.
pub const TICKETS: u32 = 30;
/// Trains of each player at the start.
pub const TRAINS_PER_PLAYER: u32 = 45;
/// Cards on the face-up market when it is full.
pub const MARKET_SIZE: u32 = 5;
/// Bonus for the longest continuous trail.
pub const LONGEST_PATH_BONUS: i32 = 10;
