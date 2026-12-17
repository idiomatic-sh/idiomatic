//! Construct the element reads service with worker dependencies.
use super::interface::ElementReadsServicePort;
use super::service::ElementReadsService;
use instrumentation::Instruments;

/// Retain the supplied dependencies for this worker.
pub fn new<I>(instruments: I) -> impl ElementReadsServicePort + Clone
where
    I: Instruments,
{
    ElementReadsService::new(instruments)
}
