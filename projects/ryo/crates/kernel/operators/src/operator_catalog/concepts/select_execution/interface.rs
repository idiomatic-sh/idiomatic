//! Select the candidate source from the safe prefix of a predicate.
use super::schema::CandidateTerms;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;

/// Planning decision made once when binding a selection.
pub trait SelectExecutionServicePort: Clone + Send + Sync {
    /// Select the candidate source from the safe prefix of a predicate.
    fn plan_candidates(
        &self,
        terms: CandidateTerms<'_>,
        sources: Count,
        symbols: &Dictionary,
    ) -> Candidates;
}
