//! Configure the one-shot program component selector.
use super::interface::SelectionServicePort;
use super::service::SelectionService;
use instrumentation::Instruments;

/// Capture the dependencies and measure construction on the selected recorder.
pub(crate) fn new<T>(inputs: T, instruments: impl Instruments) -> impl SelectionServicePort<T> {
    SelectionService::new(inputs, instruments)
}
