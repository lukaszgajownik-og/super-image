//! Diagnostic codes (`E0001`, `W2101`, ...) and their ranges.
//!
//! A code never changes meaning once it is given out, and a removed code is
//! never reused. Every code the tool emits is a constant in this module, so
//! tests and documentation can search for it.

use std::fmt;
use std::ops::RangeInclusive;

/// Whether a code belongs to an error or to a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CodeKind {
    /// `E` prefix.
    Error,
    /// `W` prefix, same numbering ranges as errors.
    Warning,
}

/// A stable diagnostic code such as `E0003`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Code {
    kind: CodeKind,
    number: u16,
}

impl Code {
    /// An error code, `E` followed by four digits.
    pub const fn error(number: u16) -> Code {
        Code {
            kind: CodeKind::Error,
            number,
        }
    }

    /// A warning code, `W` followed by four digits.
    pub const fn warning(number: u16) -> Code {
        Code {
            kind: CodeKind::Warning,
            number,
        }
    }

    /// `E` or `W`.
    pub const fn kind(self) -> CodeKind {
        self.kind
    }

    /// The four-digit number.
    pub const fn number(self) -> u16 {
        self.number
    }

    /// The range this code belongs to, `None` for a number outside every
    /// range.
    pub fn range(self) -> Option<CodeRange> {
        CodeRange::ALL
            .into_iter()
            .find(|r| r.numbers().contains(&self.number))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = match self.kind {
            CodeKind::Error => 'E',
            CodeKind::Warning => 'W',
        };
        write!(f, "{prefix}{:04}", self.number)
    }
}

impl serde::Serialize for Code {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Where a diagnostic comes from, by the number of its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeRange {
    /// `0001`-`0999`: the CLI and the invocation (US-004 and commands).
    Cli,
    /// `1001`-`1999`: syntax and language version (parser).
    Syntax,
    /// `2001`-`2999`: static validation.
    Validation,
    /// `3001`-`3999`: rule errors during a game.
    Rules,
    /// `4001`-`4999`: project configuration, replay and run files.
    Project,
    /// `5001`-`5999`: input and output, model providers.
    Io,
    /// `9001`-`9999`: internal errors.
    Internal,
}

impl CodeRange {
    /// Every range, in numeric order.
    pub const ALL: [CodeRange; 7] = [
        CodeRange::Cli,
        CodeRange::Syntax,
        CodeRange::Validation,
        CodeRange::Rules,
        CodeRange::Project,
        CodeRange::Io,
        CodeRange::Internal,
    ];

