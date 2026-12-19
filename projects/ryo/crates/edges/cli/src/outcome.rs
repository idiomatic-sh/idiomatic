//! How a command ended, and the process exit code that says so; and, in [`remedy`], what
//! the user does next about each error a command can end with. Every match here names
//! every variant: a wildcard is refused, so a new error variant is classed where it is
//! added.
#![deny(clippy::wildcard_enum_match_arm)]
use std::process::ExitCode;

pub(crate) mod remedy;

#[cfg(test)]
#[path = "outcome_test.rs"]
mod tests;

/// The process exit status an outcome ends with (0, 1, or 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExitStatus(pub(crate) u8);

/// How a command ended: every command's `run` returns one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "propagate the command Outcome to the CLI exit status"]
pub(crate) enum Outcome {
    /// The command did its job: exit 0.
    Success,
    /// The command refused its input or reached a negative verdict: exit 1.
    Failure,
    /// The command could not run: exit 2.
    Error,
}

impl Outcome {
    /// The process exit status.
    #[must_use = "convert ExitStatus into a process ExitCode or assert it in tests"]
    pub(crate) const fn code(self) -> ExitStatus {
        match self {
            Self::Success => ExitStatus(0_u8),
            Self::Failure => ExitStatus(1_u8),
            Self::Error => ExitStatus(2_u8),
        }
    }
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        Self::from(outcome.code().0)
    }
}
