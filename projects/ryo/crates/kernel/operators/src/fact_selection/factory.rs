//! Bind the recorder for first fills on this worker.
use super::interface::FactSelectionServicePort;
use super::service::FactSelectionService;
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::Instruments;

/// Select memoized relation acquisition for this worker.
pub fn new<I, W>(
    instruments: I,
    select: impl FnOnce(I) -> W,
) -> impl FactSelectionServicePort<Kit = I>
where
    I: Instruments,
    W: WritePolicyServicePort<Kit = I>,
{
    FactSelectionService::new(instruments, select)
}
