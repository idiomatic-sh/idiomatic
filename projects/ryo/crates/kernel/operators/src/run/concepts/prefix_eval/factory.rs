//! Bind the worker's prefix eval operations.
use super::interface::PrefixEvalServicePort;
use super::service::PrefixEvalService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use crate::run::concepts::prefix_pattern_eval::interface::PrefixPatternEvalServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub(crate) fn new<I, M, P>(
    instruments: I,
    pass: M,
    patterns: P,
) -> impl PrefixEvalServicePort + Clone + Send + Sync
where
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
    P: PrefixPatternEvalServicePort + Clone + Send + Sync,
{
    PrefixEvalService::new(instruments, pass, patterns)
}
