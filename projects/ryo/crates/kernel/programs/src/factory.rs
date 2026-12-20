//! Build a single-use selection with the constructor supplied at the edge.
use crate::selection::interface::{SelectedServicePort, SelectionServicePort};
use instrumentation::Instruments;

/// Measure only the selected component construction.
pub fn new<I, F, T>(instruments: I, build: F) -> impl SelectionServicePort<Output = T>
where
    I: Instruments,
    F: FnOnce() -> T,
    T: SelectedServicePort,
{
    crate::selection::factory::new(instruments, build)
}
