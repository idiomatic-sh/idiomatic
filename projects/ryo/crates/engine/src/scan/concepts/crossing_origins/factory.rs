//! Factory for constructing a [`CrossingOriginsServicePort`] implementation.

use super::interface::CrossingOriginsServicePort;
use super::service::CrossingOriginsService;
use instrumentation::Instruments;

/// Constructs a crossing origins service with the supplied instrumentation adapter.
#[must_use = "Use the constructed CrossingOriginsServicePort to register shared crossings."]
pub fn new(instruments: impl Instruments) -> impl CrossingOriginsServicePort {
    CrossingOriginsService::new(instruments)
}
