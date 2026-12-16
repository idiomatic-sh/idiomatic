//! Bind graph reads to the observer selected by the caller.
use super::interface::GraphReadBindingServicePort;
use super::service::GraphReadBindingService;
use instrumentation::Instruments;

/// Read physical graph columns with the caller's instruments.
pub fn new(kit: impl Instruments) -> impl GraphReadBindingServicePort + Clone + Send + Sync {
    GraphReadBindingService::new(kit)
}
