//! Select the authored scalar vocabulary at the composition root.
use super::interface::ScalarSelectionServicePort;
use super::service::ScalarSelectionService;
use instrumentation::Instruments;

/// Use the exact function named by the caller for every scalar operation.
pub fn new(kit: impl Instruments) -> impl ScalarSelectionServicePort + Clone + Send + Sync {
    ScalarSelectionService::new(kit)
}
