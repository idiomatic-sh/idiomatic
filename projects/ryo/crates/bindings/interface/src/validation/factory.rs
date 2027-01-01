//! Component factory constructing the measured binding request validation service.

use super::interface::ValidationServicePort;
use super::service::ValidationService;
use instrumentation::Instruments;

/// Construct the validation service bound to `instruments`.
#[must_use = "use the constructed validation service to validate binding load requests"]
pub(crate) fn new(instruments: impl Instruments) -> impl ValidationServicePort + Clone {
    ValidationService::new(instruments)
}
