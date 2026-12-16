//! Bind the recorder for first fills on this worker.
use super::interface::FactSelectionServicePort;
use super::service::FactSelectionService;
use instrumentation::Instruments;

/// Select memoized relation acquisition for this worker.
pub fn new<I>(instruments: I) -> impl FactSelectionServicePort<Kit = I>
where
    I: Instruments,
{
    FactSelectionService::new(instruments)
}
