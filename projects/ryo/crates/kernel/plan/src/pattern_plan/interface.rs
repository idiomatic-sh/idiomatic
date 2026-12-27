//! Admission of structural queries against one provider.
use super::types::{MatchPlan, PatternFault, PlanProfile};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_table::table::types::Count;

/// Compile one query to vocabulary-bound patterns.
pub trait PatternPlanServicePort: Send + Sync {
    /// Read and resolve a structural rule using provider capabilities.
    ///
    /// # Errors
    ///
    /// Refuses malformed patterns, unknown words, unsupported properties, Cartesian scans, and invalid captures.
    fn lower_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault>;

    /// Read and resolve a structural rule with default conservative capabilities.
    ///
    /// # Errors
    ///
    /// Refuses malformed patterns, unknown words, and invalid captures.
    fn lower(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
    ) -> Result<MatchPlan, PatternFault>;

    /// Compute the static RyoQL construct cost profile (`EXPLAIN`) for a lowered `MatchPlan`.
    fn explain(&self, plan: &MatchPlan) -> PlanProfile;
}
