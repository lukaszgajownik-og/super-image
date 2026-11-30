//! The registry of `rulesmith` commands.
//!
//! The help text, the `(planned)` marks, the `E0003` messages and the
//! `--help --json` command list all come from [`COMMANDS`]. A story that
//! implements a command gives it its arguments (`args`) and its handler
//! (`run`); it does not change names, order or summaries without updating
//! the CLI brief (`docs/ux/US-004.md`).

use clap::{ArgMatches, Command};

use crate::app::{Context, Outcome};
use crate::commands;

/// Runs a command: gets the global options and the environment in the
/// context, and the command's own arguments as clap parsed them.
pub type Handler = fn(&Context<'_>, &ArgMatches) -> Outcome;

/// Adds a command's own arguments and help to its clap definition.
pub type Args = fn(Command) -> Command;

/// One command of the CLI.
#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    /// Name typed after `rulesmith`.
    pub name: &'static str,
    /// One line for `--help`: imperative, at most 50 characters, no period.
    pub summary: &'static str,
    /// Milestone that implements the command, e.g. `M3a`.
    pub milestone: &'static str,
    /// Story that implements the command. Kept for maintainers only: tool
    /// output never shows story numbers.
    pub story: &'static str,
    /// The command's own arguments. A planned command has none: it
    /// accepts and ignores any argument.
    pub args: Option<Args>,
    /// The handler. A command without one ends with exit code 69 and is
    /// marked `(planned)` in the help.
    pub run: Option<Handler>,
}

/// Commands are the same when their names are.
impl PartialEq for CommandSpec {
    fn eq(&self, other: &CommandSpec) -> bool {
        self.name == other.name
    }
}

impl Eq for CommandSpec {}

impl CommandSpec {
    /// Whether the command works.
    pub const fn implemented(&self) -> bool {
        self.run.is_some()
    }

    /// The summary as `rulesmith --help` lists it, with ` (planned)` while
    /// the command is not implemented.
    pub fn help_summary(&self) -> String {
        if self.implemented() {
            self.summary.to_owned()
        } else {
            format!("{} (planned)", self.summary)
        }
    }

    const fn planned(
        name: &'static str,
        summary: &'static str,
        milestone: &'static str,
        story: &'static str,
    ) -> CommandSpec {
        CommandSpec {
            name,
            summary,
            milestone,
            story,
            args: None,
            run: None,
        }
    }
}

/// Every command, in the order of the work loop in the PRD.
pub const COMMANDS: [CommandSpec; 10] = [
    CommandSpec::planned(
        "init",
        "Create a game project: rules, config, runs",
        "M4",
        "US-414",
    ),
    CommandSpec::planned(
        "translate",
        "Turn a plain-language description into DSL",
        "M5",
        "US-502",
    ),
    CommandSpec {
        name: "check",
        summary: "Parse and validate rules, run control scenarios",
        milestone: "M1",
        story: "US-104",
        args: Some(commands::check::args),
        run: Some(commands::check::run),
    },
    CommandSpec::planned(
        "explain",
        "Describe the DSL rules in plain English",
        "M5",
        "US-505",
    ),
    CommandSpec::planned(
        "fuzz",
        "Hunt for deadlocks, endless games, dead elements",
        "M3a",
        "US-301",
    ),
    CommandSpec::planned(
        "sim",
        "Play games with bots and compute metrics",
        "M4",
        "US-401",
    ),
    CommandSpec::planned(
        "goals",
        "Check design goals; non-zero exit if one fails",
        "M4",
        "US-409",
    ),
    CommandSpec::planned(
        "report",
        "Build HTML and JSON reports from runs",
        "M4",
        "US-410",
    ),
    CommandSpec::planned(
        "replay",
        "Replay a recorded game step by step",
        "M1",
        "US-108",
    ),
    CommandSpec::planned(
        "run",
        "Run check, fuzz, sim, goals and report",
        "M4",
        "US-414",
    ),
];

/// The command with this name.
pub fn find(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|c| c.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-004: the ten commands of the PRD, in the order of the work loop.
    #[test]
    fn us004_ten_commands_in_order() {
        let names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "init",
                "translate",
                "check",
                "explain",
                "fuzz",
                "sim",
                "goals",
                "report",
                "replay",
                "run"
            ]
        );
    }

    // US-004: summaries are short, without a final period.
    #[test]
    fn us004_summaries_follow_the_rules() {
        for c in COMMANDS {
            assert!(c.summary.chars().count() <= 50, "{}", c.name);
            assert!(!c.summary.ends_with('.'), "{}", c.name);
            assert!(c.summary.is_ascii(), "{}", c.name);
        }
    }

    // US-004 US-104: only `check` is implemented after US-104; the others
    // are planned. A command is implemented exactly when it has a handler,
    // and then it also has its own arguments.
    #[test]
    fn us104_planned_mark() {
        for c in COMMANDS {
            assert_eq!(c.implemented(), c.name == "check", "{}", c.name);
            assert_eq!(c.args.is_some(), c.implemented(), "{}", c.name);
            if c.implemented() {
                assert_eq!(c.help_summary(), c.summary);
            } else {
                assert!(c.help_summary().ends_with(" (planned)"));
            }
        }
    }

    // US-004
    #[test]
    fn us004_find() {
        assert_eq!(find("fuzz").map(|c| c.milestone), Some("M3a"));
        assert_eq!(find("simulate"), None);
        assert_eq!(find("check"), find("check"));
    }
}
