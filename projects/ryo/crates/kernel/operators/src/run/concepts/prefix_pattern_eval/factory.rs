//! Bind the worker's prefix pattern eval operations.
use super::interface::PrefixPatternEvalServicePort;
use super::service::PrefixPatternEvalService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_walk::interface::PrefixPatternWalkServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub fn new<I, M, W>(
    instruments: I,
    pass: M,
    walk: W,
) -> impl PrefixPatternEvalServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    W: PrefixPatternWalkServicePort + Clone + Send + Sync,
{
    PrefixPatternEvalService::new(instruments, pass, walk)
}
