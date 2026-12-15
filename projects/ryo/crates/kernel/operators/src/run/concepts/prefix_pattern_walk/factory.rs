//! Bind the worker's prefix pattern walk operations.
use super::interface::PrefixPatternWalkServicePort;
use crate::run::concepts::prefix_match::interface::PrefixMatchServicePort;
/// Keep the supplied components for this worker.
pub(crate) fn new<I, M>(
    instruments: I,
    pass: M,
) -> impl PrefixPatternWalkServicePort + Clone + Send + Sync
where
    I: instrumentation::Instruments,
    M: PrefixMatchServicePort + Clone + Send + Sync,
{
    super::service::PrefixPatternWalkService::new(instruments, pass)
}
