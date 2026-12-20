//! Select the candidate source for one complete predicate.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;

/// Planning decision made once when binding a selection.
pub trait SelectExecutionServicePort: Clone + Send + Sync {
    /// Select the candidate source for one complete predicate.
    fn plan_candidates(
        &self,
        condition: &Scalar,
        sources: Count,
        symbols: &Dictionary,
    ) -> Candidates;
}
