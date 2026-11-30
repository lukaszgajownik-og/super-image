//! Errors of the engine (sections 10.9 and 15 of the spec).
//!
//! A rule error ends the operation, never the process (E-8, N-8). It is a
//! value with a stable code, a message, the place in the DSL, the operation,
//! the action being applied and the state before the operation, so that the
//! failure can be replayed. US-111 refines the details.

use core::fmt;

use rs_dsl::Span;

use crate::data::Action;
use crate::state::State;

/// Codes the engine reports.
///
/// `E3xxx` are rule errors of a running game (section 15.3). `E2xxx` are
/// the checks of section 14 that the engine needs to run a game safely:
/// [`crate::Rules::compile`] reports them for rules it cannot run (the full
/// validator is US-104), and [`crate::new_game`] for the instance checks of
/// section 10.2 that depend on params and the player count. `E1038` guards
/// against an AST nested deeper than any the parser accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// Blocks or expressions nested too deep.
    E1038,
    /// Missing required section.
    E2001,
    /// Unknown name.
    E2002,
    /// Unknown zone.
    E2003,
    /// Unknown action.
    E2004,
    /// Unknown type.
    E2005,
    /// Duplicate name, or a predeclared name declared again.
    E2006,
    /// Local name hides another name.
    E2007,
    /// Type mismatch.
    E2008,
    /// Wrong arguments or key.
    E2009,
    /// Unknown or ambiguous field.
    E2010,
    /// `owner` visibility without `per player`.
    E2011,
    /// `actor` is not available here.
    E2012,
    /// Not a constant expression.
    E2013,
    /// Empty range, default outside its range, or a bound beyond ±(2^53 − 1).
    E2014,
    /// Operation needs an ordered zone.
    E2016,
    /// No end condition.
    E2019,
    /// Assignment target is not a counter.
    E2020,
    /// Statement not allowed in this block.
    E2021,
    /// `deal` target is not a `per player` zone.
    E2022,
    /// Invalid `start` zone.
    E2023,
    /// Action listed twice in one step.
    E2024,
    /// `rank_by` entry is not a `per player` counter.
    E2025,
    /// `by_score` without `scoring`.
    E2026,
    /// Invalid `per` key type.
    E2027,
    /// Action has too many parameter combinations.
    E2028,
    /// Invalid player count range in `players`.
    E2029,
    /// Invalid edge.
    E2031,
    /// Invalid grid size.
    E2032,
    /// Too many components.
    E2033,
    /// Negative `copies`.
    E2034,
    /// Unknown parameter in an override.
    E2035,
    /// Parameter override of the wrong type or out of range.
    E2036,
    /// Player count not allowed by `players`.
    E2037,
    /// `emptied` needs a fixed zone instance.
    E2038,
    /// `deal` source is an instance of its target zone.
    E2039,
    /// A grid has more cells than an instance allows.
    E2048,
    /// Too many zone or counter instances.
    E2049,
    /// Not enough components to move.
    E3001,
    /// Counter value outside its range.
    E3002,
    /// Integer overflow.
    E3003,
    /// Division or remainder by zero.
    E3004,
    /// `top` of an empty zone.
    E3005,
    /// Step budget exceeded.
    E3006,
    /// Action is not legal in this state.
    E3007,
    /// The game is already over.
    E3008,
    /// `roll` with an empty or too large range.
    E3009,
    /// Negative amount in `move` or `deal`.
    E3010,
    /// `actor` is undefined: trigger fired during setup.
    E3011,
    /// Malformed action.
    E3012,
    /// Grid cell out of bounds.
    E3013,
    /// Position outside the zone in `at`.
    E3014,
    /// Value outside the type of a table or procedure parameter.
    E3015,
    /// No step of the turn can start.
    E3016,
    /// Negative weight in `longest_trail`.
    E3017,
}

