//! Bind the worker's prefix eval operations.
use super::interface::PrefixEvalServicePort;
use super::service::PrefixEvalService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use crate::run::concepts::prefix_union::interface::PrefixUnionServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub fn new<I, M, P, U>(
    instruments: I,
    pass: M,
    patterns: P,
    unions: U,
) -> impl PrefixEvalServicePort<Kit = I> + Clone + Send + Sync
where
    U: PrefixUnionServicePort + Clone + Send + Sync,
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
{
    PrefixEvalService::new(instruments, pass, patterns, unions)
}
