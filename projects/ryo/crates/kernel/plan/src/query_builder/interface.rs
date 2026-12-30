//! Service port lowering typed `QuerySpec` and `MultiQuerySpec` inputs into canonical plans.

use super::errors::QueryBuildError;
use super::types::{MultiQuerySpec, QuerySpec};
use crate::compare_plan::types::{QueryPlan, RelationSchema};
use crate::pattern_plan::types::MatchPlan;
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
}
