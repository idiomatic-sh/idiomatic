//! Merge outcomes emitted only at rejection or exhaustion.
use instrumentation::{OutcomeName, outcome_literal};

/// Duplicate ordering rejected before yielding any pairs.
pub(super) const FAILED: OutcomeName = outcome_literal(b"Failed");
/// The caller exhausted every projected pair.
pub(super) const SUCCEEDED: OutcomeName = outcome_literal(b"Succeeded");
