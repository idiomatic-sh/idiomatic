//! Configure a measured tree component.
use super::{interface::NumberingServicePort, service::NumberingService};
/// Bind a worker's measurement kit.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl NumberingServicePort {
    NumberingService::new(instruments)
}
