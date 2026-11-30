//! Errors with a kind, a stable code and a message with context (N-8).

use std::fmt;

/// What went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// The number of players is outside 2..=5.
    PlayerCount,
    /// A game parameter is unknown or outside its range.
    Param,
    /// The action is not well formed: unknown name, missing or extra
    /// argument, wrong type, value outside the parameter's domain (spec
    /// 12.1, `E3012`).
    MalformedAction,
    /// The action is well formed but not legal in this state (spec 12.1,
    /// `E3007`).
    IllegalAction,
    /// The action names a seat outside `1..=n` or a seat that is not the
    /// current player: it is not in `legal_actions` of that seat (spec
    /// 10.4, `E3007`, like [`ErrorKind::IllegalAction`]; a separate kind
    /// only to say why).
    NotCurrentPlayer,
    /// The game is over; no action applies (spec 10.4, `E3008`).
    GameOver,
    /// A driver went past its safety limit of actions (never expected).
    ActionLimit,
}

impl ErrorKind {
    /// Stable code of the error. Errors of `apply` use the codes of spec
    /// 10.4 (`E3007`, `E3008`, `E3012`); the others are names of this
    /// crate.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::PlayerCount => "player_count",
            ErrorKind::Param => "param",
            ErrorKind::MalformedAction => "E3012",
            ErrorKind::IllegalAction => "E3007",
            ErrorKind::NotCurrentPlayer => "E3007",
            ErrorKind::GameOver => "E3008",
            ErrorKind::ActionLimit => "action_limit",
        }
    }
}

/// An error of the reference implementation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    message: String,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// The kind of the error.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The stable code of the error.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    /// The message with context.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error[{}]: {}", self.code(), self.message)
    }
}

impl std::error::Error for Error {}
