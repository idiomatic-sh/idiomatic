//! Bind typed structural queries to a single provider's closed vocabulary.

use super::interface::PatternPlanServicePort;
use super::types::{MatchPlan, PlanProfile};
use crate::query_builder::errors::QueryBuildError;
use crate::query_builder::interface::QueryBuilderServicePort;
use crate::query_builder::types::QuerySpec;
use instrumentation::Instruments;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Structural planner composing the typed query builder with caller instrumentation.
pub(super) struct PatternPlanService<B, I> {
    /// Canonical typed query builder lowering `QuerySpec` into `MatchPlan`.
    builder: B,
    /// Measures planning once per query.
    instruments: I,
}

impl<B, I> PatternPlanService<B, I>
where
    B: QueryBuilderServicePort,
    I: Instruments,
{
    /// Bind the selected query builder and instrumentation.
    pub(super) const fn new(builder: B, instruments: I) -> Self {
        Self {
            builder,
            instruments,
        }
    }
}

impl PlanProfile {
    /// Create a zeroed static plan profile.
    #[must_use = "discarding the constructed PlanProfile loses the zeroed profile"]
    pub const fn empty() -> Self {
        Self {
            clauses: Count::ZERO,
            token_root_clauses: Count::ZERO,
            descendant_edges: Count::ZERO,
            ancestor_edges: Count::ZERO,
            unkeyed_sibling_edges: Count::ZERO,
            keyed_sibling_edges: Count::ZERO,
            token_edges: Count::ZERO,
            semantic_conditions: Count::ZERO,
            flow_conditions: Count::ZERO,
            window_conditions: Count::ZERO,
            or_groups: Count::ZERO,
            regex_predicates: Count::ZERO,
        }
    }
}

impl<B, I> PatternPlanServicePort for PatternPlanService<B, I>
where
    B: QueryBuilderServicePort,
    I: Instruments,
{
    fn lower_with_capabilities(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError> {
        self.instruments.measure(module_path!().into(), || {
            self.builder
                .build_match(spec, vocabulary, node_count, capabilities)
        })
    }
}
