//! Bind the worker's prefix pattern walk operations.
use super::interface::PrefixPatternWalkServicePort;
use super::service::PrefixPatternWalkService;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
use instrumentation::Instruments;

/// Keep the supplied components for this worker.
pub(crate) fn new<I, M>(
    instruments: I,
    pass: M,
) -> impl PrefixPatternWalkServicePort + Clone + Send + Sync
where
    I: Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
{
    PrefixPatternWalkService::new(instruments, pass)
}
