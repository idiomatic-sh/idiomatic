//! Names reported by the check service.

/// Instrumentation outcome for `accepted`.
pub(super) const ACCEPTED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"accepted");
/// Instrumentation outcome for `refused`.
pub(super) const REFUSED_OUTCOME: instrumentation::OutcomeName =
    instrumentation::outcome_literal(b"refused");
