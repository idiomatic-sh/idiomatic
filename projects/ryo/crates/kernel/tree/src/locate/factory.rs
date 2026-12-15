//! Construct a worker's source locator.
use super::{interface::LocateServicePort, service::LocateService};
/// Bind the caller's measurements to one coordinate cursor.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl LocateServicePort {
    LocateService::new(instruments)
}
