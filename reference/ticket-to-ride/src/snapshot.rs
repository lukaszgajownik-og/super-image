//! Outcome (spec 12.3) and the values the differential test compares
//! (contract 3.12).

use std::fmt::Write as _;

use crate::types::{Color, Route, Step};

/// The end condition that ended the game (contract 3.8), in declaration
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Condition {
    /// The last round after a player went down to 2 trains or fewer.
    FinalRound,
    /// Every player passed in a row (U-6).
    Stalemate,
    /// `max_turns` turns were played (U-7).
    TurnLimit,
}

impl Condition {
    /// The condition name in the outcome.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Condition::FinalRound => "final_round",
            Condition::Stalemate => "stalemate",
            Condition::TurnLimit => "turn_limit",
        }
    }
}

/// The outcome of a finished game (spec 12.3). `key` is always `null` here.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Outcome {
    /// The condition that ended the game.
    pub condition: Condition,
    /// `ranks[i]` is the rank of seat `i + 1` (competition ranking).
    pub ranks: Vec<u32>,
}

impl Outcome {
    /// `{"condition": "final_round", "key": null, "ranks": [2, 1]}`.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        format!(
            "{{\"condition\": \"{}\", \"key\": null, \"ranks\": {}}}",
            self.condition.name(),
            json_list(&self.ranks)
        )
    }
}

fn json_list<T: ToString>(items: &[T]) -> String {
    let parts: Vec<String> = items.iter().map(ToString::to_string).collect();
    format!("[{}]", parts.join(", "))
}

/// Public per-player values compared after each action (contract 3.12,
/// point 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerSnapshot {
    /// `score`: during the game only route points (U-10).
    pub score: i32,
    /// `trains_left`.
    pub trains_left: u32,
    /// Number of cards in `hand`.
    pub hand: u32,
    /// Number of tickets in `tickets` (kept tickets).
    pub tickets: u32,
}

/// The state compared after each action (contract 3.12, point 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// Current seat (1-based).
    pub current_player: u32,
    /// Current step.
    pub step: Step,
    /// Completed turns, opening turns included.
    pub turns: u32,
    /// One entry per seat, in seat order.
    pub players: Vec<PlayerSnapshot>,
    /// Claimed routes with their owner seat, in canonical route order.
    pub claimed: Vec<(Route, u32)>,
    /// Number of cards in `train_deck`.
    pub train_deck: u32,
    /// Number of cards in `discard`.
    pub discard: u32,
    /// Number of cards in `market`.
    pub market: u32,
    /// Faces of the market cards in ascending id order.
    pub market_faces: Vec<Color>,
}

impl Snapshot {
    /// Canonical JSON of the snapshot, for logs and comparison.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut s = String::new();
        let _ = write!(
            s,
            "{{\"current_player\": {}, \"step\": \"{}\", \"turns\": {}, \"players\": [",
            self.current_player,
            self.step.name(),
            self.turns
        );
        let players: Vec<String> = self
            .players
            .iter()
            .map(|p| {
                format!(
                    "{{\"score\": {}, \"trains_left\": {}, \"hand\": {}, \"tickets\": {}}}",
                    p.score, p.trains_left, p.hand, p.tickets
                )
            })
            .collect();
        s.push_str(&players.join(", "));
        s.push_str("], \"claimed\": {");
        let claimed: Vec<String> = self
            .claimed
            .iter()
            .map(|(r, p)| format!("\"{}\": {p}", r.name()))
            .collect();
        s.push_str(&claimed.join(", "));
        let faces: Vec<String> = self
            .market_faces
            .iter()
            .map(|c| format!("\"{}\"", c.name()))
            .collect();
        let _ = write!(
            s,
            "}}, \"train_deck\": {}, \"discard\": {}, \"market\": {}, \"market_faces\": [{}]}}",
            self.train_deck,
            self.discard,
            self.market,
            faces.join(", ")
        );
        s
    }
}

/// Final per-player values (contract 3.12, point 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinalPlayer {
    /// Final `score`.
    pub score: i32,
    /// `tickets_completed`.
    pub tickets_completed: u32,
    /// `longest_path`: weight of the longest trail.
    pub longest_path: u32,
    /// `longest_bonus`: 1 if the player got the bonus.
    pub longest_bonus: u32,
}

/// The values compared at the end of a game (contract 3.12, point 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinalSnapshot {
    /// The outcome (condition and ranks).
    pub outcome: Outcome,
    /// One entry per seat, in seat order.
    pub players: Vec<FinalPlayer>,
    /// Completed turns.
    pub turns: u32,
    /// Number of applied actions.
    pub actions: u32,
}

impl FinalSnapshot {
    /// Canonical JSON of the final values.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let players: Vec<String> = self
            .players
            .iter()
            .map(|p| {
                format!(
                    "{{\"score\": {}, \"tickets_completed\": {}, \"longest_path\": {}, \"longest_bonus\": {}}}",
                    p.score, p.tickets_completed, p.longest_path, p.longest_bonus
                )
            })
            .collect();
        format!(
            "{{\"outcome\": {}, \"players\": [{}], \"turns\": {}, \"actions\": {}}}",
            self.outcome.to_json_string(),
            players.join(", "),
            self.turns,
            self.actions
        )
    }
}
