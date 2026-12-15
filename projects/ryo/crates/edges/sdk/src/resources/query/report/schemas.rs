//! Checked wire shapes for the `query report` entry.

use super::types::RoundPresence;
use ryo_table::table::types::Count;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Caller-supplied report round count checked to be non-zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RoundCountSchema {
    /// Number of rounds to report.
    pub(super) rounds: Count,
}

/// Refusal returned when a report round count is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RoundCountSchemaError {
    /// Zero rounds cannot be reported.
    Zero,
}

impl TryFrom<RoundCountSchema> for Count {
    type Error = RoundCountSchemaError;

    fn try_from(schema: RoundCountSchema) -> Result<Self, Self::Error> {
        if usize::from(schema.rounds) < 1_usize {
            return Err(RoundCountSchemaError::Zero);
        }
        Ok(schema.rounds)
    }
}

/// Checks `rounds` through [`RoundCountSchema`], returning whether at least one round ran.
pub(super) fn read(rounds: Count) -> RoundPresence {
    match Count::try_from(RoundCountSchema { rounds }) {
        Ok(_non_zero) => RoundPresence::NonZero,
        Err(RoundCountSchemaError::Zero) => RoundPresence::Zero,
    }
}
