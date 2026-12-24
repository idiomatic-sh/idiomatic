//! Admission of structural queries against one provider.
use super::types::{MatchPlan, PatternFault, PlanProfile};
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::Count;

/// Compile one query to vocabulary-bound patterns.
pub trait PatternPlanServicePort: Send + Sync {
    /// Read and resolve a structural rule.
    ///
    /// # Errors
    ///
    /// Refuses malformed patterns, unknown words and invalid captures.
    fn lower(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
    ) -> Result<MatchPlan, PatternFault>;

    /// Compute the static RyoQL construct cost profile (`EXPLAIN`) for a lowered `MatchPlan`.
    fn explain(&self, plan: &MatchPlan) -> PlanProfile;
}
