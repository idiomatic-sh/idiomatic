//! Bind the description capability service to caller-selected instrumentation.

use super::interface::DescriptionServicePort;
use super::service::DescriptionService;
use instrumentation::Instruments;

/// Construct the description capability service.
pub(crate) fn new(instruments: impl Instruments) -> impl DescriptionServicePort {
    DescriptionService::new(instruments)
}
