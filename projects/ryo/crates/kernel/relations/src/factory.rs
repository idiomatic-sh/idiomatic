//! Public constructor for the description capability service.

use crate::description::interface::DescriptionServicePort;
use instrumentation::Instruments;

/// Construct the description capability service with the caller's measurement kit.
pub fn new(instruments: impl Instruments) -> impl DescriptionServicePort {
    crate::description::factory::new(instruments)
}
