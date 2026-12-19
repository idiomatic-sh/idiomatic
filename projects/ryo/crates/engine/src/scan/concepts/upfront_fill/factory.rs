//! Select the index and file fill policy for this scan.
use super::interface::UpfrontFillServicePort;
use super::service::UpfrontFillService;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use instrumentation::Instruments;

/// Bind file inputs and measurement once at the edge.
pub fn new<W, I>(
    words: W,
    instruments: I,
) -> impl UpfrontFillServicePort<Words = W, Instruments = I> + Clone
where
    W: FileInputsServicePort + Clone,
    I: Instruments,
{
    UpfrontFillService::new(words, instruments)
}
