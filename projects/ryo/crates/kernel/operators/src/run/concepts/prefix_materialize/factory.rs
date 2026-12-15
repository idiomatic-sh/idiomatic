//! Bind the worker's prefix materialize operations.
use super::interface::PrefixMaterializeServicePort;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
/// Keep the supplied components for this worker.
pub(crate) fn new<I, M, P>(
    instruments: I,
    pass: M,
    patterns: P,
) -> impl PrefixMaterializeServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
{
    super::service::PrefixMaterializeService::new(instruments, pass, patterns)
}
