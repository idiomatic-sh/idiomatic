//! Merge outcomes emitted only at rejection or exhaustion.
use instrumentation::{self as timing, OutcomeName};

/// Only exhaustion or a rejected merge has a terminal outcome.
pub(super) enum MergeOutcome {
    /// Duplicate ordering rejected before yielding any pairs.
    Failed,
    /// The caller exhausted every projected pair.
    Succeeded,
}
impl From<MergeOutcome> for OutcomeName {
    fn from(value: MergeOutcome) -> Self {
        match value {
            MergeOutcome::Failed => const { timing::outcome_literal(b"Failed") },
            MergeOutcome::Succeeded => const { timing::outcome_literal(b"Succeeded") },
        }
    }
}
