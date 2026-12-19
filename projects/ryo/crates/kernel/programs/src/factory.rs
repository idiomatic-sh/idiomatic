//! Build a single-use selection with the constructor supplied at the edge.
use crate::selection::interface::SelectionServicePort;
use instrumentation::Instruments;

/// Measure only the selected component construction.
pub fn new<I, F, T>(instruments: I, build: F) -> impl SelectionServicePort<Output = T>
where
    I: Instruments,
    F: FnOnce() -> T,
{
    crate::selection::factory::new(instruments, build)
}
