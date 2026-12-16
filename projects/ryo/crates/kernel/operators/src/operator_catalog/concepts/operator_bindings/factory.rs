//! Select the built-in operators at the caller's composition boundary.
use super::interface::OperatorBindingsServicePort;
use super::service::OperatorBindingsService;
use instrumentation::Instruments;

/// Share the same typed dispatch across catalog, preparation and execution.
pub fn new(kit: impl Instruments) -> impl OperatorBindingsServicePort + Clone + Send + Sync {
    OperatorBindingsService::new(kit)
}
