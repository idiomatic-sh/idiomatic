//! Internal contract for typed Query Builder lowering and canonical verification.

use super::super::super::errors::QueryBuildError;
use super::super::super::types::{MultiQuerySpec, QuerySpec};
use crate::compare_plan::types::{QueryPlan, RelationSchema};
use crate::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Stateless internal builder core lowering typed specs through the canonical plan pipeline.
pub trait BuilderServicePort: Send + Sync {
    /// Lower and verify one `QuerySpec` into a canonical `MatchPlan`.
    ///
    /// # Errors
    /// Returns [`QueryBuildError`] on any structural, capability, pattern, or scan violation.
    fn build_match(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError>;

    /// Lower and verify one `MultiQuerySpec` into a canonical `QueryPlan`.
    ///
    /// # Errors
    /// Returns [`QueryBuildError`] on any structural, schema, capability, or join violation.
    fn build_query(
        &self,
        spec: &MultiQuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, QueryBuildError>;
}
