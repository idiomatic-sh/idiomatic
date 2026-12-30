//! Admission of structural queries against one provider.
use super::types::{MatchPlan, PatternFault};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::QueryView;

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
}
