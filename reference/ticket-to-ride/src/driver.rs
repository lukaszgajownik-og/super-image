//! Drivers that play whole games by picking an index in the list of legal
//! actions (contract 5.2). The same drivers can steer the engine in the
//! differential test (US-203): a driver sees only the list, never the
//! state.

use crate::action::Action;
use crate::error::{Error, ErrorKind};
use crate::game::{Game, Params, new_game};
use crate::rng::Rng;

/// Stream of the random driver (contract 5.2: stream 1 of the game seed).
pub const DRIVER_STREAM: u64 = 1;

/// How a driver picks an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Driver {
    /// `uniform(len)` on its own generator, one draw per decision.
    Random(Rng),
    /// Always index 0.
    First,
    /// Always the last index.
    Last,
}

impl Driver {
    /// The random driver of contract 5.2: stream 1 of `seed`.
    #[must_use]
    pub fn random(seed: u64) -> Self {
        Driver::Random(Rng::stream(seed, DRIVER_STREAM))
    }

    /// The "first" driver.
    #[must_use]
    pub fn first() -> Self {
        Driver::First
    }

    /// The "last" driver.
    #[must_use]
    pub fn last() -> Self {
        Driver::Last
    }

    /// Index of the chosen action in a list of `len` legal actions; `None`
    /// for an empty list. The random driver draws exactly once per call
    /// with a non-empty list.
    pub fn choose(&mut self, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }
        match self {
            Driver::Random(rng) => {
                let k = u64::try_from(len).ok()?;
                usize::try_from(rng.uniform(k)).ok()
            }
            Driver::First => Some(0),
            Driver::Last => Some(len - 1),
        }
    }
}

/// A finished game and the actions that led to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playthrough {
    /// The final state.
    pub game: Game,
    /// Every applied action, in order.
    pub actions: Vec<Action>,
}

/// Upper bound on the actions of one game: each turn has at most
/// `max(cards_per_draw, 2)` actions.
fn action_limit(params: Params) -> u64 {
    let per_turn = u64::from(params.cards_per_draw.max(2));
    (u64::from(params.max_turns) + 1).saturating_mul(per_turn)
}

/// Plays `game` to the end with `driver`, calling `observe` with each state
/// before its decision, the legal list and the chosen index.
///
/// # Errors
///
/// [`ErrorKind::ActionLimit`] if the game does not end within the bound
/// implied by `max_turns` (a bug), or an error of [`Game::apply`].
pub fn play_with<F>(
    mut game: Game,
    driver: &mut Driver,
    mut observe: F,
) -> Result<Playthrough, Error>
where
    F: FnMut(&Game, &[Action], usize),
{
    let limit = action_limit(game.params());
    let mut actions = Vec::new();
    let mut steps: u64 = 0;
    while !game.is_terminal() {
        if steps >= limit {
            return Err(Error::new(
                ErrorKind::ActionLimit,
                format!("game not over after {steps} actions"),
            ));
        }
        let legal = game.legal_actions();
        let Some(index) = driver.choose(legal.len()) else {
            return Err(Error::new(
                ErrorKind::IllegalAction,
                format!(
                    "no legal action in a non-terminal state (seat {}, step `{}`)",
                    game.current_player(),
                    game.step().name()
                ),
            ));
        };
        let Some(action) = legal.get(index).copied() else {
            return Err(Error::new(
                ErrorKind::IllegalAction,
                format!("driver index {index} outside the list of {}", legal.len()),
            ));
        };
        observe(&game, &legal, index);
        game.apply_in_place(&action)?;
        actions.push(action);
        steps += 1;
    }
    Ok(Playthrough { game, actions })
}

/// Plays `game` to the end with `driver`.
///
/// # Errors
///
/// As [`play_with`].
pub fn play(game: Game, driver: &mut Driver) -> Result<Playthrough, Error> {
    play_with(game, driver, |_, _, _| {})
}

/// Creates a game and plays it with the random driver of the same seed
/// (contract 5.2).
///
/// # Errors
///
/// As [`new_game`] and [`play_with`].
pub fn play_random(players: u32, seed: u64, params: Params) -> Result<Playthrough, Error> {
    let game = new_game(players, seed, params)?;
    play(game, &mut Driver::random(seed))
}

/// Replays a list of actions from setup; stops at the first error.
///
/// # Errors
///
/// As [`new_game`] and [`Game::apply`]; the message names the index of the
/// failing action.
pub fn replay(players: u32, seed: u64, params: Params, actions: &[Action]) -> Result<Game, Error> {
    let mut game = new_game(players, seed, params)?;
    for (i, action) in actions.iter().enumerate() {
        game.apply_in_place(action)
            .map_err(|e| Error::new(e.kind(), format!("action {i}: {}", e.message())))?;
    }
    Ok(game)
}
