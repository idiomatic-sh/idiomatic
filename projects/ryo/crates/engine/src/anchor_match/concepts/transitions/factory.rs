//! Select transition instrumentation.
use super::interface::TransitionsServicePort;
use super::service::TransitionsService;
use instrumentation::Instruments;
/// Bind the recorder for this worker.
pub fn new(instruments: impl Instruments) -> impl TransitionsServicePort {
    TransitionsService::new(instruments)
}
