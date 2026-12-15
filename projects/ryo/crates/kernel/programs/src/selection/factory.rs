//! Configure the one-shot program component selector.
use super::{interface::SelectionServicePort, service::SelectionService};
/// Capture the dependencies and measure construction on the selected recorder.
pub(crate) fn new<T>(
    inputs: T,
    instruments: impl instrumentation::Instruments,
) -> impl SelectionServicePort<T> {
    SelectionService::new(inputs, instruments)
}
