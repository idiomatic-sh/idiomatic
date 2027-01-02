//! Component factory constructing the measured request validation service.

use super::interface::ValidationServicePort;
use super::service::ValidationService;
use instrumentation::Instruments;

/// Construct the measured request validation service bound to `instruments`.
pub(crate) fn new(instruments: impl Instruments) -> impl ValidationServicePort + Clone {
    ValidationService::new(instruments)
}
