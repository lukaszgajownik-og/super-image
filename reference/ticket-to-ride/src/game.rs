//! The game state and the rules of contract part 3.

use std::collections::VecDeque;

use crate::action::{Action, ActionKind, MAX_LOCOMOTIVES_PARAM};
use crate::data::{CITY_COUNT, ROUTE_COUNT, TICKET_COUNT};
use crate::error::{Error, ErrorKind};
use crate::rng::Rng;
use crate::snapshot::{Condition, FinalPlayer, FinalSnapshot, Outcome, PlayerSnapshot, Snapshot};
use crate::types::{City, Color, Route, Step, Ticket};
use crate::{LONGEST_PATH_BONUS, MARKET_SIZE, MAX_PLAYERS, MIN_PLAYERS, TRAINS_PER_PLAYER};

// ---------------------------------------------------------------------------
// Parameters.
// ---------------------------------------------------------------------------

/// Game parameters (contract 3.8, 3.11 and points 1 and 8 of the
/// orchestrator's decisions at the end of the contract).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Params {
    /// `max_turns`: `int 1 to 100_000`, default 1000. Counts every turn,
    /// opening turns included (U-7).
    pub max_turns: u32,
    /// `cards_per_draw`: number of train cards a player draws in a drawing
    /// turn, `int 1 to 5`, default 2 (point 8 of the orchestrator's
    /// decisions, the M4 variant "draw 3 cards instead of 2"). A face-up
    /// locomotive may only be the first card and then ends the turn; every
    /// later card follows the rules of the second card, in the step
    /// `second_draw`.
    pub cards_per_draw: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            max_turns: Params::MAX_TURNS_DEFAULT,
            cards_per_draw: Params::CARDS_PER_DRAW_DEFAULT,
        }
    }
}

