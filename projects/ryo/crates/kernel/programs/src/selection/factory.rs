//! Build a single-use selection with the constructor supplied at the edge.
use super::interface::SelectionServicePort;
use super::service::SelectionService;
use instrumentation::Instruments;

/// Measure only the selected component construction.
pub(crate) fn new<I, F, T>(instruments: I, build: F) -> impl SelectionServicePort<Output = T>
where
    I: Instruments,
    F: FnOnce() -> T,
{
    SelectionService::new(instruments, build)
}
