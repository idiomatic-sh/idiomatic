//! Bind the worker's prefix pattern eval operations.
use super::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_walk::interface::PrefixPatternWalkServicePort;
/// Keep the supplied components for this worker.
pub(crate) fn new<I, M, W>(
    instruments: I,
    pass: M,
    walk: W,
) -> impl PrefixPatternEvalServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    W: PrefixPatternWalkServicePort + Clone + Send + Sync,
{
    super::service::PrefixPatternEvalService::new(instruments, pass, walk)
}
