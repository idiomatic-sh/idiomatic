//! Bind the worker's prefix materialize operations.
use super::interface::PrefixMaterializeServicePort;
use super::service::PrefixMaterializeService;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub fn new<I, M, P, G>(
    instruments: I,
    pass: M,
    patterns: P,
    groups: G,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> impl PrefixMaterializeServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    G: RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
{
    PrefixMaterializeService::new(instruments, pass, patterns, groups, writers)
}
