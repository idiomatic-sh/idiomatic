//! Construct a worker's source locator.
use super::interface::LocateServicePort;
use super::service::LocateService;
use instrumentation::Instruments;
/// Bind the caller's measurements to one coordinate cursor.
pub(crate) fn new(instruments: impl Instruments) -> impl LocateServicePort {
    LocateService::new(instruments)
}
