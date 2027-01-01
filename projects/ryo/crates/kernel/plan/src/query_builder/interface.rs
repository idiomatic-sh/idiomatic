//! Service port lowering typed `QuerySpec` and `MultiQuerySpec` inputs into canonical plans.

use super::errors::{QueryBuildError, QueryPackBuildError};
use super::schema::{MultiQuerySpec, QuerySpec};
use crate::compare_plan::types::{QueryPlan, QueryPlans, RelationSchema};
use crate::pattern_plan::types::{MatchPlan, MatchPlans};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Stateless compiler contract lowering typed query builder specs into canonical IR plans.
pub trait QueryBuilderServicePort: Send + Sync {
    /// Validate, optimize, and lower a typed single-file `QuerySpec` into a canonical `MatchPlan`.
    ///
    /// # Errors
    /// Refuses unknown kinds/fields, wildcard node/element roots, unindexable lexical roots,
    /// unsupported provider capabilities, invalid regex/directive grammars, and unbounded scans.
    fn build_match(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError>;

    /// Validate, optimize, and lower a pack of single-file `QuerySpec`s sharing one vocabulary
    /// index and pattern-validation pass into canonical `MatchPlan`s.
    ///
    /// # Errors
    /// Returns [`QueryPackBuildError`] identifying the first failing rule ordinal and build error.
    fn build_match_pack(
        &self,
        specs: &[QuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlans, QueryPackBuildError>;

    /// Validate, optimize, and lower a typed 2-stage `MultiQuerySpec` into a canonical `QueryPlan`.
    ///
    /// # Errors
    /// Refuses structural faults, schema conflicts, unsupported capabilities, invalid expressions,
    /// invalid regex/globs, and unbounded scans or Stage-2 Cartesian joins.
    fn build_query(
        &self,
        spec: &MultiQuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, QueryBuildError>;

    /// Validate, optimize, and lower a pack of 2-stage `MultiQuerySpec`s sharing one vocabulary
    /// index and pattern-validation pass into canonical `QueryPlan`s.
    ///
    /// # Errors
    /// Returns [`QueryPackBuildError`] identifying the first failing rule ordinal and build error.
    fn build_query_pack(
        &self,
        specs: &[MultiQuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlans, QueryPackBuildError>;
}
