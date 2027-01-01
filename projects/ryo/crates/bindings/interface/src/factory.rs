//! Public crate factory constructing the top-level binding request validation service.

use crate::validation::interface::ValidationServicePort;
use instrumentation::Instruments;

/// Construct the canonical binding request validation service bound to `instruments`.
#[must_use = "use the constructed validation service to validate binding load requests"]
pub fn new(instruments: impl Instruments) -> impl ValidationServicePort + Clone {
    crate::validation::factory::new(instruments)
}
