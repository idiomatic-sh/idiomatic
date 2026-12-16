//! Limits for speculative and requested pattern evaluation.
use ryo_table::table::types::Count;

/// Maximum number of anchor candidates that may be visited for one pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorBudget {
    /// Stop-policy speculation leaves a larger anchor pending.
    AtMost(Count),
    /// Materialization requires an answer regardless of the number of candidates.
    Unbounded,
}
