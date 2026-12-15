//! Configure a measured tree component.
use super::interface::NumberingServicePort;
use super::service::NumberingService;
use instrumentation::Instruments;
/// Bind a worker's measurement kit.
pub(crate) fn new(instruments: impl Instruments) -> impl NumberingServicePort {
    NumberingService::new(instruments)
}
