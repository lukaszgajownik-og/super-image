//! A hook on the execution of rules.
//!
//! Tools that explain a game (`replay -v`, US-108), look for weak spots
//! (the fuzzer, US-301) or report on rules (US-410) want to see more than
//! the resulting state: which statements ran, which `require` failed, which
//! trigger fired. The engine reports such events to an [`Observer`] passed
//! to the `*_with` functions. Observing never changes what the engine
//! computes. Without an observer ([`NoObserver`]) the engine builds no
//! events at all.

use rs_dsl::Span;

use crate::data::ArgValue;

/// Something that happened while the engine ran rules.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event<'a> {
    /// A primitive statement is about to run (it counts one step of the
    /// budget, section 10.8).
    Statement {
        /// The statement.
        span: Span,
    },
    /// A `require` condition of a candidate action was evaluated.
    Require {
        /// The action name.
        action: &'a str,
        /// The condition, counted from 0 in the `require` block.
        index: usize,
        /// Its value.
        holds: bool,
        /// The condition.
        span: Span,
    },
    /// A trigger instance fired: its guard held and its effect is about to
    /// run.
    Trigger {
        /// The trigger name.
        trigger: &'a str,
        /// Its `per` key, if any.
        key: Option<ArgValue>,
        /// The trigger declaration.
        span: Span,
    },
    /// An end condition instance was checked after an action.
    Condition {
        /// The condition name.
        condition: &'a str,
        /// Its `per` key, if any.
        key: Option<ArgValue>,
        /// Whether it held (the first one that holds ends the game).
        holds: bool,
    },
}

/// Receives the [`Event`]s of an operation, in the order they happen.
pub trait Observer {
    /// Whether to report events at all; the engine skips building them
    /// when this is `false`.
    fn active(&self) -> bool {
        true
    }

    /// One event.
    fn on_event(&mut self, event: &Event<'_>);
}

/// The observer that ignores everything; the default of the API.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoObserver;

impl Observer for NoObserver {
    fn active(&self) -> bool {
        false
    }

    fn on_event(&mut self, _event: &Event<'_>) {}
}

/// An observer that keeps every event as text, for tests and debugging.
#[derive(Clone, Debug, Default)]
pub struct EventLog {
    /// One line per event.
    pub lines: Vec<String>,
}

impl Observer for EventLog {
    fn on_event(&mut self, event: &Event<'_>) {
        let line = match event {
            Event::Statement { span } => format!("statement {}:{}", span.line, span.column),
            Event::Require {
                action,
                index,
                holds,
                ..
            } => format!("require {action} #{index} {holds}"),
            Event::Trigger { trigger, key, .. } => match key {
                Some(k) => format!("trigger {trigger}({k})"),
                None => format!("trigger {trigger}"),
            },
            Event::Condition {
                condition,
                key,
                holds,
            } => match key {
                Some(k) => format!("condition {condition}({k}) {holds}"),
                None => format!("condition {condition} {holds}"),
            },
        };
        self.lines.push(line);
    }
}