impl ErrorCode {
    /// The code as written in diagnostics, for example `"E3001"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            ErrorCode::E1038 => "E1038",
            ErrorCode::E2001 => "E2001",
            ErrorCode::E2002 => "E2002",
            ErrorCode::E2003 => "E2003",
            ErrorCode::E2004 => "E2004",
            ErrorCode::E2005 => "E2005",
            ErrorCode::E2006 => "E2006",
            ErrorCode::E2007 => "E2007",
            ErrorCode::E2008 => "E2008",
            ErrorCode::E2009 => "E2009",
            ErrorCode::E2010 => "E2010",
            ErrorCode::E2011 => "E2011",
            ErrorCode::E2012 => "E2012",
            ErrorCode::E2013 => "E2013",
            ErrorCode::E2014 => "E2014",
            ErrorCode::E2016 => "E2016",
            ErrorCode::E2019 => "E2019",
            ErrorCode::E2020 => "E2020",
            ErrorCode::E2021 => "E2021",
            ErrorCode::E2022 => "E2022",
            ErrorCode::E2023 => "E2023",
            ErrorCode::E2024 => "E2024",
            ErrorCode::E2025 => "E2025",
            ErrorCode::E2026 => "E2026",
            ErrorCode::E2027 => "E2027",
            ErrorCode::E2028 => "E2028",
            ErrorCode::E2029 => "E2029",
            ErrorCode::E2031 => "E2031",
            ErrorCode::E2032 => "E2032",
            ErrorCode::E2033 => "E2033",
            ErrorCode::E2034 => "E2034",
            ErrorCode::E2035 => "E2035",
            ErrorCode::E2036 => "E2036",
            ErrorCode::E2037 => "E2037",
            ErrorCode::E2038 => "E2038",
            ErrorCode::E2039 => "E2039",
            ErrorCode::E2048 => "E2048",
            ErrorCode::E2049 => "E2049",
            ErrorCode::E3001 => "E3001",
            ErrorCode::E3002 => "E3002",
            ErrorCode::E3003 => "E3003",
            ErrorCode::E3004 => "E3004",
            ErrorCode::E3005 => "E3005",
            ErrorCode::E3006 => "E3006",
            ErrorCode::E3007 => "E3007",
            ErrorCode::E3008 => "E3008",
            ErrorCode::E3009 => "E3009",
            ErrorCode::E3010 => "E3010",
            ErrorCode::E3011 => "E3011",
            ErrorCode::E3012 => "E3012",
            ErrorCode::E3013 => "E3013",
            ErrorCode::E3014 => "E3014",
            ErrorCode::E3015 => "E3015",
            ErrorCode::E3016 => "E3016",
            ErrorCode::E3017 => "E3017",
        }
    }

    /// `true` for the rule errors of a running game (`E3xxx`).
    pub const fn is_rule_error(self) -> bool {
        (self as u32) >= (ErrorCode::E3001 as u32)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The operation during which an error happened (section 10.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// [`crate::Rules::compile`]: the rules cannot be run.
    Compile,
    /// [`crate::new_game`], including `setup`.
    NewGame {
        /// The requested player count.
        player_count: u32,
        /// The master seed.
        seed: u64,
    },
    /// [`crate::legal_actions`] for this seat.
    LegalActions {
        /// The seat asked about.
        player: u32,
    },
    /// [`crate::apply`]; the action is in [`RuleError::action`].
    Apply,
    /// [`crate::check_invariants`], while evaluating this invariant.
    Invariant {
        /// The invariant name.
        name: String,
    },
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Operation::Compile => f.write_str("compile"),
            Operation::NewGame { player_count, seed } => {
                write!(f, "new_game ({player_count} players, seed {seed})")
            }
            Operation::LegalActions { player } => write!(f, "legal_actions for seat {player}"),
            Operation::Apply => f.write_str("apply"),
            Operation::Invariant { name } => write!(f, "invariant `{name}`"),
        }
    }
}

/// An error of the engine: a rule error (`E3xxx`) or a check of the rules
/// (`E2xxx`), with the context of section 10.9. The details are boxed so
/// that results stay small; they are read through `Deref`
/// (`error.code`, `error.span`, ...).
#[derive(Clone, Debug)]
pub struct RuleError(Box<ErrorDetails>);

/// The details of a [`RuleError`].
#[derive(Clone, Debug)]
pub struct ErrorDetails {
    /// The stable code.
    pub code: ErrorCode,
    /// What failed, lowercase, names in backticks.
    pub message: String,
    /// Where in the DSL, when known.
    pub span: Option<Span>,
    /// The operation.
    pub operation: Operation,
    /// The action being applied, or the candidate being checked.
    pub action: Option<Action>,
    /// The state before the operation, so the failure can be replayed.
    pub state: Option<State>,
}

impl core::ops::Deref for RuleError {
    type Target = ErrorDetails;

    fn deref(&self) -> &ErrorDetails {
        &self.0
    }
}

impl RuleError {
    pub(crate) fn from_fault(fault: Fault, operation: Operation) -> Self {
        let span = (!fault.span.is_unknown()).then_some(fault.span);
        Self(Box::new(ErrorDetails {
            code: fault.code,
            message: fault.message,
            span,
            operation,
            action: None,
            state: None,
        }))
    }

    #[must_use]
    pub(crate) fn with_action(mut self, action: Option<Action>) -> Self {
        self.0.action = action;
        self
    }

    #[must_use]
    pub(crate) fn with_state(mut self, state: &State) -> Self {
        self.0.state = Some(state.clone());
        self
    }

    /// The details, owned.
    pub fn into_details(self) -> ErrorDetails {
        *self.0
    }
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)?;
        if let Some(span) = self.span {
            write!(f, " at line {}, column {}", span.line, span.column)?;
        }
        write!(f, " ({}", self.operation)?;
        if let Some(action) = &self.action {
            write!(f, ", action {}", action.log_line())?;
        }
        f.write_str(")")
    }
}

impl core::error::Error for RuleError {}

/// The internal form of an error while running: no operation context yet.
/// `in_trigger` marks an error raised inside a trigger effect, which a cost
/// check must not turn into "illegal" (section 10.3).
#[derive(Clone, Debug)]
pub(crate) struct Fault {
    pub(crate) code: ErrorCode,
    pub(crate) message: String,
    pub(crate) span: Span,
    pub(crate) in_trigger: bool,
}

/// Result of the interpreter; the fault is boxed so that `Ok` stays small.
pub(crate) type Run<T> = Result<T, Box<Fault>>;

/// A fault with this code, message and place.
pub(crate) fn fault(code: ErrorCode, span: Span, message: impl Into<String>) -> Box<Fault> {
    Box::new(Fault {
        code,
        message: message.into(),
        span,
        in_trigger: false,
    })
}
