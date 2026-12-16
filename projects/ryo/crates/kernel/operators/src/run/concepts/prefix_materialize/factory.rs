//! Bind the worker's prefix materialize operations.
use super::interface::PrefixMaterializeServicePort;
use super::service::PrefixMaterializeService;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub fn new<I, M, P, G>(
    instruments: I,
    pass: M,
    patterns: P,
    groups: G,
) -> impl PrefixMaterializeServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    G: RowGroupsServicePort + ProjectionBindingServicePort + Clone + Send + Sync,
{
    PrefixMaterializeService::new(instruments, pass, patterns, groups)
}
