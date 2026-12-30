//! Profiled internal builder service delegating lowering and verification to helper modules.

use super::super::super::errors::QueryBuildError;
use super::super::super::types::{MultiQuerySpec, QuerySpec};
use super::interface::BuilderServicePort;
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::types::{QueryPlan, RelationSchema};
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::MatchPlan;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

mod lower_compare;
mod lower_compare_expr;
mod lower_compare_pred;
mod lower_expr;
mod lower_filters;
mod lower_match;
mod lower_shape;
mod lower_tests;
mod verify;

/// Measured implementation of `BuilderServicePort`.
pub(super) struct BuilderService<PL, CL, I> {
    /// Canonical Stage-1 pattern finalizer port.
    pattern_lower: PL,
    /// Canonical Stage-1/Stage-2 admissibility and join-check port.
    compare_lower: CL,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<PL, CL, I> BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    /// Bind canonical lowerers and caller instrumentation.
    pub(super) const fn new(pattern_lower: PL, compare_lower: CL, instruments: I) -> Self {
        Self {
            pattern_lower,
            compare_lower,
            instruments,
        }
    }
}

impl<PL, CL, I> BuilderServicePort for BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    fn build_match(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_match_plan(spec, vocabulary, node_count, capabilities)
            })
    }

    fn build_query(
        &self,
        spec: &MultiQuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, QueryBuildError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.build_multi_query_plan(
                    spec,
                    vocabulary,
                    node_count,
                    hosted_schemas,
                    capabilities,
                )
            })
    }
}