impl Params {
    /// Default of `max_turns`.
    pub const MAX_TURNS_DEFAULT: u32 = 1_000;
    /// Lowest `max_turns`.
    pub const MAX_TURNS_MIN: u32 = 1;
    /// Highest `max_turns`.
    pub const MAX_TURNS_MAX: u32 = 100_000;
    /// Default of `cards_per_draw`.
    pub const CARDS_PER_DRAW_DEFAULT: u32 = 2;
    /// Lowest `cards_per_draw`.
    pub const CARDS_PER_DRAW_MIN: u32 = 1;
    /// Highest `cards_per_draw`.
    pub const CARDS_PER_DRAW_MAX: u32 = 5;
    /// Parameter names, in declaration order.
    pub const NAMES: [&'static str; 2] = ["max_turns", "cards_per_draw"];

    /// Checks every parameter against its range.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Param`] naming the first parameter out of range.
    pub fn validate(&self) -> Result<(), Error> {
        check_range(
            "max_turns",
            i64::from(self.max_turns),
            Self::MAX_TURNS_MIN,
            Self::MAX_TURNS_MAX,
        )?;
        check_range(
            "cards_per_draw",
            i64::from(self.cards_per_draw),
            Self::CARDS_PER_DRAW_MIN,
            Self::CARDS_PER_DRAW_MAX,
        )
    }

    /// Overrides one parameter by name (D-8).
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Param`] for an unknown name or a value out of range.
    pub fn set(&mut self, name: &str, value: i64) -> Result<(), Error> {
        let (min, max) = match name {
            "max_turns" => (Self::MAX_TURNS_MIN, Self::MAX_TURNS_MAX),
            "cards_per_draw" => (Self::CARDS_PER_DRAW_MIN, Self::CARDS_PER_DRAW_MAX),
            other => {
                return Err(Error::new(
                    ErrorKind::Param,
                    format!(
                        "unknown parameter `{other}`; parameters: {}",
                        Self::NAMES.join(", ")
                    ),
                ));
            }
        };
        check_range(name, value, min, max)?;
        let v = u32::try_from(value).unwrap_or(min);
        if name == "max_turns" {
            self.max_turns = v;
        } else {
            self.cards_per_draw = v;
        }
        Ok(())
    }
}

fn check_range(name: &str, value: i64, min: u32, max: u32) -> Result<(), Error> {
    if value < i64::from(min) || value > i64::from(max) {
        return Err(Error::new(
            ErrorKind::Param,
            format!("parameter `{name}` = {value} is outside {min} to {max}"),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Card sets.
// ---------------------------------------------------------------------------

/// Index of the locomotive face among the nine card faces.
const LOCO: usize = 8;
/// Number of train cards (ids 0..110, contract 3.2).
const CARD_IDS: u8 = 110;

/// Face index (0..9) of a train card id (contract 3.2).
fn face_of(id: u8) -> usize {
    if id >= 96 { LOCO } else { usize::from(id / 12) }
}

/// Bits of the ids of one face.
fn face_mask(face: usize) -> u128 {
    match face {
        0..=7 => ((1u128 << 12) - 1) << (12 * face),
        LOCO => ((1u128 << 14) - 1) << 96,
        _ => 0,
    }
}

/// Face of the train card with this id (contract 3.2), `None` outside
/// 0..110.
#[must_use]
pub fn card_face(id: u32) -> Option<Color> {
    let id = u8::try_from(id).ok().filter(|id| *id < CARD_IDS)?;
    Some(face_color(face_of(id)))
}

fn face_color(face: usize) -> Color {
    Color::ALL.get(face).copied().unwrap_or(Color::Gray)
}

/// An unordered zone of train cards: a set of ids (contract 3.3; unordered
/// zones keep ids ascending, so the set is the whole content).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct CardSet(u128);

impl CardSet {
    fn count(self) -> u32 {
        self.0.count_ones()
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn count_face(self, face: usize) -> u32 {
        (self.0 & face_mask(face)).count_ones()
    }

    /// The copy of this face with the lowest id (contract 3.4, "taken
    /// copy").
    fn lowest_of_face(self, face: usize) -> Option<u8> {
        let bits = self.0 & face_mask(face);
        if bits == 0 {
            None
        } else {
            u8::try_from(bits.trailing_zeros()).ok()
        }
    }

    fn insert(&mut self, id: u8) {
        if id < CARD_IDS {
            self.0 |= 1u128 << id;
        }
    }

    fn remove(&mut self, id: u8) {
        if id < CARD_IDS {
            self.0 &= !(1u128 << id);
        }
    }

    /// Ids in ascending order.
    fn ids(self) -> impl Iterator<Item = u8> {
        (0..CARD_IDS).filter(move |id| self.0 & (1u128 << id) != 0)
    }

    fn faces(self) -> Vec<Color> {
        self.ids().map(|id| face_color(face_of(id))).collect()
    }
}

/// An unordered zone of tickets: bit `i` is the ticket of index `i`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct TicketSet(u32);

impl TicketSet {
    fn count(self) -> u32 {
        self.0.count_ones()
    }

    fn insert(&mut self, t: u8) {
        if usize::from(t) < TICKET_COUNT {
            self.0 |= 1u32 << t;
        }
    }

    /// Ticket indices in ascending order.
    fn ids(self) -> impl Iterator<Item = u8> {
        (0..30u8).filter(move |t| self.0 & (1u32 << t) != 0)
    }

    fn tickets(self) -> Vec<Ticket> {
        self.ids()
            .filter_map(|t| Ticket::from_index(usize::from(t)))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// State.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PlayerState {
    hand: CardSet,
    pending: TicketSet,
    tickets: TicketSet,
    score: i32,
    trains_left: u32,
    tickets_completed: u32,
    longest_path: u32,
    longest_bonus: bool,
    /// Score before final scoring (route points only), kept for reports.
    route_score: i32,
}

impl PlayerState {
    fn new() -> Self {
        Self {
            hand: CardSet::default(),
            pending: TicketSet::default(),
            tickets: TicketSet::default(),
            score: 0,
            trains_left: TRAINS_PER_PLAYER,
            tickets_completed: 0,
            longest_path: 0,
            longest_bonus: false,
            route_score: 0,
        }
    }
}

/// A state of Ticket to Ride. Cheap to clone; every method is a pure
/// function of the state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Game {
    players_count: u32,
    seed: u64,
    params: Params,
    rng: Rng,
    /// Ordered, position 0 (front) is the top.
    train_deck: VecDeque<u8>,
    market: CardSet,
    discard: CardSet,
    /// Ordered, position 0 (front) is the top. Ticket indices 0..30.
    ticket_deck: VecDeque<u8>,
    players: Vec<PlayerState>,
    /// 0 = free, otherwise the owner seat.
    claimed_by: [u8; ROUTE_COUNT],
    end_turn: u32,
    passes: u32,
    turns: u32,
    current: u32,
    step: Step,
    /// Train cards drawn in the current turn (for `cards_per_draw`).
    draws_this_turn: u32,
    outcome: Option<Outcome>,
    actions: u32,
    discard_shuffles: u32,
    market_resets: u32,
}

/// Creates a game after setup (contract 3.5).
///
/// # Errors
///
/// [`ErrorKind::PlayerCount`] when `players` is outside 2..=5,
/// [`ErrorKind::Param`] when a parameter is out of range.
pub fn new_game(players: u32, seed: u64, params: Params) -> Result<Game, Error> {
    Game::new(players, seed, params)
}

impl Game {
    /// Creates a game after setup (contract 3.5); see [`new_game`].
    ///
    /// # Errors
    ///
    /// As [`new_game`].
    pub fn new(players: u32, seed: u64, params: Params) -> Result<Game, Error> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(Error::new(
                ErrorKind::PlayerCount,
                format!("player count {players} is outside {MIN_PLAYERS} to {MAX_PLAYERS}"),
            ));
        }
        params.validate()?;
        // 1. Zones and counters at their start values.
        let mut game = Game {
            players_count: players,
            seed,
            params,
            rng: Rng::rules(seed),
            train_deck: (0..CARD_IDS).collect(),
            market: CardSet::default(),
            discard: CardSet::default(),
            ticket_deck: (0..30u8).collect(),
            players: (0..players).map(|_| PlayerState::new()).collect(),
            claimed_by: [0; ROUTE_COUNT],
            end_turn: 0,
            passes: 0,
            turns: 0,
            current: 1,
            step: Step::ChooseTickets,
            draws_this_turn: 0,
            outcome: None,
            actions: 0,
            discard_shuffles: 0,
            market_resets: 0,
        };
        // 2–3. Shuffle the train deck, then the ticket deck.
        game.rng.shuffle(&mut game.train_deck);
        game.rng.shuffle(&mut game.ticket_deck);
        // 4. Four rounds of one card per seat.
        for _ in 0..4 {
            for seat in 0..game.players.len() {
                if let Some(id) = game.draw_one()
                    && let Some(p) = game.players.get_mut(seat)
                {
                    p.hand.insert(id);
                }
            }
        }
        // 5. The market.
        game.refill_market();
        // 6. Three rounds of one ticket per seat.
        for _ in 0..3 {
            for seat in 0..game.players.len() {
                if let Some(t) = game.ticket_deck.pop_front()
                    && let Some(p) = game.players.get_mut(seat)
                {
                    p.pending.insert(t);
                }
            }
        }
        // 7. Seat 1, step `choose_tickets`, no outcome. End conditions are
        // not checked after setup.
        Ok(game)
    }

    // -----------------------------------------------------------------------
    // Read access.
    // -----------------------------------------------------------------------

    /// Number of players.
    #[must_use]
    pub fn player_count(&self) -> u32 {
        self.players_count
    }

    /// The master seed.
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The parameters.
    #[must_use]
    pub fn params(&self) -> Params {
        self.params
    }

    /// The seat to act (1-based). After the end of the game, the seat that
    /// would have been next.
    #[must_use]
    pub fn current_player(&self) -> u32 {
        self.current
    }

    /// The current decision step.
    #[must_use]
    pub fn step(&self) -> Step {
        self.step
    }

    /// Completed turns, opening turns included.
    #[must_use]
    pub fn turns(&self) -> u32 {
        self.turns
    }

    /// `end_turn` (0 = the last round has not started).
    #[must_use]
    pub fn end_turn(&self) -> u32 {
        self.end_turn
    }

    /// Consecutive `pass` actions.
    #[must_use]
    pub fn passes(&self) -> u32 {
        self.passes
    }

    /// Whether the game is over.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        self.outcome.is_some()
    }

    /// The outcome of a finished game (spec 12.3).
    #[must_use]
    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// Number of actions applied since setup.
    #[must_use]
    pub fn actions_applied(&self) -> u32 {
        self.actions
    }

    /// How many times the discard pile was shuffled into a new deck.
    #[must_use]
    pub fn discard_shuffles(&self) -> u32 {
        self.discard_shuffles
    }

    /// How many times the market was replaced because of three
    /// locomotives, setup included.
    #[must_use]
    pub fn market_resets(&self) -> u32 {
        self.market_resets
    }

    fn player(&self, seat: u32) -> Option<&PlayerState> {
        let i = usize::try_from(seat.checked_sub(1)?).ok()?;
        self.players.get(i)
    }

    /// `score` of a seat: route points during the game, final score after.
    #[must_use]
    pub fn score(&self, seat: u32) -> Option<i32> {
        self.player(seat).map(|p| p.score)
    }

    /// Route points of a seat (the score before final scoring).
    #[must_use]
    pub fn route_score(&self, seat: u32) -> Option<i32> {
        self.player(seat).map(|p| p.route_score)
    }

    /// `trains_left` of a seat.
    #[must_use]
    pub fn trains_left(&self, seat: u32) -> Option<u32> {
        self.player(seat).map(|p| p.trains_left)
    }

    /// Faces of the cards in `hand(seat)`, ascending id order.
    #[must_use]
    pub fn hand(&self, seat: u32) -> Option<Vec<Color>> {
        self.player(seat).map(|p| p.hand.faces())
    }

    /// Ids of the cards in `hand(seat)`, ascending.
    #[must_use]
    pub fn hand_ids(&self, seat: u32) -> Option<Vec<u32>> {
        self.player(seat)
            .map(|p| p.hand.ids().map(u32::from).collect())
    }

    /// Tickets in `pending(seat)`, ascending.
    #[must_use]
    pub fn pending(&self, seat: u32) -> Option<Vec<Ticket>> {
        self.player(seat).map(|p| p.pending.tickets())
    }

    /// Tickets in `tickets(seat)` (kept), ascending.
    #[must_use]
    pub fn tickets(&self, seat: u32) -> Option<Vec<Ticket>> {
        self.player(seat).map(|p| p.tickets.tickets())
    }

    /// `tickets_completed` (set by final scoring).
    #[must_use]
    pub fn tickets_completed(&self, seat: u32) -> Option<u32> {
        self.player(seat).map(|p| p.tickets_completed)
    }

    /// `longest_path` (set by final scoring).
    #[must_use]
    pub fn longest_path(&self, seat: u32) -> Option<u32> {
        self.player(seat).map(|p| p.longest_path)
    }

    /// `longest_bonus` (set by final scoring).
    #[must_use]
    pub fn longest_bonus(&self, seat: u32) -> Option<bool> {
        self.player(seat).map(|p| p.longest_bonus)
    }

    /// Owner of a route, `None` when free.
    #[must_use]
    pub fn claimed_by(&self, route: Route) -> Option<u32> {
        match self.claimed_by.get(route.index()) {
            Some(0) | None => None,
            Some(seat) => Some(u32::from(*seat)),
        }
    }

    /// Routes owned by a seat, in canonical order.
    #[must_use]
    pub fn routes_of(&self, seat: u32) -> Vec<Route> {
        Route::all()
            .filter(|r| self.claimed_by(*r) == Some(seat))
            .collect()
    }

    /// Faces on the market, ascending id order.
    #[must_use]
    pub fn market(&self) -> Vec<Color> {
        self.market.faces()
    }

    /// Ids on the market, ascending.
    #[must_use]
    pub fn market_ids(&self) -> Vec<u32> {
        self.market.ids().map(u32::from).collect()
    }

    /// Faces in the discard pile, ascending id order.
    #[must_use]
    pub fn discard(&self) -> Vec<Color> {
        self.discard.faces()
    }

    /// Faces in the train deck, top first.
    #[must_use]
    pub fn train_deck(&self) -> Vec<Color> {
        self.train_deck
            .iter()
            .map(|id| face_color(face_of(*id)))
            .collect()
    }

    /// Ids in the train deck, top first.
    #[must_use]
    pub fn train_deck_ids(&self) -> Vec<u32> {
        self.train_deck.iter().map(|id| u32::from(*id)).collect()
    }

    /// Tickets in the ticket deck, top first.
    #[must_use]
    pub fn ticket_deck(&self) -> Vec<Ticket> {
        self.ticket_deck
            .iter()
            .filter_map(|t| Ticket::from_index(usize::from(*t)))
            .collect()
    }

    /// Train cards in all zones together (always 110).
    #[must_use]
    pub fn train_card_total(&self) -> u32 {
        let in_deck = u32::try_from(self.train_deck.len()).unwrap_or(u32::MAX);
        let in_hands = self
            .players
            .iter()
            .fold(0u32, |acc, p| acc.saturating_add(p.hand.count()));
        in_deck
            .saturating_add(self.market.count())
            .saturating_add(self.discard.count())
            .saturating_add(in_hands)
    }

    /// Tickets in all zones together (always 30).
    #[must_use]
    pub fn ticket_total(&self) -> u32 {
        let in_deck = u32::try_from(self.ticket_deck.len()).unwrap_or(u32::MAX);
        self.players.iter().fold(in_deck, |acc, p| {
            acc.saturating_add(p.pending.count())
                .saturating_add(p.tickets.count())
        })
    }

    /// The values compared after each action (contract 3.12, point 1).
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            current_player: self.current,
            step: self.step,
            turns: self.turns,
            players: self
                .players
                .iter()
                .map(|p| PlayerSnapshot {
                    score: p.score,
                    trains_left: p.trains_left,
                    hand: p.hand.count(),
                    tickets: p.tickets.count(),
                })
                .collect(),
            claimed: Route::all()
                .filter_map(|r| self.claimed_by(r).map(|p| (r, p)))
                .collect(),
            train_deck: u32::try_from(self.train_deck.len()).unwrap_or(u32::MAX),
            discard: self.discard.count(),
            market: self.market.count(),
            market_faces: self.market.faces(),
        }
    }

    /// The values compared at the end (contract 3.12, point 3); `None`
    /// while the game goes on.
    #[must_use]
    pub fn final_snapshot(&self) -> Option<FinalSnapshot> {
        let outcome = self.outcome.clone()?;
        Some(FinalSnapshot {
            outcome,
            players: self
                .players
                .iter()
                .map(|p| FinalPlayer {
                    score: p.score,
                    tickets_completed: p.tickets_completed,
                    longest_path: p.longest_path,
                    longest_bonus: u32::from(p.longest_bonus),
                })
                .collect(),
            turns: self.turns,
            actions: self.actions,
        })
    }

    // -----------------------------------------------------------------------
    // Helper procedures (contract 3.4).
    // -----------------------------------------------------------------------

    /// `draw_one`: the card taken from the deck, after a lazy reshuffle of
    /// the discard pile (U-2). The caller puts it into its destination.
    fn draw_one(&mut self) -> Option<u8> {
        if self.train_deck.is_empty() && !self.discard.is_empty() {
            self.train_deck = self.discard.ids().collect();
            self.discard = CardSet::default();
            self.rng.shuffle(&mut self.train_deck);
            self.discard_shuffles = self.discard_shuffles.saturating_add(1);
        }
        self.train_deck.pop_front()
    }

    fn deck_or_discard_nonempty(&self) -> bool {
        !self.train_deck.is_empty() || !self.discard.is_empty()
    }

    /// `fill_market`.
    fn fill_market(&mut self) {
        while self.market.count() < MARKET_SIZE && self.deck_or_discard_nonempty() {
            match self.draw_one() {
                Some(id) => self.market.insert(id),
                None => break,
            }
        }
    }

    /// `refill_market`: fill, then at most 3 replacements while the market
    /// holds 3 locomotives or more (U-3).
    fn refill_market(&mut self) {
        self.fill_market();
        let mut resets = 0;
        while self.market.count_face(LOCO) >= 3 && resets < 3 {
            self.discard.0 |= self.market.0;
            self.market = CardSet::default();
            resets += 1;
            self.market_resets = self.market_resets.saturating_add(1);
            self.fill_market();
        }
    }

    /// `can_draw_second`.
    fn can_draw_second(&self) -> bool {
        self.deck_or_discard_nonempty() || self.market.count() > self.market.count_face(LOCO)
    }

    fn seat_index(&self, seat: u32) -> Option<usize> {
        let i = usize::try_from(seat.checked_sub(1)?).ok()?;
        (i < self.players.len()).then_some(i)
    }

    /// Whether the current turn is an opening turn (`turns < n`).
    fn opening(&self) -> bool {
        self.turns < self.players_count
    }

    // -----------------------------------------------------------------------
    // Legality (contract 3.7). Every predicate is for the current player.
    // -----------------------------------------------------------------------

    fn draw_face_up_legal(&self, face: Color) -> bool {
        let on_market = face.is_card_face() && self.market.count_face(face.index()) > 0;
        match self.step {
            Step::Main => on_market,
            Step::SecondDraw => face != Color::Locomotive && on_market,
            Step::ChooseTickets => false,
        }
    }

    fn draw_from_deck_legal(&self) -> bool {
        matches!(self.step, Step::Main | Step::SecondDraw) && self.deck_or_discard_nonempty()
    }

    /// Conditions 1–3 of `claim_route`, which do not depend on the payment.
    fn route_open_for(&self, seat: u32, route: Route) -> bool {
        if self.claimed_by(route).is_some() {
            return false;
        }
        if let Some(twin) = route.twin() {
            let twin_owner = self.claimed_by(twin);
            let ok = if self.players_count <= 3 {
                twin_owner.is_none()
            } else {
                twin_owner != Some(seat)
            };
            if !ok {
                return false;
            }
        }
        self.player(seat)
            .is_some_and(|p| p.trains_left >= route.length())
    }

    /// Conditions 4–6 of `claim_route`.
    fn payment_ok(&self, seat: u32, route: Route, face: Color, k: u32) -> bool {
        let Some(p) = self.player(seat) else {
            return false;
        };
        let length = route.length();
        if k > length {
            return false;
        }
        let face_ok = match face {
            Color::Locomotive => k == length,
            Color::Gray => false,
            _ => {
                k < length
                    && (route.color() == Color::Gray || route.color() == face)
                    && p.hand.count_face(face.index()) >= length - k
            }
        };
        face_ok && p.hand.count_face(LOCO) >= k
    }

    fn claim_route_legal(&self, seat: u32, route: Route, face: Color, k: u32) -> bool {
        self.step == Step::Main
            && k <= MAX_LOCOMOTIVES_PARAM
            && self.route_open_for(seat, route)
            && self.payment_ok(seat, route, face, k)
    }

    fn any_claim_legal(&self, seat: u32) -> bool {
        Route::all().any(|r| {
            self.route_open_for(seat, r)
                && Color::ALL.into_iter().any(|face| {
                    (0..=MAX_LOCOMOTIVES_PARAM).any(|k| self.payment_ok(seat, r, face, k))
                })
        })
    }

    fn draw_tickets_legal(&self) -> bool {
        self.step == Step::Main && !self.ticket_deck.is_empty()
    }

    fn keep_tickets_legal(&self, seat: u32, keep: [bool; 3]) -> bool {
        if self.step != Step::ChooseTickets {
            return false;
        }
        let Some(p) = self.player(seat) else {
            return false;
        };
        let m = p.pending.count();
        let min_keep = if self.opening() { 2 } else { 1 };
        let mut kept = 0;
        for (pos, k) in (1u32..).zip(keep) {
            if k {
                if pos > m {
                    return false;
                }
                kept += 1;
            }
        }
        kept >= min_keep
    }

    fn pass_legal(&self, seat: u32) -> bool {
        self.step == Step::Main
            && self.market.is_empty()
            && !self.deck_or_discard_nonempty()
            && self.ticket_deck.is_empty()
            && !self.any_claim_legal(seat)
    }

    fn kind_legal(&self, seat: u32, kind: &ActionKind) -> bool {
        match *kind {
            ActionKind::DrawFaceUp { face } => self.draw_face_up_legal(face),
            ActionKind::DrawFromDeck => self.draw_from_deck_legal(),
            ActionKind::ClaimRoute {
                route,
                face,
                locomotives,
            } => self.claim_route_legal(seat, route, face, locomotives),
            ActionKind::DrawTickets => self.draw_tickets_legal(),
            ActionKind::KeepTickets {
                keep_1,
                keep_2,
                keep_3,
            } => self.keep_tickets_legal(seat, [keep_1, keep_2, keep_3]),
            ActionKind::Pass => self.pass_legal(seat),
        }
    }

    /// Whether `action` is legal in this state.
    #[must_use]
    pub fn is_legal(&self, action: &Action) -> bool {
        !self.is_terminal()
            && action.player == self.current
            && self.kind_legal(action.player, &action.kind)
    }

    /// Legal actions of the current player in canonical order (contract
    /// 3.7); empty when the game is over.
    #[must_use]
    pub fn legal_actions(&self) -> Vec<Action> {
        if self.is_terminal() {
            return Vec::new();
        }
        let seat = self.current;
        let mut out = Vec::new();
        match self.step {
            Step::ChooseTickets => {
                for keep_1 in [false, true] {
                    for keep_2 in [false, true] {
                        for keep_3 in [false, true] {
                            if self.keep_tickets_legal(seat, [keep_1, keep_2, keep_3]) {
                                out.push(ActionKind::KeepTickets {
                                    keep_1,
                                    keep_2,
                                    keep_3,
                                });
                            }
                        }
                    }
                }
            }
            Step::Main | Step::SecondDraw => {
                for face in Color::ALL {
                    if self.draw_face_up_legal(face) {
                        out.push(ActionKind::DrawFaceUp { face });
                    }
                }
                if self.draw_from_deck_legal() {
                    out.push(ActionKind::DrawFromDeck);
                }
                if self.step == Step::Main {
                    for route in Route::all() {
                        if !self.route_open_for(seat, route) {
                            continue;
                        }
                        for face in Color::ALL {
                            for locomotives in 0..=MAX_LOCOMOTIVES_PARAM {
                                if self.payment_ok(seat, route, face, locomotives) {
                                    out.push(ActionKind::ClaimRoute {
                                        route,
                                        face,
                                        locomotives,
                                    });
                                }
                            }
                        }
                    }
                    if self.draw_tickets_legal() {
                        out.push(ActionKind::DrawTickets);
                    }
                    // U-5: `pass` exactly when nothing else is legal.
                    if out.is_empty() {
                        out.push(ActionKind::Pass);
                    }
                }
            }
        }
        out.into_iter()
            .map(|kind| Action::new(seat, kind))
            .collect()
    }

    /// Legal actions of `player`: the list of [`Game::legal_actions`] for
    /// the current player, empty for any other seat.
    #[must_use]
    pub fn legal_actions_for(&self, player: u32) -> Vec<Action> {
        if player == self.current {
            self.legal_actions()
        } else {
            Vec::new()
        }
    }

    // -----------------------------------------------------------------------
    // Applying actions.
    // -----------------------------------------------------------------------

    /// The state after `action` (contract 3.6–3.9). `self` is unchanged.
    ///
    /// # Errors
    ///
    /// In the order of spec 10.4: [`ErrorKind::GameOver`] (`E3008`) after
    /// the end; [`ErrorKind::MalformedAction`] (`E3012`) for an argument
    /// outside the domain of its type (spec 12.1); then
    /// [`ErrorKind::NotCurrentPlayer`] (`E3007`) for a seat outside `1..=n`
    /// or not the current one, and [`ErrorKind::IllegalAction`] (`E3007`)
    /// for a candidate that is not legal here. Only this candidate is
    /// checked; the list of legal actions is not built.
    pub fn apply(&self, action: &Action) -> Result<Game, Error> {
        let mut next = self.clone();
        next.apply_in_place(action)?;
        Ok(next)
    }

    /// Applies `action` to this state. On error the state is unchanged.
    ///
    /// # Errors
    ///
    /// As [`Game::apply`].
    pub fn apply_in_place(&mut self, action: &Action) -> Result<(), Error> {
        if self.is_terminal() {
            return Err(Error::new(
                ErrorKind::GameOver,
                format!("the game is over; cannot apply {}", action.log_line()),
            ));
        }
        if let ActionKind::ClaimRoute { locomotives, .. } = action.kind
            && locomotives > MAX_LOCOMOTIVES_PARAM
        {
            return Err(Error::new(
                ErrorKind::MalformedAction,
                format!(
                    "argument `locomotives` = {locomotives} of `claim_route` is outside int 0 to {MAX_LOCOMOTIVES_PARAM}: {}",
                    action.log_line()
                ),
            ));
        }
        if self.seat_index(action.player).is_none() {
            return Err(Error::new(
                ErrorKind::NotCurrentPlayer,
                format!(
                    "no seat {} in a game of {} players: {}",
                    action.player,
                    self.players_count,
                    action.log_line()
                ),
            ));
        }
        if action.player != self.current {
            return Err(Error::new(
                ErrorKind::NotCurrentPlayer,
                format!(
                    "seat {} is to act, not seat {}: {}",
                    self.current,
                    action.player,
                    action.log_line()
                ),
            ));
        }
        if !self.kind_legal(action.player, &action.kind) {
            return Err(Error::new(
                ErrorKind::IllegalAction,
                format!(
                    "{} is not legal in step `{}` after {} turns",
                    action.log_line(),
                    self.step.name(),
                    self.turns
                ),
            ));
        }
        let Some(idx) = self.seat_index(action.player) else {
            return Err(Error::new(
                ErrorKind::NotCurrentPlayer,
                format!("no seat {}", action.player),
            ));
        };
        self.actions = self.actions.saturating_add(1);
        let ends_turn = self.execute(idx, &action.kind);
        if ends_turn {
            self.end_of_turn(idx);
        }
        self.check_end();
        Ok(())
    }

    /// Runs the effect of a legal action; returns whether the turn ends.
    fn execute(&mut self, idx: usize, kind: &ActionKind) -> bool {
        match *kind {
            ActionKind::DrawFaceUp { face } => {
                if let Some(id) = self.market.lowest_of_face(face.index()) {
                    self.market.remove(id);
                    if let Some(p) = self.players.get_mut(idx) {
                        p.hand.insert(id);
                    }
                }
                self.refill_market();
                self.passes = 0;
                if self.step == Step::Main && face == Color::Locomotive {
                    true
                } else {
                    self.after_card_draw()
                }
            }
            ActionKind::DrawFromDeck => {
                if let Some(id) = self.draw_one()
                    && let Some(p) = self.players.get_mut(idx)
                {
                    p.hand.insert(id);
                }
                self.passes = 0;
                self.after_card_draw()
            }
            ActionKind::ClaimRoute {
                route,
                face,
                locomotives,
            } => {
                let length = route.length();
                if let Some(p) = self.players.get_mut(idx) {
                    let mut paid = CardSet::default();
                    if face.is_plain_color() {
                        for _ in 0..length.saturating_sub(locomotives) {
                            if let Some(id) = p.hand.lowest_of_face(face.index()) {
                                p.hand.remove(id);
                                paid.insert(id);
                            }
                        }
                    }
                    for _ in 0..locomotives {
                        if let Some(id) = p.hand.lowest_of_face(LOCO) {
                            p.hand.remove(id);
                            paid.insert(id);
                        }
                    }
                    self.discard.0 |= paid.0;
                    p.trains_left = p.trains_left.saturating_sub(length);
                    p.score = p.score.saturating_add(route.points());
                    p.route_score = p.score;
                }
                if let Some(owner) = self.claimed_by.get_mut(route.index()) {
                    *owner = u8::try_from(idx + 1).unwrap_or(u8::MAX);
                }
                self.refill_market();
                self.passes = 0;
                true
            }
            ActionKind::DrawTickets => {
                for _ in 0..3 {
                    if let Some(t) = self.ticket_deck.pop_front()
                        && let Some(p) = self.players.get_mut(idx)
                    {
                        p.pending.insert(t);
                    }
                }
                self.passes = 0;
                self.step = Step::ChooseTickets;
                false
            }
            ActionKind::KeepTickets {
                keep_1,
                keep_2,
                keep_3,
            } => {
                if let Some(p) = self.players.get_mut(idx) {
                    let pending: Vec<u8> = p.pending.ids().collect();
                    p.pending = TicketSet::default();
                    let mut returned = Vec::new();
                    for (t, keep) in pending.into_iter().zip([keep_1, keep_2, keep_3]) {
                        if keep {
                            p.tickets.insert(t);
                        } else {
                            returned.push(t);
                        }
                    }
                    // Ascending ids, one by one to the bottom.
                    for t in returned {
                        self.ticket_deck.push_back(t);
                    }
                }
                self.passes = 0;
                true
            }
            ActionKind::Pass => {
                self.passes = self.passes.saturating_add(1);
                true
            }
        }
    }

    /// After a card draw that may allow another one: `second_draw` while
    /// the turn has cards left to draw and `can_draw_second()`; otherwise
    /// the turn ends.
    fn after_card_draw(&mut self) -> bool {
        self.draws_this_turn = self.draws_this_turn.saturating_add(1);
        if self.draws_this_turn < self.params.cards_per_draw && self.can_draw_second() {
            self.step = Step::SecondDraw;
            false
        } else {
            true
        }
    }

    /// End of the turn of the seat at `idx` (contract 3.6).
    fn end_of_turn(&mut self, idx: usize) {
        self.turns = self.turns.saturating_add(1);
        let trains = self.players.get(idx).map_or(u32::MAX, |p| p.trains_left);
        if self.end_turn == 0 && trains <= 2 {
            self.end_turn = self.turns.saturating_add(self.players_count);
        }
        self.current = self.current % self.players_count + 1;
        self.step = if self.opening() {
            Step::ChooseTickets
        } else {
            Step::Main
        };
        self.draws_this_turn = 0;
    }

    /// End conditions in declaration order (contract 3.8).
    fn check_end(&mut self) {
        let condition = if self.end_turn > 0 && self.turns >= self.end_turn {
            Condition::FinalRound
        } else if self.passes >= self.players_count {
            Condition::Stalemate
        } else if self.turns >= self.params.max_turns {
            Condition::TurnLimit
        } else {
            return;
        };
        self.final_scoring(condition);
    }

    /// Final scoring and ranking (contract 3.9).
    fn final_scoring(&mut self, condition: Condition) {
        let graphs: Vec<PlayerGraph> = (1..=self.players_count)
            .map(|seat| PlayerGraph::new(&self.claimed_by, seat))
            .collect();
        // 1. Tickets, seat order, ticket order.
        for (p, g) in self.players.iter_mut().zip(&graphs) {
            for t in p.tickets.tickets() {
                let (a, b) = t.cities();
                if g.connected(a, b) {
                    p.score = p.score.saturating_add(t.points());
                    p.tickets_completed += 1;
                } else {
                    p.score = p.score.saturating_sub(t.points());
                }
            }
        }
        // 2. Longest trail.
        for (p, g) in self.players.iter_mut().zip(&graphs) {
            p.longest_path = g.longest_trail();
        }
        // 3. Bonus to every player with the best positive trail.
        let best = self
            .players
            .iter()
            .map(|p| p.longest_path)
            .max()
            .unwrap_or(0);
        if best > 0 {
            for p in &mut self.players {
                if p.longest_path == best {
                    p.score = p.score.saturating_add(LONGEST_PATH_BONUS);
                    p.longest_bonus = true;
                }
            }
        }
        // 4. Competition ranking by (score, tickets_completed, bonus).
        let keys: Vec<(i32, u32, bool)> = self
            .players
            .iter()
            .map(|p| (p.score, p.tickets_completed, p.longest_bonus))
            .collect();
        let ranks = keys
            .iter()
            .map(|k| {
                let better = keys.iter().filter(|o| *o > k).count();
                u32::try_from(better).unwrap_or(u32::MAX).saturating_add(1)
            })
            .collect();
        self.outcome = Some(Outcome { condition, ranks });
    }
}

// ---------------------------------------------------------------------------
// The graph of one player (contract 3.9).
// ---------------------------------------------------------------------------

struct PlayerGraph {
    /// Edges as (city a, city b, length).
    edges: Vec<(usize, usize, u32)>,
    /// For each city, the edges at it.
    adjacent: Vec<Vec<usize>>,
}

impl PlayerGraph {
    fn new(claimed_by: &[u8; ROUTE_COUNT], seat: u32) -> Self {
        let mut edges = Vec::new();
        let mut adjacent = vec![Vec::new(); CITY_COUNT];
        for route in Route::all() {
            if claimed_by
                .get(route.index())
                .is_some_and(|o| u32::from(*o) == seat)
            {
                let (a, b) = route.cities();
                let e = edges.len();
                edges.push((a.index(), b.index(), route.length()));
                if let Some(list) = adjacent.get_mut(a.index()) {
                    list.push(e);
                }
                if let Some(list) = adjacent.get_mut(b.index()) {
                    list.push(e);
                }
            }
        }
        Self { edges, adjacent }
    }

    /// `connected(p, a, b)`: a path from `a` to `b`. For `a == b` true.
    fn connected(&self, a: City, b: City) -> bool {
        let mut seen = [false; CITY_COUNT];
        let mut stack = vec![a.index()];
        if let Some(s) = seen.get_mut(a.index()) {
            *s = true;
        }
        while let Some(v) = stack.pop() {
            if v == b.index() {
                return true;
            }
            for &e in self.adjacent.get(v).map_or(&[][..], Vec::as_slice) {
                let Some(&(x, y, _)) = self.edges.get(e) else {
                    continue;
                };
                let w = if x == v { y } else { x };
                if let Some(s) = seen.get_mut(w)
                    && !*s
                {
                    *s = true;
                    stack.push(w);
                }
            }
        }
        false
    }

    /// `longest_trail(p)`: the largest weight of a trail (edges pairwise
    /// distinct, cities may repeat). Depth-first search from every city
    /// with an edge, marking used edges (the reference algorithm of 3.9).
    fn longest_trail(&self) -> u32 {
        let mut best = 0;
        for v in 0..CITY_COUNT {
            if self.adjacent.get(v).is_some_and(|l| !l.is_empty()) {
                let mut used = vec![false; self.edges.len()];
                best = best.max(self.trail_from(v, &mut used));
            }
        }
        best
    }

    fn trail_from(&self, v: usize, used: &mut [bool]) -> u32 {
        let mut best = 0;
        for &e in self.adjacent.get(v).map_or(&[][..], Vec::as_slice) {
            let Some(&(x, y, len)) = self.edges.get(e) else {
                continue;
            };
            if used.get(e).copied().unwrap_or(true) {
                continue;
            }
            if let Some(u) = used.get_mut(e) {
                *u = true;
            }
            let w = if x == v { y } else { x };
            best = best.max(len + self.trail_from(w, used));
            if let Some(u) = used.get_mut(e) {
                *u = false;
            }
        }
        best
    }
}

#[cfg(test)]
#[path = "game_tests.rs"]
mod tests;
