//! Internal contract for typed Query Builder lowering and canonical verification.

use super::super::super::errors::{QueryBuildError, QueryPackBuildError};
use super::super::super::schema::{MultiQuerySpec, QuerySpec};
use crate::compare_plan::types::{QueryPlan, QueryPlans, RelationSchema};
use crate::pattern_plan::types::{MatchPlan, MatchPlans};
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

    /// Lower and verify a pack of `QuerySpec`s sharing one vocabulary index and pattern cache.
    ///
    /// # Errors
    /// Returns [`QueryPackBuildError`] identifying the first failing rule ordinal and error.
    fn build_match_pack(
        &self,
        specs: &[QuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlans, QueryPackBuildError>;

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

    /// Lower and verify a pack of `MultiQuerySpec`s sharing one vocabulary index and pattern cache.
    ///
    /// # Errors
    /// Returns [`QueryPackBuildError`] identifying the first failing rule ordinal and error.
    fn build_query_pack(
        &self,
        specs: &[MultiQuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlans, QueryPackBuildError>;
}
