//! Exit codes of `rulesmith`: one table for every command.
//!
//! Codes 0 to 5 talk about the game and the input, 69 and above about the
//! tool itself. The names double as the `status` field of the `--json`
//! envelope. This is the only place that defines them; commands import
//! [`ExitStatus`] instead of using bare numbers.

/// How a `rulesmith` invocation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitStatus {
    /// 0: the command ran and nothing is broken. Warnings do not change it.
    Ok,
    /// 1: the command ran and found a problem in the game (unmet goal,
    /// broken invariant, deadlock, failed control scenario, replay mismatch).
    Failed,
    /// 2: bad invocation (unknown command or option, bad value, conflict).
    Usage,
    /// 3: the input is invalid, so the command could not start (DSL syntax
    /// or validation error, bad project config, corrupt replay file).
    Invalid,
    /// 4: the result is inconclusive even after extra games (`goals`, `run`).
    Inconclusive,
    /// 5: a problem outside the game: files, model providers.
    Io,
    /// 69: the command exists in the CLI but does not work yet.
    NotImplemented,
    /// 70: a bug in Rulesmith, including a caught panic.
    Internal,
    /// 130: interrupted with Ctrl-C.
    Interrupted,
}

impl ExitStatus {
    /// Every status, in the order of the table in the CLI brief.
    pub const ALL: [ExitStatus; 9] = [
        ExitStatus::Ok,
        ExitStatus::Failed,
        ExitStatus::Usage,
        ExitStatus::Invalid,
        ExitStatus::Inconclusive,
        ExitStatus::Io,
        ExitStatus::NotImplemented,
        ExitStatus::Internal,
        ExitStatus::Interrupted,
    ];

    /// The process exit code.
    pub const fn code(self) -> u8 {
        match self {
            ExitStatus::Ok => 0,
            ExitStatus::Failed => 1,
            ExitStatus::Usage => 2,
            ExitStatus::Invalid => 3,
            ExitStatus::Inconclusive => 4,
            ExitStatus::Io => 5,
            ExitStatus::NotImplemented => 69,
            ExitStatus::Internal => 70,
            ExitStatus::Interrupted => 130,
        }
    }

    /// The stable name, used as `status` in JSON output.
    pub const fn name(self) -> &'static str {
        match self {
            ExitStatus::Ok => "ok",
            ExitStatus::Failed => "failed",
            ExitStatus::Usage => "usage",
            ExitStatus::Invalid => "invalid",
            ExitStatus::Inconclusive => "inconclusive",
            ExitStatus::Io => "io",
            ExitStatus::NotImplemented => "not_implemented",
            ExitStatus::Internal => "internal",
            ExitStatus::Interrupted => "interrupted",
        }
    }

    /// The status with this exit code, if there is one.
    pub fn from_code(code: u8) -> Option<ExitStatus> {
        ExitStatus::ALL.into_iter().find(|s| s.code() == code)
    }

    /// Rank used by [`ExitStatus::combine`]: higher wins.
    ///
    /// The brief fixes the order 70, 130, 5, 3, 2, 1, 4, 0. It does not
    /// place 69; it sits between usage and a finding, because a step that
    /// cannot run says less about the game than a usage error, but more
    /// than a finding of a step that did run.
    const fn precedence(self) -> u8 {
        match self {
            ExitStatus::Internal => 8,
            ExitStatus::Interrupted => 7,
            ExitStatus::Io => 6,
            ExitStatus::Invalid => 5,
            ExitStatus::Usage => 4,
            ExitStatus::NotImplemented => 3,
            ExitStatus::Failed => 2,
            ExitStatus::Inconclusive => 1,
            ExitStatus::Ok => 0,
        }
    }

    /// The status of a command that produced both `self` and `other`, for
    /// example `run`, which chains several steps. An unmet goal (1) beats an
    /// inconclusive one (4).
    #[must_use]
    pub const fn combine(self, other: ExitStatus) -> ExitStatus {
        if other.precedence() > self.precedence() {
            other
        } else {
            self
        }
    }
}

impl From<ExitStatus> for std::process::ExitCode {
    fn from(status: ExitStatus) -> Self {
        std::process::ExitCode::from(status.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // US-004: every code of the brief's table exists with its name, even the
    // ones nothing returns in M0.
    #[test]
    fn us004_table_of_exit_codes() {
        let table: Vec<(u8, &str)> = ExitStatus::ALL
            .iter()
            .map(|s| (s.code(), s.name()))
            .collect();
        assert_eq!(
            table,
            [
                (0, "ok"),
                (1, "failed"),
                (2, "usage"),
                (3, "invalid"),
                (4, "inconclusive"),
                (5, "io"),
                (69, "not_implemented"),
                (70, "internal"),
                (130, "interrupted"),
            ]
        );
    }

    // US-004
    #[test]
    fn us004_from_code_round_trips() {
        for status in ExitStatus::ALL {
            assert_eq!(ExitStatus::from_code(status.code()), Some(status));
        }
        assert_eq!(ExitStatus::from_code(101), None);
    }

    // US-004 G-4: precedence 70, 130, 5, 3, 2, 1, 4, 0.
    #[test]
    fn us004_combine_follows_precedence() {
        let order = [70, 130, 5, 3, 2, 69, 1, 4, 0];
        for (i, &hi) in order.iter().enumerate() {
            for &lo in &order[i..] {
                let (Some(hi), Some(lo)) = (ExitStatus::from_code(hi), ExitStatus::from_code(lo))
                else {
                    panic!("unknown code in test table");
                };
                assert_eq!(hi.combine(lo), hi, "{hi:?} vs {lo:?}");
                assert_eq!(lo.combine(hi), hi, "{lo:?} vs {hi:?}");
            }
        }
        assert_eq!(
            ExitStatus::Failed.combine(ExitStatus::Inconclusive),
            ExitStatus::Failed
        );
    }
}
