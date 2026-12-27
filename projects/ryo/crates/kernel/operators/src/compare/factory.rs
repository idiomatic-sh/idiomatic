//! Construct the canonical Stage-2 comparison compiler and executor.

use super::interface::CompareServicePort;
use super::service::CompareService;
use instrumentation::Instruments;

/// Bind caller instrumentation into the Stage-2 comparison service.
#[must_use = "use the compare service to compile and execute Stage-2 comparison plans"]
pub fn new(instruments: impl Instruments) -> impl CompareServicePort {
    CompareService::new(instruments)
}
