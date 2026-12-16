//! Bind the worker's prefix union operations.
use super::interface::PrefixUnionServicePort;
use super::service::PrefixUnionService;
use crate::run::concepts::prefix_materialize::interface::PrefixMaterializeServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub fn new<I, P, U>(
    instruments: I,
    patterns: P,
    tables: U,
) -> impl PrefixUnionServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
    U: PrefixMaterializeServicePort + Clone + Send + Sync,
{
    PrefixUnionService::new(instruments, patterns, tables)
}
