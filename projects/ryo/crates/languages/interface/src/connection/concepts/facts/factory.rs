//! Select the encoding and measurement policies before a worker is opened.
use super::interface::FactsServicePort;
use super::service::FactsService;
use crate::connection::concepts::filler_writer::interface::FillerWriterServicePort;
use instrumentation::Instruments;
/// Keep the encoding policy and recorder across every model.
pub fn new<E, I>(writers: E, instruments: I) -> impl FactsServicePort<I>
where
    E: FillerWriterServicePort + Send + Sync,
    I: Instruments,
{
    FactsService::new(writers, instruments)
}
