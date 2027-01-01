//! Bind typed structural queries to a single provider's closed vocabulary.

use super::interface::PatternPlanServicePort;
use super::types::MatchPlan;
use crate::query_builder::errors::QueryBuildError;
use crate::query_builder::interface::QueryBuilderServicePort;
use crate::query_builder::schema::QuerySpec;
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
