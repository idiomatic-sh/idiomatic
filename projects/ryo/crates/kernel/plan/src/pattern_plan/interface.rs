//! Admission of typed structural queries against one provider.

use super::types::MatchPlan;
use crate::query_builder::errors::QueryBuildError;
use crate::query_builder::schema::QuerySpec;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Compile one typed structural query to vocabulary-bound canonical patterns.
pub trait PatternPlanServicePort: Send + Sync {
    /// Compile a typed `QuerySpec` into a vocabulary-bound `MatchPlan` using provider capabilities.
    ///
    /// # Errors
    ///
    /// Refuses unknown kinds/fields, unsupported properties, Cartesian scans, and invalid captures.
    fn lower_with_capabilities(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError>;
}