    /// The numbers that belong to this range.
    pub const fn numbers(self) -> RangeInclusive<u16> {
        match self {
            CodeRange::Cli => 1..=999,
            CodeRange::Syntax => 1001..=1999,
            CodeRange::Validation => 2001..=2999,
            CodeRange::Rules => 3001..=3999,
            CodeRange::Project => 4001..=4999,
            CodeRange::Io => 5001..=5999,
            CodeRange::Internal => 9001..=9999,
        }
    }
}

/// `E0001`: unknown command. Exit code 2.
pub const UNKNOWN_COMMAND: Code = Code::error(1);
/// `E0002`: unknown option. Exit code 2.
pub const UNKNOWN_OPTION: Code = Code::error(2);
/// `E0003`: the command is not implemented yet. Exit code 69.
pub const NOT_IMPLEMENTED: Code = Code::error(3);
/// `E0004`: invalid value for an option. Exit code 2.
pub const INVALID_VALUE: Code = Code::error(4);
/// `E0005`: two options that cannot be used together. Exit code 2.
pub const CONFLICTING_OPTIONS: Code = Code::error(5);
/// `E0006`: an option is missing its value. Exit code 2.
pub const MISSING_VALUE: Code = Code::error(6);
/// `E0007`: no command was given. Exit code 2. In text mode the help on
/// stderr stands for it; the code shows up in `--json` output.
pub const MISSING_COMMAND: Code = Code::error(7);
/// `E0008`: any other invalid invocation the argument parser rejects.
/// Exit code 2.
pub const INVALID_ARGUMENTS: Code = Code::error(8);
/// `E0009`: a directory holds more than one rules file, so the invocation
/// does not say which to check (US-104). Exit code 2.
pub const SEVERAL_RULES_FILES: Code = Code::error(9);
/// `E5001`: the output could not be written to stdout (full disk, closed
/// file). Exit code 5. A closed pipe is not an error.
pub const OUTPUT_NOT_WRITTEN: Code = Code::error(5001);
/// `E5002`: an input file cannot be read (US-104). Exit code 5.
pub const CANNOT_READ: Code = Code::error(5002);
/// `E5003`: a directory holds no rules file (US-104). Exit code 5.
pub const NO_RULES_FILE: Code = Code::error(5003);
/// `E9001`: internal error, a bug in Rulesmith. Exit code 70.
pub const INTERNAL: Code = Code::error(9001);

/// The code of a DSL diagnostic (`E1xxx`, `E2xxx`, `W2xxx`). Their
/// constants live in `rs_dsl::Code`, the one list shared with the
/// specification (sections 15.1 and 15.2).
pub fn from_dsl(code: rs_dsl::Code) -> Code {
    let text = code.as_str();
    let number = text.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0);
    if text.starts_with('W') {
        Code::warning(number)
    } else {
        Code::error(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-004
    #[test]
    fn us004_codes_print_with_prefix_and_four_digits() {
        assert_eq!(UNKNOWN_COMMAND.to_string(), "E0001");
        assert_eq!(INTERNAL.to_string(), "E9001");
        assert_eq!(Code::warning(2101).to_string(), "W2101");
    }

    // US-004: the ranges of the brief.
    #[test]
    fn us004_codes_fall_into_ranges() {
        assert_eq!(UNKNOWN_COMMAND.range(), Some(CodeRange::Cli));
        assert_eq!(Code::error(999).range(), Some(CodeRange::Cli));
        assert_eq!(Code::error(1000).range(), None);
        assert_eq!(Code::error(1001).range(), Some(CodeRange::Syntax));
        assert_eq!(Code::warning(2101).range(), Some(CodeRange::Validation));
        assert_eq!(Code::error(3999).range(), Some(CodeRange::Rules));
        assert_eq!(Code::error(4001).range(), Some(CodeRange::Project));
        assert_eq!(Code::error(5001).range(), Some(CodeRange::Io));
        assert_eq!(Code::error(6001).range(), None);
        assert_eq!(INTERNAL.range(), Some(CodeRange::Internal));
        assert_eq!(OUTPUT_NOT_WRITTEN.range(), Some(CodeRange::Io));
    }

    // US-004: the codes given out by US-004 stay in the CLI range, except the
    // output and internal errors.
    #[test]
    fn us004_cli_codes_are_in_cli_range() {
        for code in [
            UNKNOWN_COMMAND,
            UNKNOWN_OPTION,
            NOT_IMPLEMENTED,
            INVALID_VALUE,
            CONFLICTING_OPTIONS,
            MISSING_VALUE,
            MISSING_COMMAND,
            INVALID_ARGUMENTS,
            SEVERAL_RULES_FILES,
        ] {
            assert_eq!(code.range(), Some(CodeRange::Cli), "{code}");
        }
        assert_eq!(CANNOT_READ.range(), Some(CodeRange::Io));
        assert_eq!(NO_RULES_FILE.range(), Some(CodeRange::Io));
    }

    // US-104: DSL codes keep their number, prefix and range.
    #[test]
    fn us104_dsl_codes() {
        assert_eq!(from_dsl(rs_dsl::Code::E1012).to_string(), "E1012");
        assert_eq!(from_dsl(rs_dsl::Code::W2101).to_string(), "W2101");
        for code in rs_dsl::Code::ALL {
            assert_eq!(from_dsl(code).range(), Some(CodeRange::Syntax), "{code}");
        }
        for code in rs_dsl::Code::VALIDATION {
            let cli = from_dsl(code);
            assert_eq!(cli.to_string(), code.as_str());
            assert_eq!(cli.range(), Some(CodeRange::Validation), "{code}");
        }
    }
}
