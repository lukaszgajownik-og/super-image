//! The registry of `rulesmith` commands.
//!
//! The help text, the `(planned)` marks, the `E0003` messages and the
//! `--help --json` command list all come from [`COMMANDS`]. A story that
//! implements a command flips its `implemented` flag and adds a handler in
//! [`crate::app`]; it does not change names, order or summaries without
//! updating the CLI brief (`docs/ux/US-004.md`).

/// One command of the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandSpec {
    /// Name typed after `rulesmith`.
    pub name: &'static str,
    /// One line for `--help`: imperative, at most 50 characters, no period.
    pub summary: &'static str,
    /// Whether the command works. A command that does not ends with exit
    /// code 69 and is marked `(planned)` in the help.
    pub implemented: bool,
    /// Milestone that implements the command, e.g. `M3a`.
    pub milestone: &'static str,
    /// Story that implements the command. Kept for maintainers only: tool
    /// output never shows story numbers.
    pub story: &'static str,
}

impl CommandSpec {
    /// The summary as `rulesmith --help` lists it, with ` (planned)` while
    /// the command is not implemented.
    pub fn help_summary(&self) -> String {
        if self.implemented {
            self.summary.to_owned()
        } else {
            format!("{} (planned)", self.summary)
        }
    }
}

/// Every command, in the order of the work loop in the PRD.
pub const COMMANDS: [CommandSpec; 10] = [
    CommandSpec {
        name: "init",
        summary: "Create a game project: rules, config, runs",
        implemented: false,
        milestone: "M4",
        story: "US-414",
    },
    CommandSpec {
        name: "translate",
        summary: "Turn a plain-language description into DSL",
        implemented: false,
        milestone: "M5",
        story: "US-502",
    },
    CommandSpec {
        name: "check",
        summary: "Parse and validate rules, run control scenarios",
        implemented: false,
        milestone: "M1",
        story: "US-104",
    },
    CommandSpec {
        name: "explain",
        summary: "Describe the DSL rules in plain English",
        implemented: false,
        milestone: "M5",
        story: "US-505",
    },
    CommandSpec {
        name: "fuzz",
        summary: "Hunt for deadlocks, endless games, dead elements",
        implemented: false,
        milestone: "M3a",
        story: "US-301",
    },
    CommandSpec {
        name: "sim",
        summary: "Play games with bots and compute metrics",
        implemented: false,
        milestone: "M4",
        story: "US-401",
    },
    CommandSpec {
        name: "goals",
        summary: "Check design goals; non-zero exit if one fails",
        implemented: false,
        milestone: "M4",
        story: "US-409",
    },
    CommandSpec {
        name: "report",
        summary: "Build HTML and JSON reports from runs",
        implemented: false,
        milestone: "M4",
        story: "US-410",
    },
    CommandSpec {
        name: "replay",
        summary: "Replay a recorded game step by step",
        implemented: false,
        milestone: "M1",
        story: "US-108",
    },
    CommandSpec {
        name: "run",
        summary: "Run check, fuzz, sim, goals and report",
        implemented: false,
        milestone: "M4",
        story: "US-414",
    },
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

    // US-004: nothing is implemented in M0, so everything is planned.
    #[test]
    fn us004_planned_mark() {
        for c in COMMANDS {
            assert!(!c.implemented, "{}", c.name);
            assert!(c.help_summary().ends_with(" (planned)"));
        }
        let done = CommandSpec {
            implemented: true,
            ..COMMANDS[0]
        };
        assert_eq!(done.help_summary(), done.summary);
    }

    // US-004
    #[test]
    fn us004_find() {
        assert_eq!(find("fuzz").map(|c| c.milestone), Some("M3a"));
        assert_eq!(find("simulate"), None);
    }
}
